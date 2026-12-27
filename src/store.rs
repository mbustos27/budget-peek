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
    Err("budget-peek is saving another change and has not finished in 10 seconds. Nothing was changed.".into())
}

/// Writes the whole file to the disk before it takes the old one's place, so a crash or power cut never leaves half a file.
fn write_through(tmp: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

/// Writes beside the file and swaps it in.
pub fn write_json<T: serde::Serialize>(p: &Path, v: &T) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{} could not be written: {e}", p.display());
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let tmp = p.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    write_through(&tmp, &text).map_err(fail)?;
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

/// What a backup holds: everything made by hand or read from a bank. The web copy's key, the phone's address and
/// any service sign-in stay out, because the budget itself is readable in a backup.
const KEEP: [&str; 11] = [
    "budget.json",
    "shopping.json",
    "typed-prices.json",
    "trip.json",
    "spending.json",
    "splits.json",
    "months.json",
    "pay-months.json",
    "owed.json",
    "sorting.json",
    "phone-sorting.json",
];

/// Copies the budget into a new dated folder in `to` and reads it back. None when the newest copy there is the same.
/// Nothing in `to` is ever changed or removed.
pub fn backup(dir: &Path, to: &Path, with: &[PathBuf], stamp: &str) -> Result<Option<PathBuf>, String> {
    let fail = |p: &Path, e: std::io::Error| format!("{} could not be copied: {e}", p.display());
    let mut files = vec![];
    for p in KEEP.iter().map(|n| dir.join(n)).filter(|p| p.exists()).chain(with.iter().cloned()) {
        let name = p
            .file_name()
            .ok_or_else(|| format!("{} is not a file.", p.display()))?
            .to_os_string();
        if files.iter().any(|(n, _)| *n == name) {
            return Err(format!("Two files are named {}.", name.to_string_lossy()));
        }
        files.push((name, std::fs::read(&p).map_err(|e| fail(&p, e))?));
    }
    if !file(dir).exists() {
        return Err("There is no budget to copy yet.".into());
    }
    // Only the last folder is made, so a drive that is not connected is an error and not a new folder somewhere else.
    if !to.is_dir() {
        std::fs::create_dir(to).map_err(|e| format!("{} could not be made: {e}", to.display()))?;
    }
    let real = |p: &Path| p.canonicalize().map_err(|e| fail(p, e));
    if real(to)?.starts_with(real(dir)?) {
        return Err("That folder is inside the data folder. A backup belongs on another drive.".into());
    }
    let same = |at: &Path| {
        std::fs::read_dir(at).is_ok_and(|x| x.count() == files.len())
            && files.iter().all(|(n, body)| std::fs::read(at.join(n)).is_ok_and(|x| x == *body))
    };
    let dated = |n: &str| n.len() == stamp.len() && n.chars().all(|c| c.is_ascii_digit() || c == '-');
    let newest = std::fs::read_dir(to)
        .map_err(|e| fail(to, e))?
        .flatten()
        .filter(|x| dated(&x.file_name().to_string_lossy()))
        .map(|x| x.path())
        .max();
    if newest.is_some_and(|n| same(&n)) {
        return Ok(None);
    }
    // The dated name comes last, so a copy that stopped halfway never looks like a whole one.
    let (part, done) = (to.join(format!("{stamp}.part")), to.join(stamp));
    std::fs::create_dir(&part).map_err(|e| fail(&part, e))?;
    for (n, body) in &files {
        std::fs::write(part.join(n), body).map_err(|e| fail(&part.join(n), e))?;
    }
    if !same(&part) {
        return Err(format!("The copy in {} does not read back the same.", part.display()));
    }
    std::fs::rename(&part, &done).map_err(|e| fail(&done, e))?;
    Ok(Some(done))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_is_whole_dated_and_leaves_the_key_out() {
        let root = std::env::temp_dir().join(format!("budget-peek-backup-{}", std::process::id()));
        let (dir, to) = (root.join("data"), root.join("copies"));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(backup(&dir, &to, &[], "2026-12-25-070000").is_err(), "no budget yet");
        let mut b = crate::model::sample("2026-12-23".parse().unwrap());
        save(&dir, &b).unwrap();
        for secret in ["seal.key", "alerts.json", "simplefin.json"] {
            std::fs::write(dir.join(secret), "private").unwrap();
        }
        std::fs::write(root.join("extra.txt"), "mine").unwrap();
        let go = |stamp: &str| backup(&dir, &to, &[root.join("extra.txt")], stamp);
        let one = go("2026-12-25-070000").unwrap().unwrap();
        let mut names: Vec<_> = std::fs::read_dir(&one)
            .unwrap()
            .map(|x| x.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["budget.json", "extra.txt"]);
        assert_eq!(load(&one).unwrap(), Some(b.clone()));
        assert_eq!(go("2026-12-26-070000"), Ok(None), "nothing changed");
        b.pay.weekly_cents += 1;
        save(&dir, &b).unwrap();
        assert!(go("2026-12-27-070000").unwrap().is_some());
        assert!(one.exists(), "the older copy stays");
        assert!(backup(&dir, &dir.join("copies"), &[], "2026-12-28-070000")
            .unwrap_err()
            .contains("another drive"));
        assert!(backup(&dir, &root.join("gone/copies"), &[], "2026-12-28-070000").is_err());
        assert!(!root.join("gone").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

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
