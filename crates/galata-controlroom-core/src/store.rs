//! What the app remembers across launches: where galata-markets and the
//! voice service answer, and where Squawk left off (its topic switches, its
//! volume and the number of the last entry it handled).
//!
//! One small file in the app's directory. No token is ever in it: those are
//! kept in the system keychain ([`crate::secrets`]). No clip, script or
//! message text is in it either.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::address::Address;
use crate::squawk::{Kept, Topic};

const SETTINGS_FILE: &str = "settings.json";

/// What is remembered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// Where galata-markets answers, once connected.
    pub markets_url: Option<Address>,
    /// Where the voice service answers, once set.
    pub voice_url: Option<Address>,
    /// Where Squawk left off.
    pub squawk: Kept,
}

#[derive(Serialize, Deserialize)]
struct SettingsRecord {
    v: u32,
    #[serde(default)]
    markets_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    voice_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    squawk: Option<SquawkRecord>,
}

/// Squawk's part of the file: switches, volume and a number.
#[derive(Serialize, Deserialize)]
struct SquawkRecord {
    /// The topics switched off, by name.
    #[serde(default)]
    off: Vec<String>,
    #[serde(default = "full_volume")]
    volume: u8,
    #[serde(default)]
    last_entry: u64,
}

fn full_volume() -> u8 {
    100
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
                voice_url: record
                    .voice_url
                    .as_deref()
                    .and_then(|u| Address::parse(u).ok()),
                squawk: record.squawk.map_or_else(Kept::default, |kept| Kept {
                    off: Topic::ALL
                        .into_iter()
                        .filter(|t| kept.off.iter().any(|name| name == t.name()))
                        .collect(),
                    volume: kept.volume.min(100),
                    last_entry: kept.last_entry,
                }),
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
            voice_url: settings.voice_url.as_ref().map(|u| u.as_str().to_string()),
            squawk: (settings.squawk != Kept::default()).then(|| SquawkRecord {
                off: settings
                    .squawk
                    .off
                    .iter()
                    .map(|t| t.name().to_string())
                    .collect(),
                volume: settings.squawk.volume,
                last_entry: settings.squawk.last_entry,
            }),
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
            ..Settings::default()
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
    fn the_voice_address_and_where_squawk_left_off_are_remembered_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let settings = Settings {
            markets_url: Some(Address::parse("http://127.0.0.1:8787").unwrap()),
            voice_url: Some(Address::parse("http://100.64.0.7:8795").unwrap()),
            squawk: Kept {
                off: vec![Topic::Book],
                volume: 60,
                last_entry: 300,
            },
        };
        store.save_settings(&settings).unwrap();
        assert_eq!(Store::at(dir.path()).settings(), settings);
        let text = std::fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
        let record: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            record,
            serde_json::json!({
                "v": 1,
                "markets_url": "http://127.0.0.1:8787",
                "voice_url": "http://100.64.0.7:8795",
                "squawk": {"off": ["book"], "volume": 60, "last_entry": 300},
            }),
            "the address, the switches, the volume and a number: no token, no message"
        );
        assert!(!text.to_lowercase().contains("token"), "{text}");
    }

    #[test]
    fn a_file_from_before_squawk_reads_with_every_topic_on() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(SETTINGS_FILE),
            r#"{"v":1,"markets_url":"http://127.0.0.1:8787"}"#,
        )
        .unwrap();
        let settings = Store::at(dir.path()).settings();
        assert!(settings.markets_url.is_some(), "Algos is unaffected");
        assert_eq!(settings.voice_url, None);
        assert_eq!(settings.squawk, Kept::default());
        assert_eq!(Kept::default().volume, 100);
        // Saved again without Squawk ever used, the file is as it was.
        Store::at(dir.path()).save_settings(&settings).unwrap();
        let text = std::fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
        assert!(
            !text.contains("squawk") && !text.contains("voice"),
            "{text}"
        );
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
