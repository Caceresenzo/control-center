//! A native list with columns, which asks for the content of visible cells only.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{MapWindowPoints, SetTextColor};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_RIGHT};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::Control;
use crate::platform::gui::appearance::{self, Colors, Style};
use crate::platform::gui::{Color, ImageList, Notification, Rect, Window};
use crate::platform::{copy_wide, wide};

pub struct Column {
    pub title: &'static str,
    /// In 1/96 inch.
    pub width: i32,
    pub is_right_aligned: bool,
}

/// Content of a list. Rows are those given to `set_rows`.
pub trait ListSource {
    fn text(&self, row: usize, column: usize) -> &str;
    fn background(&self, row: usize, column: usize) -> Color;
    /// Index of the picture before the icon.
    fn mark(&self, row: usize) -> usize;
    /// Index of the icon, in the first column.
    fn icon(&self, row: usize) -> i32;
    fn is_indented(&self, row: usize) -> bool;
}

/// What the user did.
pub enum ListEvent {
    ColumnClicked(usize),
    SelectionChanged(Option<usize>),
    Clicked { row: usize, column: usize, is_on_mark: bool },
    DoubleClicked { row: usize, is_on_mark: bool },
    RightClicked(usize),
    KeyPressed(ListKey),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListKey {
    Left,
    Right,
    Escape,
}

/// Marks, then icons.
type Images = RefCell<Option<[ImageList; 2]>>;

pub struct ListView {
    window: Window,
    /// Also kept by the window, until it is destroyed.
    images: Rc<Images>,
    /// Set while the selection is changed by the program rather than by the user.
    is_updating: Cell<bool>,
}

impl ListView {
    pub fn new(parent: Window, columns: &[Column]) -> Self {
        super::load(ICC_LISTVIEW_CLASSES);
        let style = LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_SHAREIMAGELISTS;
        let window = Window::control(parent, "SysListView32", "", WS_TABSTOP | WS_BORDER | style, 0);
        let images = Rc::new(Images::default());
        unsafe {
            let extended = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
            window.send(LVM_SETEXTENDEDLISTVIEWSTYLE, 0, extended as isize);
            // Makes the list ask for the mark of each row.
            window.send(LVM_SETCALLBACKMASK, LVIS_STATEIMAGEMASK as usize, 0);
            SetWindowSubclass(window.0, Some(list_proc), 0, Rc::into_raw(images.clone()) as usize);
            for (index, column) in columns.iter().enumerate() {
                let mut title = wide(column.title);
                let mut item: LVCOLUMNW = std::mem::zeroed();
                item.mask = LVCF_TEXT | LVCF_FMT;
                item.fmt = if column.is_right_aligned { LVCFMT_RIGHT } else { LVCFMT_LEFT };
                item.pszText = title.as_mut_ptr();
                window.send(LVM_INSERTCOLUMNW, index, &raw const item as isize);
            }
        }
        Self { window, images, is_updating: Cell::new(false) }
    }

    pub fn set_column_widths(&self, columns: &[Column]) {
        for (index, column) in columns.iter().enumerate() {
            unsafe { self.window.send(LVM_SETCOLUMNWIDTH, index, self.window.scale(column.width) as isize) };
        }
    }

    pub fn set_images(&self, marks: ImageList, icons: ImageList) {
        unsafe {
            self.window.send(LVM_SETIMAGELIST, LVSIL_STATE as usize, marks.raw());
            self.window.send(LVM_SETIMAGELIST, LVSIL_SMALL as usize, icons.raw());
        }
        // Frees the previous ones, no longer used.
        self.images.replace(Some([marks, icons]));
    }

    /// Shows an arrow in the title of a column.
    pub fn set_sort(&self, sorted: usize, descending: bool) {
        let header = self.header();
        unsafe {
            for index in 0..header.send(HDM_GETITEMCOUNT, 0, 0) as usize {
                let mut item: HDITEMW = std::mem::zeroed();
                item.mask = HDI_FORMAT;
                header.send(HDM_GETITEMW, index, &raw mut item as isize);
                item.fmt &= !(HDF_SORTUP | HDF_SORTDOWN);
                if index == sorted {
                    item.fmt |= if descending { HDF_SORTDOWN } else { HDF_SORTUP };
                }
                header.send(HDM_SETITEMW, index, &raw const item as isize);
            }
        }
    }

    fn header(&self) -> Window {
        Window(unsafe { self.window.send(LVM_GETHEADER, 0, 0) } as HWND)
    }

    /// Shows rows again, after they changed. Asks the parent about them right away: nothing may
    /// stay borrowed.
    pub fn set_rows(&self, count: usize, selected: Option<usize>) {
        self.is_updating.set(true);
        unsafe {
            let flags = LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL;
            self.window.send(LVM_SETITEMCOUNT, count, flags as isize);
            let mut item: LVITEMW = std::mem::zeroed();
            item.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            self.window.send(LVM_SETITEMSTATE, usize::MAX, &raw const item as isize);
            if let Some(index) = selected {
                item.state = item.stateMask;
                self.window.send(LVM_SETITEMSTATE, index, &raw const item as isize);
            }
        }
        self.window.redraw();
        self.is_updating.set(false);
    }

    /// Place of a cell on the screen.
    pub fn cell(&self, row: usize, column: usize) -> Rect {
        unsafe {
            // The message takes the column and the kind of area in the result.
            let mut area = RECT { left: LVIR_BOUNDS as i32, top: column as i32, right: 0, bottom: 0 };
            self.window.send(LVM_GETSUBITEMRECT, row, &raw mut area as isize);
            MapWindowPoints(self.window.0, std::ptr::null_mut(), (&raw mut area).cast(), 2);
            area.into()
        }
    }

    /// Answers a notification of this list, and tells what the user did.
    pub fn notify(&self, notification: &Notification, source: &impl ListSource) -> Option<ListEvent> {
        if !notification.is_from(self.window) {
            return None;
        }
        // SAFETY: each structure is the one documented for its code.
        unsafe {
            match notification.code() {
                NM_CUSTOMDRAW => {
                    let result = draw(&mut *notification.content(), source);
                    notification.answer.set(result as LRESULT);
                    None
                }
                LVN_GETDISPINFOW => {
                    describe(&mut (*notification.content::<NMLVDISPINFOW>()).item, source);
                    None
                }
                LVN_COLUMNCLICK => {
                    let column = (*notification.content::<NMLISTVIEW>()).iSubItem;
                    Some(ListEvent::ColumnClicked(column as usize))
                }
                LVN_ITEMCHANGED if !self.is_updating.get() => {
                    let selected = self.window.send(LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
                    Some(ListEvent::SelectionChanged(usize::try_from(selected).ok()))
                }
                LVN_KEYDOWN => {
                    let key = match (*notification.content::<NMLVKEYDOWN>()).wVKey {
                        VK_LEFT => ListKey::Left,
                        VK_RIGHT => ListKey::Right,
                        VK_ESCAPE => ListKey::Escape,
                        _ => return None,
                    };
                    Some(ListEvent::KeyPressed(key))
                }
                code @ (NM_CLICK | NM_DBLCLK | NM_RCLICK) => {
                    let click = &*notification.content::<NMITEMACTIVATE>();
                    // Negative outside of rows.
                    let row = usize::try_from(click.iItem).ok()?;
                    let is_on_mark = self.is_on_mark(click.ptAction);
                    Some(match code {
                        NM_CLICK => ListEvent::Clicked { row, column: click.iSubItem as usize, is_on_mark },
                        NM_DBLCLK => ListEvent::DoubleClicked { row, is_on_mark },
                        _ => ListEvent::RightClicked(row),
                    })
                }
                _ => None,
            }
        }
    }

    fn is_on_mark(&self, point: POINT) -> bool {
        unsafe {
            let mut hit: LVHITTESTINFO = std::mem::zeroed();
            hit.pt = point;
            self.window.send(LVM_SUBITEMHITTEST, 0, &raw mut hit as isize);
            hit.iSubItem == 0 && hit.flags & LVHT_ONITEMSTATEICON != 0
        }
    }
}

impl Control for ListView {
    fn window(&self) -> Window {
        self.window
    }

    fn apply_theme(&self) {
        appearance::apply_to_control(self.window, Style::Default);
        appearance::apply_to_control(self.header(), Style::Header);
        let Colors { surface, text, .. } = appearance::colors();
        for (message, color) in [(LVM_SETBKCOLOR, surface), (LVM_SETTEXTBKCOLOR, surface), (LVM_SETTEXTCOLOR, text)] {
            unsafe { self.window.send(message, 0, color.raw() as isize) };
        }
    }
}

/// Fills in what the list asks about a cell.
unsafe fn describe(item: &mut LVITEMW, source: &impl ListSource) {
    let row = item.iItem as usize;
    if item.mask & LVIF_TEXT != 0 && item.cchTextMax > 0 {
        let buffer = std::slice::from_raw_parts_mut(item.pszText, item.cchTextMax as usize);
        copy_wide(buffer, source.text(row, item.iSubItem as usize));
    }
    if item.mask & LVIF_IMAGE != 0 {
        item.iImage = source.icon(row);
    }
    if item.mask & LVIF_STATE != 0 && item.stateMask & LVIS_STATEIMAGEMASK != 0 {
        // Numbered from 1, in bits 12 to 15.
        item.state = (source.mark(row) as u32 + 1) << 12;
    }
    if item.mask & LVIF_INDENT != 0 {
        item.iIndent = i32::from(source.is_indented(row));
    }
}

/// Colors the cells.
fn draw(draw: &mut NMLVCUSTOMDRAW, source: &impl ListSource) -> u32 {
    const CELL: NMCUSTOMDRAW_DRAW_STAGE = CDDS_ITEMPREPAINT | CDDS_SUBITEM;
    match draw.nmcd.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => {
            // The selection of Windows is white in dark mode, and hides the background of cells.
            draw.nmcd.uItemState &= !CDIS_SELECTED;
            CDRF_NOTIFYSUBITEMDRAW
        }
        CELL => {
            draw.nmcd.uItemState &= !CDIS_SELECTED;
            draw.clrTextBk = source.background(draw.nmcd.dwItemSpec, draw.iSubItem as usize).raw();
            draw.clrText = appearance::colors().text.raw();
            CDRF_NEWFONT
        }
        _ => CDRF_DODEFAULT,
    }
}

/// Colors the text of the header, which only notifies its parent, the list.
unsafe extern "system" fn list_proc(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    images: usize,
) -> LRESULT {
    match message {
        WM_NOTIFY if (*(lparam as *const NMHDR)).code == NM_CUSTOMDRAW => {
            let draw = &*(lparam as *const NMCUSTOMDRAW);
            match draw.dwDrawStage {
                CDDS_PREPAINT => return CDRF_NOTIFYITEMDRAW as LRESULT,
                CDDS_ITEMPREPAINT => {
                    SetTextColor(draw.hdc, appearance::colors().text.raw());
                    return CDRF_DODEFAULT as LRESULT;
                }
                _ => {}
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(list, Some(list_proc), id);
            let result = DefSubclassProc(list, message, wparam, lparam);
            drop(Rc::from_raw(images as *const Images));
            return result;
        }
        _ => {}
    }
    DefSubclassProc(list, message, wparam, lparam)
}
