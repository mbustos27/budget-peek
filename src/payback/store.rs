//! ledger.json and its earlier version, in ~/.payback unless PAYBACK_HOME says otherwise.

use super::model::{Ledger, Purchase};
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("PAYBACK_HOME").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    home.map(PathBuf::from).unwrap_or_default().join(".payback")
}

/// None when the file is not there yet.
pub fn read<T: DeserializeOwned>(p: &Path) -> Result<Option<T>, String> {
    match std::fs::read_to_string(p) {
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}'))
            .map(Some)
            .map_err(|e| format!("{} has a mistake: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} could not be read: {e}", p.display())),
    }
}

/// Held while a change is read, made and saved, so the window and a command never save over each other.
/// It lets go when dropped, also when the program is ended.
pub fn lock(dir: &Path) -> Result<std::fs::File, String> {
    let p = dir.join("changing.lock");
    let fail = |e: std::io::Error| format!("{} could not be opened: {e}", p.display());
    std::fs::create_dir_all(dir).map_err(fail)?;
    let f = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&p)
        .map_err(fail)?;
    for _ in 0..200 {
        match f.try_lock() {
            Ok(()) => return Ok(f),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(std::fs::TryLockError::Error(e)) => return Err(fail(e)),
        }
    }
    Err("Payback is saving another change and has not finished in 10 seconds. Nothing was changed.".into())
}

/// Writes the whole file to the disk before it takes the old one's place, so a crash or power cut never leaves half a file.
fn write_through(tmp: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

fn write<T: Serialize>(p: &Path, v: &T) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{} could not be written: {e}", p.display());
    let tmp = p.with_extension("json.tmp");
    write_through(&tmp, &(serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n")).map_err(fail)?;
    std::fs::rename(&tmp, p).map_err(fail)
}

pub fn load(dir: &Path) -> Result<Ledger, String> {
    let hint = |e| match dir.join("ledger.prev.json").exists() {
        true => format!("{e}. `peek payback undo` goes back to the version before the last change."),
        false => e,
    };
    Ok(read(&dir.join("ledger.json")).map_err(hint)?.unwrap_or_default())
}

/// The purchases to pick from. They are a copy of bank rows, so undo leaves them alone.
pub fn purchases(dir: &Path) -> Result<Vec<Purchase>, String> {
    Ok(read(&dir.join("purchases.json"))?.unwrap_or_default())
}

pub fn save_purchases(dir: &Path, p: &[Purchase]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    write(&dir.join("purchases.json"), &p)
}

/// Saves, and keeps the version before as ledger.prev.json. An unchanged ledger is not written.
pub fn save(dir: &Path, l: &Ledger) -> Result<(), String> {
    let old = load(dir)?;
    if old == *l {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    write(&dir.join("ledger.prev.json"), &old)?;
    write(&dir.join("ledger.json"), l)
}

/// Swaps in the version before the last change. A second undo swaps back. A damaged ledger is set aside instead.
pub fn undo(dir: &Path) -> Result<String, String> {
    let _held = lock(dir)?;
    let old: Ledger = read(&dir.join("ledger.prev.json"))?.ok_or("There is no earlier version to go back to.")?;
    let p = dir.join("ledger.json");
    if read::<Ledger>(&p).is_ok() {
        save(dir, &old)?;
        return Ok("Undone.".into());
    }
    let aside = dir.join(format!("ledger.damaged-{}.json", chrono::Local::now().format("%Y-%m-%d-%H%M%S")));
    std::fs::rename(&p, &aside).map_err(|e| format!("{} could not be set aside: {e}", p.display()))?;
    write(&p, &old)?;
    Ok(format!(
        "Went back to the version before the last change. The damaged file is kept: {}",
        aside.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("payback-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn changes_made_at_the_same_moment_are_all_kept() {
        let d = folder("both");
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..25 {
                        crate::payback::change(&d, |l| {
                            l.last_id += 1;
                            Ok(())
                        })
                        .unwrap();
                    }
                });
            }
        });
        assert_eq!(load(&d).unwrap().last_id, 100);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn undo_works_on_a_damaged_ledger_and_keeps_it() {
        let d = folder("damaged");
        let set = |n| {
            crate::payback::change(&d, |l| {
                l.last_id = n;
                Ok(())
            })
        };
        set(1).unwrap();
        set(2).unwrap();
        std::fs::write(d.join("ledger.json"), "{oops").unwrap();
        assert!(set(3).unwrap_err().contains("payback undo"));
        let said = undo(&d).unwrap();
        assert_eq!(load(&d).unwrap().last_id, 1);
        let aside = said.split("kept: ").nth(1).unwrap();
        assert_eq!(std::fs::read_to_string(aside).unwrap(), "{oops");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
