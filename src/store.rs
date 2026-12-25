//! Reads and writes budget.json. The version before each change is kept as budget.prev.json.

use crate::model::Budget;
use std::path::{Path, PathBuf};

/// BUDGET_PEEK_HOME, or .budget-peek in the home folder.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("BUDGET_PEEK_HOME").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".budget-peek")
}

pub fn file(dir: &Path) -> PathBuf {
    dir.join("budget.json")
}

fn prev(dir: &Path) -> PathBuf {
    dir.join("budget.prev.json")
}

/// None when there is no budget file yet.
pub fn load(dir: &Path) -> Result<Option<Budget>, String> {
    read_json(&file(dir))
}

pub fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<Option<T>, String> {
    let text = match std::fs::read_to_string(p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{} could not be read: {e}", p.display())),
    };
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map(Some)
        .map_err(|e| format!("{} has a mistake: {e}", p.display()))
}

pub fn save(dir: &Path, b: &Budget) -> Result<(), String> {
    let p = file(dir);
    let fail = |e: std::io::Error| format!("{} could not be written: {e}", p.display());
    std::fs::create_dir_all(dir).map_err(fail)?;
    if p.exists() {
        std::fs::copy(&p, prev(dir)).map_err(fail)?;
    }
    write_json(&p, b)
}

/// Writes beside the file and swaps it in, so a crash never leaves half a file.
pub fn write_json<T: serde::Serialize>(p: &Path, v: &T) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{} could not be written: {e}", p.display());
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let tmp = p.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&tmp, text).map_err(fail)?;
    std::fs::rename(&tmp, p).map_err(fail)
}

/// What other people owe, as one total. Zero when nothing was set.
pub fn owed(dir: &Path) -> Result<i64, String> {
    Ok(read_json(&dir.join("owed.json"))?.unwrap_or(0))
}

pub fn set_owed(dir: &Path, cents: i64) -> Result<(), String> {
    write_json(&dir.join("owed.json"), &cents)
}

/// Swaps the budget with the version before the last change; a second undo swaps back.
pub fn undo(dir: &Path) -> Result<(), String> {
    let old = std::fs::read_to_string(prev(dir)).map_err(|_| "There is no earlier version to go back to.".to_string())?;
    let b: Budget = serde_json::from_str(&old).map_err(|e| format!("The earlier version has a mistake: {e}"))?;
    save(dir, &b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_undo_round_trip() {
        let dir = std::env::temp_dir().join(format!("budget-peek-store-{}", std::process::id()));
        assert_eq!(load(&dir), Ok(None));
        assert!(undo(&dir).is_err());
        let mut b = crate::model::sample("2026-12-23".parse().unwrap());
        save(&dir, &b).unwrap();
        let first = b.clone();
        b.pay.weekly_cents = 1;
        save(&dir, &b).unwrap();
        undo(&dir).unwrap();
        assert_eq!(load(&dir).unwrap(), Some(first));
        undo(&dir).unwrap();
        assert_eq!(load(&dir).unwrap(), Some(b));
        std::fs::write(file(&dir), "{\"lines\": 3}").unwrap();
        assert!(load(&dir).unwrap_err().contains("has a mistake"));
        assert_eq!(owed(&dir), Ok(0));
        set_owed(&dir, 4_000).unwrap();
        assert_eq!(owed(&dir), Ok(4_000));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
