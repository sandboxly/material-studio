use crate::GodotError;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Finds a Godot 4 executable: explicit setting, `MS_GODOT`, `PATH`, then install locations.
pub fn find_godot(explicit: Option<&Path>) -> Result<PathBuf, GodotError> {
    if let Some(p) = explicit {
        godot_version(p)?;
        return Ok(p.to_path_buf());
    }
    if let Some(p) = std::env::var_os("MS_GODOT").filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        godot_version(&p)?;
        return Ok(p);
    }
    candidates().into_iter().find(|p| godot_version(p).is_ok()).ok_or(GodotError::NotFound)
}

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let names: &[&str] = if cfg!(windows) { &["godot.exe", "godot4.exe"] } else { &["godot", "godot4"] };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            out.extend(names.iter().map(|n| dir.join(n)));
        }
    }
    if cfg!(target_os = "macos") {
        let mut apps = vec![PathBuf::from("/Applications")];
        if let Some(home) = std::env::var_os("HOME") {
            apps.push(PathBuf::from(home).join("Applications"));
        }
        for dir in apps {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("Godot") && name.ends_with(".app") {
                    out.push(e.path().join("Contents/MacOS/Godot"));
                }
            }
        }
    }
    if cfg!(windows) {
        for var in ["ProgramFiles", "LOCALAPPDATA"] {
            let Some(base) = std::env::var_os(var) else { continue };
            let Ok(entries) = std::fs::read_dir(PathBuf::from(base).join("Godot")) else { continue };
            out.extend(entries.flatten().map(|e| e.path()).filter(|p| {
                let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                n.starts_with("godot") && n.ends_with(".exe") && !n.contains("console")
            }));
        }
    }
    out
}

/// Returns the version string, failing unless the executable is Godot 4.3 or newer.
pub fn godot_version(path: &Path) -> Result<String, GodotError> {
    let shown = path.display().to_string();
    let out = Command::new(path)
        .arg("--version")
        .output()
        .map_err(|e| GodotError::BadExecutable(shown.clone(), e.to_string()))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let line = text.lines().last().unwrap_or("").to_string();
    let mut parts = line.split('.');
    let major: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let minor: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    if major != 4 || minor < 3 {
        return Err(GodotError::BadExecutable(shown, format!("found version `{line}`, need 4.3 or newer")));
    }
    Ok(line)
}
