//! Sorting from the phone. The hosted page encrypts each change with the budget's key and leaves it with the
//! host; this computer collects them (tools/moves.mjs), opens them here and sorts as the window would.
//! Each change has an id and is used once, so an old one that is handed over again does nothing.

use crate::spend::Rule;
use crate::{list, prices, push, seal, sort, spend, store};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const AAD: &[u8] = b"budget-peek/move/1";
/// Ids that are remembered. The host drops a change after 30 days.
const KEEP: usize = 1000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sent {
    id: String,
    /// Milliseconds since 1970, for the order.
    at: i64,
    #[serde(default, rename = "move")]
    to: Option<sort::Move>,
    /// Items on the shopping list, the way they are now.
    #[serde(default)]
    items: Option<Vec<list::Item>>,
    /// A purchase split in two, or put back together.
    #[serde(default)]
    split: Option<sort::Cut>,
    /// A price seen in a store, for something on the list.
    #[serde(default)]
    price: Option<prices::Typed>,
    /// The keys that let an alert carry words to that phone.
    #[serde(default)]
    phone: Option<push::Phone>,
    /// The id of a change to take back.
    #[serde(default)]
    undo: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Done {
    ids: Vec<String>,
    /// The last change made, and the rules it left. Only that one can be taken back later.
    last: Option<(String, Vec<Rule>)>,
}

fn switch(dir: &Path) -> PathBuf {
    dir.join("phone-sorting.json")
}

/// Off until `peek sorting on --phone`.
pub fn enabled(dir: &Path) -> bool {
    matches!(store::read_json(&switch(dir)), Ok(Some(true)))
}

pub fn enable(dir: &Path, on: bool) -> Result<(), String> {
    store::write_json(&switch(dir), &on)
}

/// Makes the changes in `file`, a JSON list of what the page sent. One line for each. A change that cannot be
/// made is said and left out; an error means none of the rest was looked at, and they can be handed over again.
pub fn apply(dir: &Path, file: &Path) -> Result<Vec<String>, String> {
    if !enabled(dir) {
        return Err("Sorting from the phone is off. `peek sorting on --phone` turns it on.".into());
    }
    let texts: Vec<String> = store::read_json(file)?.unwrap_or_default();
    let mut opener = seal::Opener::new(seal::key(dir, false)?);
    let (mut sent, mut said) = (vec![], vec![]);
    for t in &texts {
        match opener
            .open(t, AAD)
            .and_then(|v| serde_json::from_slice::<Sent>(&v).map_err(|e| e.to_string()))
        {
            Ok(x) => sent.push(x),
            Err(_) => said.push("A change from the phone could not be opened with this budget's key.".to_string()),
        }
    }
    sent.sort_by_key(|x| x.at);
    let p = dir.join("moves-done.json");
    let mut done: Done = store::read_json(&p)?.unwrap_or_default();
    // Taken back before it was ever made: neither is needed.
    let here: HashSet<String> = sent.iter().map(|x| x.id.clone()).collect();
    let never: HashSet<String> = sent
        .iter()
        .filter_map(|x| x.undo.clone())
        .filter(|u| here.contains(u) && !done.ids.contains(u))
        .collect();
    for x in sent {
        if done.ids.contains(&x.id) {
            continue;
        }
        // Noted first: a change is never made twice, even if this stops halfway.
        done.ids.push(x.id.clone());
        let extra = done.ids.len().saturating_sub(KEEP);
        done.ids.drain(..extra);
        store::write_json(&p, &done)?;
        let dropped = never.contains(&x.id) || x.undo.as_ref().is_some_and(|u| never.contains(u));
        if let Some(items) = x.items {
            // The list has its own rules, so what can be taken back stays the same.
            let n = items.len();
            said.push(match list::put(dir, items, x.at) {
                Ok(()) => format!("Shopping list: {n} changed."),
                Err(e) => format!("Not changed: {e}"),
            });
            continue;
        }
        if let Some(t) = x.price {
            let t = prices::Typed { at: x.at, ..t };
            said.push(match prices::put(dir, t, chrono::Local::now().date_naive()) {
                Ok(()) => "Shopping list: a store's price changed.".into(),
                Err(e) => format!("Not changed: {e}"),
            });
            continue;
        }
        if let Some(p) = x.phone {
            said.push(match push::learn(dir, p) {
                Ok(()) => "The phone's alerts can carry their own words now.".into(),
                Err(e) => format!("Not changed: {e}"),
            });
            continue;
        }
        if let Some(c) = x.split {
            // The page takes one back with another split, so this stays out of the undo too.
            let b = store::load(dir)?.unwrap_or_default();
            said.push(match sort::split(dir, &c, &b.covered()) {
                Ok(()) if c.part == 0 => format!("{} is in one piece again.", c.name),
                Ok(()) => format!("{} is split, with a part in {}.", c.name, c.category),
                Err(e) => format!("Not changed: {e}"),
            });
            continue;
        }
        let made = match (&x.to, &x.undo) {
            _ if dropped => continue,
            (Some(m), None) => {
                let b = store::load(dir)?.unwrap_or_default();
                sort::sort(dir, m, &b.covered()).map(|()| format!("{} goes in {}.", m.name, m.category))
            }
            (None, Some(u)) => match &done.last {
                Some((id, rules)) if id == u && *rules == spend::load(dir)?.rules => {
                    sort::undo(dir).map(|()| "The last change was taken back.".to_string())
                }
                _ => Err("A change was not taken back: something was sorted after it.".into()),
            },
            _ => Err("A change from the phone was not understood.".into()),
        };
        match made {
            Ok(s) => {
                done.last = x.to.is_some().then_some((x.id, spend::load(dir)?.rules));
                store::write_json(&p, &done)?;
                said.push(s);
            }
            Err(e) => said.push(format!("Not changed: {e}")),
        }
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spend::{Purchase, Spending};
    use serde_json::{json, Value};

    #[test]
    fn changes_are_made_once_in_order_and_taken_back() {
        let dir = std::env::temp_dir().join(format!("budget-peek-moves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let buy = |day: &str, merchant: &str, category: &str| Purchase {
            date: day.parse().unwrap(),
            merchant: merchant.into(),
            category: category.into(),
            cents: 500,
            seen: None,
        };
        let s = Spending {
            purchases: vec![buy("2027-01-02", "CAFE ONE", "Coffee"), buy("2027-01-03", "BOOK BARN", "Shopping")],
            ..Default::default()
        };
        spend::save(&dir, &s).unwrap();
        let key = seal::key(&dir, false).unwrap();
        let f = dir.join("in.json");
        let go = |items: &[Value]| {
            let t: Vec<String> = items
                .iter()
                .map(|v| seal::seal_as(&key, v.to_string().as_bytes(), AAD).unwrap())
                .collect();
            store::write_json(&f, &t).unwrap();
            apply(&dir, &f)
        };
        let to = |id: &str, at: i64, name: &str, day: &str, category: &str| json!({ "id": id, "at": at, "move": { "date": day, "name": name, "cents": 500, "category": category, "always": false } });
        let cats = || {
            let s = spend::load(&dir).unwrap();
            s.purchases.iter().map(|p| s.sort(p).0).collect::<Vec<_>>()
        };
        let cafe = |id: &str, at, c: &str| to(id, at, "CAFE ONE", "2027-01-02", c);
        assert!(go(&[]).unwrap_err().contains("is off"));
        enable(&dir, true).unwrap();
        // The later one wins, whatever order they come in.
        assert_eq!(go(&[cafe("b", 2, "Coffee"), cafe("a", 1, "Shopping")]).unwrap().len(), 2);
        assert_eq!(cats(), ["Coffee", "Shopping"]);
        let c = cafe("c", 3, "Shopping");
        assert_eq!(go(std::slice::from_ref(&c)).unwrap(), ["CAFE ONE goes in Shopping."]);
        assert_eq!(
            go(&[json!({ "id": "d", "at": 4, "undo": "c" })]).unwrap(),
            ["The last change was taken back."]
        );
        assert_eq!(cats(), ["Coffee", "Shopping"]);
        assert!(go(&[c]).unwrap().is_empty(), "handed over again");
        assert_eq!(cats(), ["Coffee", "Shopping"]);
        // The list travels the same way, and does not get in the way of an undo.
        let soap = |id: &str, at: i64, done: bool| json!({ "id": id, "at": at, "items": [{ "id": "item-0001", "name": "Soap", "cents": null, "done": done, "gone": false }] });
        assert_eq!(
            go(&[soap("n", 6, true), soap("m", 5, false)]).unwrap(),
            ["Shopping list: 1 changed."; 2]
        );
        assert!(go(&[soap("m", 5, false)]).unwrap().is_empty(), "handed over again");
        assert!(list::load(&dir).unwrap()[0].done);
        // Taken back before this computer saw it.
        assert!(go(&[cafe("e", 5, "Shopping"), json!({ "id": "f", "at": 6, "undo": "e" })])
            .unwrap()
            .is_empty());
        assert_eq!(cats(), ["Coffee", "Shopping"]);
        // Something else was sorted since, so that one stays.
        go(&[cafe("g", 7, "Shopping"), to("h", 8, "BOOK BARN", "2027-01-03", "Coffee")]).unwrap();
        assert!(go(&[json!({ "id": "i", "at": 9, "undo": "g" })]).unwrap()[0].contains("not taken back"));
        assert_eq!(cats(), ["Shopping", "Coffee"]);
        // One that cannot be made, one that is unreadable, and one sealed as a budget stop nothing.
        let budget = seal::seal(&key, cafe("j", 10, "Coffee").to_string().as_bytes()).unwrap();
        let gone = seal::seal_as(&key, to("k", 11, "NO SUCH", "2027-01-02", "Coffee").to_string().as_bytes(), AAD).unwrap();
        let good = seal::seal_as(&key, cafe("l", 12, "Coffee").to_string().as_bytes(), AAD).unwrap();
        store::write_json(&f, &["junk".to_string(), budget, gone, good]).unwrap();
        let said = apply(&dir, &f).unwrap();
        assert_eq!(said.iter().filter(|x| x.contains("could not be opened")).count(), 2);
        assert_eq!(said.iter().filter(|x| x.starts_with("Not changed")).count(), 1);
        assert_eq!(cats(), ["Coffee", "Coffee"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
