use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub godot_path: Option<PathBuf>,
    pub export_project: Option<PathBuf>,
    pub export_subfolder: Option<String>,
}

/// Per-user settings folder. `MS_SETTINGS_DIR` overrides it, so tests never touch real settings.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("MS_SETTINGS_DIR") {
        return Some(PathBuf::from(dir));
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home().map(|h| h.join(".config")))
    };
    base.map(|b| b.join("material-studio"))
}

impl Settings {
    fn path() -> Option<PathBuf> {
        config_dir().map(|d| d.join("settings.json"))
    }

    /// Missing or unreadable settings mean defaults; they must never stop the app starting.
    pub fn load() -> Settings {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::path() else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self).expect("settings serialize"))
    }
}

/// The file dialog returns a `.app` folder on macOS; Godot's executable is inside it.
pub fn resolve_godot_path(p: PathBuf) -> PathBuf {
    if p.extension().is_some_and(|e| e == "app") {
        let inner = p.join("Contents/MacOS");
        if let Ok(mut entries) = std::fs::read_dir(&inner) {
            if let Some(Ok(e)) = entries.next() {
                return e.path();
            }
        }
    }
    p
}
