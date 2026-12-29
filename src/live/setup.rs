//! Telling Claude's application on this computer about the editor: an entry of its
//! `claude_desktop_config.json`, put there and taken away at a click. What else is in the
//! file stays as it is.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const NAME: &str = "openagus";

/// How this computer's Claude stands to this program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// No Claude application.
    NoClaude,
    /// It does not know of the editor.
    Unknown,
    /// It knows of one in another folder.
    Elsewhere,
    Ready,
}

/// Claude's settings folders (on Windows it has one of two, by how it was installed).
pub fn folders() -> Vec<PathBuf> {
    let mut all = Vec::new();
    if cfg!(windows) {
        if let Some(d) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            for e in std::fs::read_dir(d.join("Packages")).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with("Claude_") {
                    all.push(e.path().join("LocalCache").join("Roaming").join("Claude"));
                }
            }
        }
        all.extend(std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Claude")));
    } else if cfg!(target_os = "macos") {
        all.push(crate::install::home().join("Library/Application Support/Claude"));
    } else {
        all.push(crate::install::home().join(".config/Claude"));
    }
    all.retain(|d| d.is_dir());
    all
}

fn read(folder: &Path) -> Result<Value, String> {
    let p = folder.join("claude_desktop_config.json");
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({})),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(json!({}));
    }
    // (a file that cannot be read is somebody's all the same: it is not written over)
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{}: {e}", p.display()))?;
    if v.is_object() && v.get("mcpServers").is_none_or(|m| m.is_object()) { Ok(v) } else { Err(format!("{}: ?", p.display())) }
}

fn write(folder: &Path, v: &Value) -> Result<(), String> {
    let p = folder.join("claude_desktop_config.json");
    let tell = |e: std::io::Error| format!("{}: {e}", p.display());
    if p.exists() {
        std::fs::copy(&p, folder.join("claude_desktop_config.before-openagus.json")).map_err(tell)?;
    }
    let new = folder.join("claude_desktop_config.openagus.tmp");
    std::fs::write(&new, serde_json::to_string_pretty(v).unwrap_or_default()).map_err(tell)?;
    std::fs::rename(&new, &p).map_err(tell)
}

fn entry(exe: &Path) -> Value {
    json!({ "command": exe.to_string_lossy(), "args": ["--mcp-live"] })
}

pub fn look(folders: &[PathBuf], exe: &Path) -> Found {
    if folders.is_empty() {
        return Found::NoClaude;
    }
    let had: Vec<Option<Value>> = folders.iter().map(|f| read(f).ok().and_then(|v| v["mcpServers"].get(NAME).cloned())).collect();
    if had.iter().all(|h| h.as_ref().is_some_and(|h| h["command"] == entry(exe)["command"])) {
        Found::Ready
    } else if had.iter().any(|h| h.is_some()) {
        Found::Elsewhere
    } else {
        Found::Unknown
    }
}

pub fn add(folders: &[PathBuf], exe: &Path) -> Result<(), String> {
    for f in folders {
        let mut v = read(f)?;
        v["mcpServers"][NAME] = entry(exe);
        write(f, &v)?;
    }
    Ok(())
}

pub fn remove(folders: &[PathBuf]) -> Result<(), String> {
    for f in folders {
        let mut v = read(f)?;
        if v.get_mut("mcpServers").and_then(|m| m.as_object_mut()).and_then(|m| m.remove(NAME)).is_some() {
            write(f, &v)?;
        }
    }
    Ok(())
}

/// This program, as another one is to start it.
pub fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// The line that tells Claude Code.
pub fn for_code(exe: &Path) -> String {
    format!("claude mcp add --scope user {NAME} -- \"{}\" --mcp-live", exe.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_is_told_and_what_else_it_had_stays() {
        let d = std::env::temp_dir().join(format!("openagus-claude-{}", std::process::id()));
        let (a, b) = (d.join("a"), d.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let file = a.join("claude_desktop_config.json");
        std::fs::write(&file, "\u{feff}{\"theme\": \"dark\", \"mcpServers\": {\"other\": {\"command\": \"x\"}}}").unwrap();
        let both = [a.clone(), b.clone()];
        let exe = Path::new("C:\\Juegos\\Open Agus\\OpenAgus.exe");
        assert_eq!(look(&[], exe), Found::NoClaude);
        assert_eq!(look(&both, exe), Found::Unknown);
        add(&both, exe).unwrap();
        assert_eq!(look(&both, exe), Found::Ready);
        assert_eq!(look(&both, Path::new("D:\\OpenAgus.exe")), Found::Elsewhere);
        let v = read(&a).unwrap();
        assert!(v["theme"] == "dark" && v["mcpServers"]["other"]["command"] == "x" && v["mcpServers"]["openagus"]["args"][0] == "--mcp-live");
        assert!(a.join("claude_desktop_config.before-openagus.json").exists());
        remove(&both).unwrap();
        assert!(look(&both, exe) == Found::Unknown && read(&a).unwrap()["mcpServers"]["other"]["command"] == "x");
        // one that cannot be read is left alone
        std::fs::write(&file, "{ \"theme\": ").unwrap();
        assert!(add(&both, exe).is_err() && remove(&both).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"theme\": ");
        let _ = std::fs::remove_dir_all(d);
    }
}
