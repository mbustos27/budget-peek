//! The shopping list: what to buy, with an optional price. Ticking something is not spending; the bank's purchase is.
//! Each change says how one item is now, and the newest one wins, so two phones and this computer can all change it.

use crate::store;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "shopping.json";
const MOST: usize = 200;
/// A removed item is remembered for longer than a change can wait for this computer, so an older one cannot bring it back.
const REMEMBER: i64 = 45 * 86_400_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub cents: Option<i64>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub gone: bool,
    /// When it was last changed, in milliseconds since 1970.
    #[serde(default)]
    pub at: i64,
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn all(dir: &Path) -> Result<Vec<Item>, String> {
    Ok(store::read_json(&dir.join(FILE))?.unwrap_or_default())
}

/// What is on the list, in the order it was added.
pub fn load(dir: &Path) -> Result<Vec<Item>, String> {
    Ok(all(dir)?.into_iter().filter(|x| !x.gone).collect())
}

fn check(x: &Item) -> Result<(), String> {
    if !(8..=40).contains(&x.id.len()) || !x.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("An item on the list was not understood.".into());
    }
    if x.name.trim().is_empty() || x.name.chars().count() > 80 || x.name.chars().any(char::is_control) {
        return Err("An item needs a name of up to 80 letters.".into());
    }
    if x.cents.is_some_and(|c| !(1..10_000_000).contains(&c)) {
        return Err("A price is above $0 and under $100,000.".into());
    }
    Ok(())
}

/// Puts items on the list the way they are given. One that was changed later than `at` stays as it is.
pub fn put(dir: &Path, items: Vec<Item>, at: i64) -> Result<(), String> {
    items.iter().try_for_each(check)?;
    // A phone with a fast clock does not win over every later change.
    let at = at.min(now());
    let mut list = all(dir)?;
    for x in items {
        let new = Item {
            name: x.name.trim().into(),
            at,
            ..x
        };
        match list.iter_mut().find(|o| o.id == new.id) {
            Some(old) if old.at <= at => *old = new,
            Some(_) => {}
            None => list.push(new),
        }
    }
    list.retain(|x| !x.gone || x.at > now() - REMEMBER);
    if list.iter().filter(|x| !x.gone).count() > MOST {
        return Err(format!("The list holds {MOST} items."));
    }
    store::write_json(&dir.join(FILE), &list)
}

pub fn add(dir: &Path, name: &str, cents: Option<i64>) -> Result<(), String> {
    let mut raw = [0u8; 16];
    SystemRandom::new()
        .fill(&mut raw)
        .map_err(|_| "This computer gave no random number.")?;
    let item = Item {
        id: raw.iter().map(|b| format!("{b:02x}")).collect(),
        name: name.into(),
        cents,
        done: false,
        gone: false,
        at: 0,
    };
    put(dir, vec![item], now())
}

/// The item with this number on the printed list, this name, or a name only it has a part of.
pub fn find(list: &[Item], what: &str) -> Result<Item, String> {
    let low = what.trim().to_lowercase();
    if let Some(x) = low.parse::<usize>().ok().and_then(|n| list.get(n.checked_sub(1)?)) {
        return Ok(x.clone());
    }
    let whole: Vec<&Item> = list.iter().filter(|x| x.name.to_lowercase() == low).collect();
    let part: Vec<&Item> = list.iter().filter(|x| x.name.to_lowercase().contains(&low)).collect();
    match (&whole[..], &part[..]) {
        ([x, ..], _) | ([], [x]) => Ok((*x).clone()),
        ([], []) => Err(format!("\"{what}\" is not on the list.")),
        _ => Err(format!("\"{what}\" fits {} items. `peek list` shows their numbers.", part.len())),
    }
}

/// Made-up items for the window's first look around.
pub fn sample() -> Vec<Item> {
    let item = |id: &str, name: &str, cents, done| Item {
        id: id.into(),
        name: name.into(),
        cents,
        done,
        gone: false,
        at: 0,
    };
    vec![
        item("sample-1", "Dish soap", Some(449), false),
        item("sample-2", "Light bulbs", None, false),
        item("sample-3", "Paper towels", Some(1299), true),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_change_wins_in_either_order_and_a_removed_item_stays_removed() {
        let dir = std::env::temp_dir().join(format!("budget-peek-list-{}", std::process::id()));
        let item = |done, gone| Item {
            id: "abcd-1234".into(),
            name: " Soap ".into(),
            cents: Some(500),
            done,
            gone,
            at: 0,
        };
        for flip in [false, true] {
            let _ = std::fs::remove_dir_all(&dir);
            let mut go = [(item(false, false), 10), (item(true, false), 20)];
            if flip {
                go.reverse();
            }
            for (x, at) in go {
                put(&dir, vec![x], at).unwrap();
            }
            let l = load(&dir).unwrap();
            assert_eq!((l.len(), &*l[0].name, l[0].done), (1, "Soap", true));
        }
        let t = now();
        put(&dir, vec![item(false, true)], t).unwrap();
        put(&dir, vec![item(false, false)], t - 5).unwrap();
        assert!(load(&dir).unwrap().is_empty(), "an older change came late");
        put(&dir, vec![item(false, false)], t + 1).unwrap();
        assert_eq!(load(&dir).unwrap().len(), 1, "undo brings it back");
        put(&dir, vec![item(true, false)], t + 9_000_000_000).unwrap();
        assert!(load(&dir).unwrap()[0].at <= now(), "a clock that runs ahead");
        for bad in [
            Item {
                name: " ".into(),
                ..item(false, false)
            },
            Item {
                name: "x".repeat(81),
                ..item(false, false)
            },
            Item {
                cents: Some(0),
                ..item(false, false)
            },
            Item {
                id: "../x".into(),
                ..item(false, false)
            },
        ] {
            assert!(put(&dir, vec![bad], now()).is_err());
        }
        assert_eq!(load(&dir).unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_item_is_found_by_number_name_or_part() {
        let l = sample();
        let name = |w: &str| find(&l, w).map(|x| x.name);
        assert_eq!(name("2").unwrap(), "Light bulbs");
        assert_eq!(name("dish SOAP").unwrap(), "Dish soap");
        assert_eq!(name("towels").unwrap(), "Paper towels");
        assert!(name("p").unwrap_err().contains("fits 2 items"));
        assert!(name("9").unwrap_err().contains("not on the list"));
    }
}
