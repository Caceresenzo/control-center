# Control Center

A tray app for Windows replacing f.lux, Clevo Control Center (fan modes only) and Mem Reduct.
Plain Win32, no UI framework: about 550 KB on disk and 8 MB of private memory.

The icon shows the **committed** memory in percent, in orange from 70% and in red from 90%. Right-click it for everything:

| Section | What it does |
|---|---|
| Screen | Warms and dims the screen from sunset to sunrise, as chosen in the settings. *Disable until sunrise* pauses it. The menu and the tooltip of the icon tell when the colors change next. |
| Fans | Temperatures, speeds, and the Quiet / Power Saving / Performance / Entertainment modes. |
| Memory | Committed and physical usage. *Clean memory*, or a middle click on the icon, empties every list Mem Reduct does. |
| Fix leaks | Restarts Explorer, DWM or both, showing what they use. *Unfreeze Chromium windows* repairs Chrome, VS Code... when they stop redrawing after a DWM restart (also done automatically). Programs that stay empty after it, such as WhatsApp, are closed and opened again: see the settings. |
| Automatic changes | In the settings: fan mode by program, and programs to end when others open, such as launchers. |
| Watch Content Mode | For movies and videos: *Quiet* fans and normal screen colors, until turned off or the computer wakes up from sleep. The previous fan mode then comes back. |
| Hibernate | After a confirmation: fixes leaks, cleans memory, then hibernates. |
| Process history | What every process used over 5 minutes, even ended ones. Also on left click. See below. |

### Process history

- The timeline shows the program using the most CPU, memory, GPU, disk and network at each moment. Hover it for its startup command.
- Drag on the timeline to select a period, then drag it or its ends, or scroll to resize it. The table and charts follow, and the view stops
  updating until *Back to real time*. Recording never stops.
- *[Outside processes]* is the committed memory of no process: Windows and its drivers, then the rest, where virtual
  machines (Docker, WSL 2) and what RAMMap calls *Driver Locked* are. With it, the total is the one of the tray icon.
- Expand *svchost.exe* to see its services by name.
- Right-click a process to end it, open its folder or see its startup command.
- Click a process to chart it alone; *All processes* or Esc goes back.
- The search tolerates typos. Hover a chart to see the top processes at that moment.

## Install

```powershell
.\install.ps1             # build, install to Program Files, start at logon as administrator
.\install.ps1 -Uninstall
```

A Task Scheduler logon task with "highest privileges" starts it, hence no UAC prompt.

- Quit f.lux and remove it from startup first: two apps cannot control the screen colors.
- Keep Clevo's **"ControlCenter 3.0 Driver"** package: the fans are reached through its driver and DLL.

Settings are in the registry, under `HKCU\Software\ControlCenter`, with one key per feature. On first run, the location
and night color come from f.lux.

## Development

```
src/
  app/        host: tray icon and menu, settings and their window, `Feature` trait
  features/   one directory per feature
  platform/   everything that calls Windows, behind safe functions
    gui/      windows, events, drawing, menus and native controls
  ui/         what windows are made of: table, chart, timeline, dialogs, colors...
```

Only `platform` may contain `unsafe` code: the compiler refuses it elsewhere. Nothing from `windows-sys` appears in
what it offers, so the rest of the app never handles pointers, handles or window messages.

To add a window, create a `Window`, implement `Handler` for its state and `attach` it. The window then owns its state,
and drops it when the user closes it.

To add a feature, create `src/features/<name>/`, implement `Feature` (`src/app/feature.rs`) and add it to
`features::all()`. Only `id` is required.

### Settings and upgrades

A feature describes its settings in `settings()` and stores them in `save_settings()`: the settings window builds its
page from that. `preview_settings()` and `end_preview()` are for those with an instant preview.

To store something differently in a new version, add a function at the end of the feature's `migrations()`. Each key
has a `SchemaVersion`, the number of migrations it went through: at startup, only the missing ones run, in order.
Never remove or reorder them. See `src/app/store.rs`.

`cargo run` and `cargo test` do not need administrator rights: only release builds do. Without them, everything works
except cleaning memory.

`CONTROL_CENTER_THEME=dark` (or `light`) forces the appearance of debug builds, which otherwise follows Windows.

## Limits

- Without a page file, cleaning frees *physical* memory but does not lower the *committed* memory shown on the icon:
  only closing programs does.
- Fan modes send the same firmware commands as Clevo's menu, but not its extra NVIDIA clock changes.
- *Disk* counts everything programs read and write, including from and to the cache.
- *Network* needs administrator rights, and leaves out traffic staying on this computer.
- Processes living less than 2 seconds can be missed by the history.

## License

[MIT](LICENSE)
