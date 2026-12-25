//! Settings, kept in the registry with one key per feature, and their upgrades.
//!
//! Every key has a version: the number of migrations it went through. When a new version of the
//! app stores something differently, it adds a migration at the end of the list. At startup, the
//! ones a key has not been through are run in order. Never remove or reorder migrations.

use std::fmt::Display;
use std::path::PathBuf;
use std::str::FromStr;

use crate::platform::registry::{self, Root};

/// Debug builds do not touch the settings of the installed app.
const ROOT: &str = if cfg!(debug_assertions) { r"Software\ControlCenterDebug" } else { r"Software\ControlCenter" };
const VERSION: &str = "SchemaVersion";

/// Upgrades the settings of one key by one version. They may be missing, as on a new computer.
pub type Migration = fn(&Section);

/// Migrations involving several features, or none.
const ROOT_MIGRATIONS: &[Migration] = &[import_ini];

/// The settings of a feature. Can be used from any thread.
pub struct Section {
    key: String,
}

impl Section {
    pub fn of(feature: &str) -> Self {
        Self { key: format!(r"{ROOT}\{feature}") }
    }

    pub fn get<T: FromStr>(&self, name: &str) -> Option<T> {
        registry::read_string(Root::CurrentUser, &self.key, name)?.parse().ok()
    }

    /// Failures are ignored: the setting then only lasts until the app quits.
    pub fn set(&self, name: &str, value: impl Display) {
        let _ = registry::write_string(Root::CurrentUser, &self.key, name, &value.to_string());
    }

    pub fn get_list(&self, name: &str) -> Option<Vec<String>> {
        registry::read_list(Root::CurrentUser, &self.key, name)
    }

    pub fn set_list(&self, name: &str, values: &[String]) {
        let _ = registry::write_list(Root::CurrentUser, &self.key, name, values);
    }

    /// Runs the migrations this section has not been through.
    pub fn migrate(&self, migrations: &[Migration]) {
        let version = registry::read_u32(Root::CurrentUser, &self.key, VERSION).unwrap_or(0);
        // Nothing to do either for settings from a more recent version of the app.
        for (index, migration) in migrations.iter().enumerate().skip(version as usize) {
            migration(self);
            // One at a time, so that an interruption does not run any of them twice.
            let _ = registry::write_u32(Root::CurrentUser, &self.key, VERSION, index as u32 + 1);
        }
    }
}

/// To call before the migrations of features.
pub fn migrate_root() {
    Section { key: ROOT.into() }.migrate(ROOT_MIGRATIONS);
}

/// Version 1: settings used to be in an INI file, with one section per feature.
fn import_ini(_root: &Section) {
    let Some(base) = std::env::var_os("APPDATA") else { return };
    let path = PathBuf::from(base).join("control-center").join("config.ini");
    for (feature, name, value) in parse_ini(&std::fs::read_to_string(path).unwrap_or_default()) {
        Section::of(&feature).set(&name, value);
    }
}

fn parse_ini(text: &str) -> Vec<(String, String, String)> {
    let mut values = Vec::new();
    let mut section = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            section = name.into();
        } else if let Some((name, value)) = line.split_once('=').filter(|_| !section.is_empty()) {
            values.push((section.clone(), name.trim().into(), value.trim().into()));
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A section of its own for a test, deleted at the end.
    struct Temporary(Section);

    impl Temporary {
        fn new(name: &str) -> Self {
            let key = format!(r"Software\ControlCenterTest-{name}-{}", std::process::id());
            Self(Section { key })
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            registry::delete(Root::CurrentUser, &self.0.key);
        }
    }

    #[test]
    fn keeps_values_and_lists() {
        let temporary = Temporary::new("values");
        let section = &temporary.0;
        assert_eq!((section.get::<u32>("a"), section.get_list("b")), (None, None));
        section.set("a", 3400);
        let list = ["game.exe".to_string(), "été = Quiet".to_string()];
        section.set_list("b", &list);
        assert_eq!((section.get("a"), section.get_list("b")), (Some(3400), Some(list.to_vec())));
        // An empty list is not a missing one.
        section.set_list("b", &[]);
        assert_eq!(section.get_list("b"), Some(vec![]));
        section.set("a", "text");
        assert_eq!(section.get::<u32>("a"), None);
    }

    #[test]
    fn runs_each_migration_once_and_in_order() {
        fn append(section: &Section, step: &str) {
            section.set("steps", section.get::<String>("steps").unwrap_or_default() + step);
        }
        let first: Migration = |section| append(section, "1");
        let second: Migration = |section| append(section, "2");

        let temporary = Temporary::new("migrations");
        let section = &temporary.0;
        section.migrate(&[first]);
        section.migrate(&[first]);
        assert_eq!(section.get::<String>("steps").unwrap(), "1");
        section.migrate(&[first, second]);
        section.migrate(&[first, second]);
        assert_eq!(section.get::<String>("steps").unwrap(), "12");
        // An older version of the app leaves everything as is.
        section.migrate(&[first]);
        section.migrate(&[first, second]);
        assert_eq!(section.get::<String>("steps").unwrap(), "12");
    }

    #[test]
    fn reads_the_old_file() {
        let values = parse_ini("nonsense\r\nlost=1\r\n[display]\r\nkelvin=3400\r\n\r\n[fans]\r\na = b\r\n");
        let value = |section: &str, name: &str, value: &str| (section.into(), name.into(), value.into());
        assert_eq!(values, [value("display", "kelvin", "3400"), value("fans", "a", "b")]);
    }
}
