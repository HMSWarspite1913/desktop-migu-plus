//! The few choices that outlive a launch. A missing or damaged file simply
//! starts the tutorial again, with the sound on.
use crate::strings::APP_ID;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

const DEFAULT_SIZE: u16 = 100;
pub const SIZES: [u16; 6] = [50, DEFAULT_SIZE, 150, 200, 300, 500];
const DEFAULT_FPS: u16 = 60;
pub const FPS_OPTIONS: [u16; 3] = [20, DEFAULT_FPS, 120];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub sound: bool,
    pub mouse_shake_calls: bool,
    pub tutorial_done: bool,
    pub size_percent: u16,
    pub fps: u16,
    pub santa: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sound: true,
            mouse_shake_calls: true,
            tutorial_done: false,
            size_percent: DEFAULT_SIZE,
            fps: DEFAULT_FPS,
            santa: false,
        }
    }
}

pub(crate) fn directory() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let folder = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        var("APPDATA")?
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(folder.join(APP_ID))
}

fn path() -> Option<PathBuf> {
    Some(directory()?.join("settings.json"))
}

impl Settings {
    pub fn zoom(self) -> f32 {
        f32::from(self.size_percent) / 100.
    }

    pub fn next_size(self) -> u16 {
        SIZES
            .into_iter()
            .find(|&size| size > self.size_percent)
            .unwrap_or(SIZES[0])
    }

    fn parse(text: &str) -> (Self, Option<String>) {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        let default = Self::default();
        let get = |key: &str, or| value[key].as_bool().unwrap_or(or);
        let settings = Self {
            sound: get("sound", default.sound),
            mouse_shake_calls: get("mouse_shake_calls", default.mouse_shake_calls),
            tutorial_done: get("tutorial_done", default.tutorial_done),
            santa: get("santa", default.santa),
            size_percent: value["size_percent"]
                .as_u64()
                .and_then(|size| u16::try_from(size).ok())
                .filter(|size| SIZES.contains(size))
                .unwrap_or(DEFAULT_SIZE),
            fps: value["fps"]
                .as_u64()
                .and_then(|fps| u16::try_from(fps).ok())
                .filter(|fps| FPS_OPTIONS.contains(fps))
                .unwrap_or(DEFAULT_FPS),
        };
        (settings, value["display"].as_str().map(String::from))
    }

    fn text(&self, display: Option<&str>) -> String {
        format!(
            "{:#}\n",
            json!({
                "sound": self.sound,
                "mouse_shake_calls": self.mouse_shake_calls,
                "tutorial_done": self.tutorial_done,
                "size_percent": self.size_percent,
                "fps": self.fps,
                "display": display,
                "santa": self.santa,
            })
        )
    }

    pub fn load() -> (Self, Option<String>) {
        path()
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or_else(Default::default, |text| Self::parse(&text))
    }

    // Losing a preference must never interrupt play. Replace the file in one
    // step, so a crash cannot leave half of it behind.
    pub fn save(&self, display: Option<&str>) {
        let Some(path) = path() else { return };
        let write = || {
            fs::create_dir_all(path.parent().unwrap())?;
            let draft = path.with_extension("json.tmp");
            fs::write(&draft, self.text(display))?;
            fs::rename(draft, &path)
        };
        if let Err(e) = write() {
            eprintln!("Could not save {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_round_trip_and_bad_files_fall_back() {
        let s = Settings {
            sound: false,
            mouse_shake_calls: false,
            tutorial_done: true,
            size_percent: 150,
            fps: 120,
            santa: true,
        };
        assert_eq!(
            Settings::parse(&s.text(Some("DP-2"))),
            (s, Some("DP-2".into()))
        );
        for text in ["", "{", "[]", r#"{"sound": 3}"#, r#"{"display": 3}"#] {
            assert_eq!(Settings::parse(text), (Settings::default(), None));
        }
    }

    #[test]
    fn santa_toggle_survives_a_round_trip() {
        let (mut prefs, _) = Settings::parse(r#"{"sound":false}"#);
        assert!(!prefs.santa);
        prefs.santa = true;
        let (mut reopened, _) = Settings::parse(&prefs.text(None));
        assert!(reopened.santa);
        reopened.santa = false;
        let (disabled, _) = Settings::parse(&reopened.text(None));
        assert!(!disabled.santa);
        assert!(!disabled.sound);
        assert!(disabled.mouse_shake_calls);
    }

    #[test]
    fn size_shortcut_cycles_through_the_tray_choices() {
        let mut settings = Settings::default();
        for percent in [150, 200, 300, 500, 50, 100] {
            settings.size_percent = settings.next_size();
            assert_eq!(settings.size_percent, percent);
        }
    }

    #[test]
    fn old_settings_and_invalid_sizes_keep_the_original_scale() {
        let (original, display) = Settings::parse(r#"{"sound":false,"tutorial_done":true}"#);
        assert!(!original.sound && original.tutorial_done);
        assert!(original.mouse_shake_calls);
        assert_eq!(original.zoom(), 1.);
        assert_eq!(display, None);
        for size in ["-10", "49", "135", "201", "65636", "null", "1.2", r#""90""#] {
            let text = format!(r#"{{"sound":false,"tutorial_done":true,"size_percent":{size}}}"#);
            assert_eq!(Settings::parse(&text), (original, None));
        }
        for size_percent in SIZES {
            let settings = Settings {
                size_percent,
                ..original
            };
            assert_eq!(Settings::parse(&settings.text(None)), (settings, None));
        }
    }

    #[test]
    fn invalid_fps_falls_back_to_default() {
        let default = Settings::default();
        assert_eq!(default.fps, DEFAULT_FPS);
        for fps in ["-1", "0", "30", "90", "240", "null", r#""60""#] {
            let text = format!(r#"{{"fps":{fps}}}"#);
            assert_eq!(Settings::parse(&text), (default, None));
        }
        for fps in FPS_OPTIONS {
            let settings = Settings { fps, ..default };
            assert_eq!(Settings::parse(&settings.text(None)), (settings, None));
        }
    }
}
