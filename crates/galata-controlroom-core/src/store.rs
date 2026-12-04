//! What the app remembers across launches: where galata-markets answers.
//!
//! One small file in the app's directory. The token is never in it: that is
//! kept in the system keychain ([`crate::secrets`]).

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::address::Address;

const SETTINGS_FILE: &str = "settings.json";

/// What is remembered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// Where galata-markets answers, once connected.
    pub markets_url: Option<Address>,
}

#[derive(Serialize, Deserialize)]
struct SettingsRecord {
    v: u32,
    #[serde(default)]
    markets_url: Option<String>,
}

/// The app's directory on disk.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// `~/Library/Application Support/galata-controlroom` on macOS.
    pub fn default_location() -> Option<Self> {
        dirs::data_dir().map(|dir| Self::at(dir.join("galata-controlroom")))
    }

    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The app's settings. A missing or unreadable file, or an address that
    /// no longer passes the rule, gives the defaults: not connected.
    pub fn settings(&self) -> Settings {
        std::fs::read_to_string(self.dir.join(SETTINGS_FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<SettingsRecord>(&text).ok())
            .filter(|record| record.v == 1)
            .map(|record| Settings {
                markets_url: record
                    .markets_url
                    .as_deref()
                    .and_then(|u| Address::parse(u).ok()),
            })
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> std::io::Result<()> {
        let record = SettingsRecord {
            v: 1,
            markets_url: settings
                .markets_url
                .as_ref()
                .map(|u| u.as_str().to_string()),
        };
        let text = serde_json::to_string_pretty(&record).expect("the record serialises");
        self.write_whole(SETTINGS_FILE, &text)
    }

    /// Write a file under another name and rename it into place, readable by
    /// its owner only, so a reader never sees half of it.
    fn write_whole(&self, name: &str, text: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("{name}.tmp"));
        {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
        }
        std::fs::rename(&tmp, self.dir.join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_remembered_and_the_file_holds_no_token() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        assert_eq!(store.settings(), Settings::default());
        let settings = Settings {
            markets_url: Some(Address::parse("http://127.0.0.1:8787").unwrap()),
        };
        store.save_settings(&settings).unwrap();
        assert_eq!(Store::at(dir.path()).settings(), settings);
        let text = std::fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
        assert!(text.contains("127.0.0.1:8787"));
        assert!(!text.to_lowercase().contains("token"), "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join(SETTINGS_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn an_unreadable_file_or_a_refused_address_reads_as_not_connected() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        std::fs::write(dir.path().join(SETTINGS_FILE), "{not json").unwrap();
        assert_eq!(store.settings(), Settings::default());
        std::fs::write(
            dir.path().join(SETTINGS_FILE),
            r#"{"v":1,"markets_url":"http://example.com:8787"}"#,
        )
        .unwrap();
        assert_eq!(store.settings().markets_url, None, "plain http, public");
    }
}
