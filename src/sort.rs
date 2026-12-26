//! Sorting from the window: one tapped purchase, or every one from that store, goes in another category.
//! Only the sorting rules change, never a purchase. The rules before the last move are kept for one undo.

use crate::spend::{self, Purchase, Rule, Spending, UNSORTED};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The purchase as the page shows it, and where it goes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub date: NaiveDate,
    pub name: String,
    pub cents: i64,
    pub category: String,
    /// Every purchase from this store, not only this one.
    #[serde(default)]
    pub always: bool,
}

/// The purchase as the page shows it, how much of it goes in another category, and which one. A part of 0 puts
/// it back together.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cut {
    pub date: NaiveDate,
    pub name: String,
    pub cents: i64,
    pub part: i64,
    #[serde(default)]
    pub category: String,
}

#[derive(Serialize, Deserialize)]
struct Last {
    before: Vec<Rule>,
    after: Vec<Rule>,
}

/// Off until `peek sorting on`. A file of its own, so an earlier version still reads the rest.
pub fn enabled(dir: &Path) -> bool {
    matches!(crate::store::read_json(&dir.join("sorting.json")), Ok(Some(true)))
}

pub fn enable(dir: &Path, on: bool) -> Result<(), String> {
    crate::store::write_json(&dir.join("sorting.json"), &on)
}

/// One line for each move and undo, with the name the page shows, so a hidden store stays hidden here too.
fn note(dir: &Path, what: &str) -> Result<(), String> {
    use std::io::Write;
    let p = dir.join("sort.log");
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .and_then(|mut f| writeln!(f, "{}  {what}", chrono::Local::now().format("%Y-%m-%d %H:%M")))
        .map_err(|e| format!("{} could not be written: {e}", p.display()))
}

fn last(dir: &Path) -> PathBuf {
    dir.join("sort-undo.json")
}

/// The categories in use: the ones on purchases and rules, and the budget lines' own.
pub fn categories(s: &Spending, lines: &[&str]) -> Vec<String> {
    let all = s
        .rules
        .iter()
        .map(|r| &*r.category)
        .chain(s.purchases.iter().map(|p| &*p.category))
        .chain(lines.iter().copied());
    let mut seen = BTreeSet::new();
    let mut v: Vec<String> = all
        .filter(|c| !c.trim().is_empty() && *c != UNSORTED && seen.insert(c.to_lowercase()))
        .map(String::from)
        .collect();
    v.sort_by_key(|c| c.to_lowercase());
    v
}

/// The start of a bank's name for a store, up to the first word that changes from one purchase to the next.
pub(crate) fn store_text(merchant: &str) -> Option<String> {
    let steady = |w: &&str| w.chars().filter(char::is_ascii_digit).count() < 4;
    let words: Vec<&str> = merchant.split_whitespace().take_while(steady).collect();
    // Taken from the name itself, so double spaces inside it still match.
    let end = words.last().map(|w| w.as_ptr() as usize - merchant.as_ptr() as usize + w.len())?;
    let text = merchant[..end].trim();
    (text.chars().filter(|c| c.is_alphabetic()).count() >= 4).then(|| text.to_string())
}

/// What the rules become. The purchase is found by what the page shows of it.
fn apply(s: &mut Spending, m: &Move, lines: &[&str]) -> Result<(), String> {
    let category = categories(s, lines)
        .into_iter()
        .find(|c| *c == m.category)
        .ok_or("That category is not in the budget.")?;
    let p: Purchase = s
        .purchases
        .iter()
        .find(|p| p.date == m.date && p.cents == m.cents && !s.ignored(&p.merchant) && s.sort(p).1 == m.name)
        .cloned()
        .ok_or("That purchase is not in the list any more. The page has the current one in a moment.")?;
    let rule = s.rule(&p).cloned();
    let old = rule.clone().unwrap_or_default();
    // A hidden store stays hidden under the same name, and only this purchase moves.
    let store = if m.always && !old.private {
        Some(
            store_text(&p.merchant)
                .ok_or("The bank's name for this store is too short to tell it from others. \"Only this one\" works.")?,
        )
    } else {
        None
    };
    let one_day =
        |r: &Rule| r.private == old.private && r.from == Some(p.date) && r.to == Some(p.date) && r.text.eq_ignore_ascii_case(&p.merchant);
    s.rules.retain(|r| !one_day(r));
    let new = match store {
        None => Rule {
            text: p.merchant.clone(),
            from: Some(p.date),
            to: Some(p.date),
            ..old
        },
        Some(text) => {
            // An equal or longer text wins over a shorter one, so that rule itself changes.
            let text = if old.text.len() > text.len() && old.from.is_none() && old.to.is_none() {
                old.text.clone()
            } else {
                text
            };
            s.rules
                .retain(|r| r.private || r.from.is_some() || r.to.is_some() || !r.text.eq_ignore_ascii_case(&text));
            Rule {
                text,
                from: None,
                to: None,
                ..old
            }
        }
    };
    s.rules.push(Rule {
        category: category.clone(),
        ..new
    });
    if s.sort(&p).0 != category {
        return Err("Another rule for these days decides this one. `peek spend rules` lists it.".into());
    }
    Ok(())
}

pub fn sort(dir: &Path, m: &Move, lines: &[&str]) -> Result<(), String> {
    let mut s = spend::load(dir)?;
    let before = s.rules.clone();
    let was = s
        .purchases
        .iter()
        .find(|p| p.date == m.date && p.cents == m.cents && s.sort(p).1 == m.name)
        .map(|p| s.sort(p).0)
        .unwrap_or_default();
    apply(&mut s, m, lines)?;
    // The line comes first: a change that cannot be noted is not made.
    // A hidden store moves one purchase at a time, also when every one was asked for.
    let wide = s.rules.last().is_some_and(|r| r.from.is_none());
    let which = if wide { "every one from this store" } else { "only this one" };
    note(
        dir,
        &format!(
            "{} {} on {}: {was} to {}, {which}",
            m.name,
            crate::model::money(m.cents),
            m.date,
            m.category
        ),
    )?;
    crate::store::write_json(
        &last(dir),
        &Last {
            before,
            after: s.rules.clone(),
        },
    )?;
    spend::save(dir, &s)
}

/// Splits a purchase in two, or puts it back together. The purchase itself and the rules stay as they are.
pub fn split(dir: &Path, c: &Cut, lines: &[&str]) -> Result<(), String> {
    let s = spend::load(dir)?;
    let at = s
        .purchases
        .iter()
        .position(|p| p.date == c.date && p.cents == c.cents && !s.ignored(&p.merchant) && s.sort(p).1 == c.name)
        .ok_or("That purchase is not in the list any more. The page has the current one in a moment.")?;
    let old = s.split_purchases().get(&at).copied();
    let mut all = s.splits.clone();
    if let Some(n) = old {
        all.remove(n);
    }
    let what = format!("{} {} on {}", c.name, crate::model::money(c.cents), c.date);
    if c.part == 0 {
        note(dir, &format!("{what}: back in one piece"))?;
        return spend::save_splits(dir, &all);
    }
    if c.part < 0 || c.part >= c.cents {
        return Err("The part has to be above $0 and under the whole price.".into());
    }
    if !categories(&s, lines).contains(&c.category) {
        return Err("That category is not in the budget.".into());
    }
    let p = &s.purchases[at];
    all.push(spend::Split {
        date: p.date,
        merchant: p.merchant.clone(),
        cents: p.cents,
        part: c.part,
        category: c.category.clone(),
    });
    note(dir, &format!("{what}: {} of it to {}", crate::model::money(c.part), c.category))?;
    spend::save_splits(dir, &all)
}

/// Puts the rules back, unless they were changed somewhere else since.
pub fn undo(dir: &Path) -> Result<(), String> {
    let l: Last = crate::store::read_json(&last(dir))?.ok_or("There is no move to undo.")?;
    let mut s = spend::load(dir)?;
    if s.rules != l.after {
        return Err("The rules were changed since that move, so it was not undone.".into());
    }
    s.rules = l.before;
    note(dir, "Last move undone")?;
    spend::save(dir, &s)?;
    std::fs::remove_file(last(dir)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    fn buy(date: &str, merchant: &str, category: &str, cents: i64) -> Purchase {
        Purchase {
            date: d(date),
            merchant: merchant.into(),
            category: category.into(),
            cents,
            seen: None,
        }
    }
    fn rule(text: &str, category: &str) -> Rule {
        Rule {
            text: text.into(),
            category: category.into(),
            ..Default::default()
        }
    }
    fn mv(date: &str, name: &str, cents: i64, category: &str, always: bool) -> Move {
        Move {
            date: d(date),
            name: name.into(),
            cents,
            category: category.into(),
            always,
        }
    }
    fn shown(s: &Spending) -> Vec<(String, String)> {
        s.purchases.iter().map(|p| s.sort(p)).collect()
    }
    fn cats(s: &Spending) -> Vec<String> {
        shown(s).into_iter().map(|x| x.0).collect()
    }
    fn start() -> Spending {
        Spending {
            rules: vec![
                rule("RIDE", "Transit"),
                Rule {
                    private: true,
                    name: Some("Other".into()),
                    ..rule("SECRET SHOP", "Other")
                },
            ],
            purchases: vec![
                buy("2027-01-02", "RIDE EATS 88213 TOWN", "", 2_000),
                buy("2027-01-03", "RIDE EATS 99120 TOWN", "", 3_000),
                buy("2027-01-04", "RIDE TRIP 1", "", 1_000),
                buy("2027-01-05", "SECRET SHOP 4", "Shopping", 9_000),
                buy("2027-01-06", "SQ 123456", "Dining out", 700),
            ],
            through: Some(d("2027-01-07")),
            ..Default::default()
        }
    }

    #[test]
    fn a_split_purchase_counts_in_two_categories_and_goes_back_together() {
        let dir = std::env::temp_dir().join(format!("peek-split-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        spend::save(&dir, &start()).unwrap();
        let cut = |part: i64, category: &str| Cut {
            date: d("2027-01-03"),
            name: "RIDE EATS TOWN".into(),
            cents: 3_000,
            part,
            category: category.into(),
        };
        let rows = || {
            let v = spend::load(&dir).unwrap().view(d("2027-01-07"), &[]).unwrap();
            let p = &v.periods[2];
            let of = p.purchases.iter().filter(|b| b.of.is_some());
            let of: Vec<_> = of.map(|b| (b.category.clone(), b.cents, b.cut)).collect();
            (p.cents, of)
        };
        let all = rows().0;
        for (part, category) in [(3_000, "Shopping"), (-1, "Shopping"), (100, "Nowhere")] {
            assert!(split(&dir, &cut(part, category), &[]).is_err());
        }
        split(&dir, &cut(1_000, "Shopping"), &[]).unwrap();
        split(&dir, &cut(1_200, "Dining out"), &[]).unwrap();
        let two = vec![("Transit".to_string(), 1_800, false), ("Dining out".to_string(), 1_200, true)];
        assert_eq!(rows(), (all, two.clone()), "the second split took the place of the first");
        // The bank posts it a day later under another name.
        let mut s = spend::load(&dir).unwrap();
        s.purchases[1] = buy("2027-01-04", "RIDE EATS POSTED", "", 3_000);
        spend::save(&dir, &s).unwrap();
        assert_eq!(rows(), (all, two));
        let posted = Cut {
            date: d("2027-01-04"),
            name: "RIDE EATS POSTED".into(),
            ..cut(0, "")
        };
        split(&dir, &posted, &[]).unwrap();
        assert_eq!(rows(), (all, vec![]));
        assert!(std::fs::read_to_string(dir.join("sort.log")).unwrap().contains("$12"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_purchase_or_the_whole_store_moves_and_nothing_else_does() {
        let mut s = start();
        apply(&mut s, &mv("2027-01-02", "RIDE EATS TOWN", 2_000, "Dining out", false), &[]).unwrap();
        assert_eq!(cats(&s), ["Dining out", "Transit", "Transit", "Other", "Dining out"]);
        apply(&mut s, &mv("2027-01-02", "RIDE EATS TOWN", 2_000, "Shopping", true), &[]).unwrap();
        assert_eq!(
            cats(&s),
            ["Shopping", "Shopping", "Transit", "Other", "Dining out"],
            "the one-day rule gave way, and rides stay"
        );
        apply(&mut s, &mv("2027-01-03", "RIDE EATS TOWN", 3_000, "Dining out", true), &[]).unwrap();
        assert_eq!(cats(&s), ["Dining out", "Dining out", "Transit", "Other", "Dining out"]);
        assert_eq!(
            s.rules.iter().filter(|r| r.text.contains("EATS")).count(),
            1,
            "changed, not piled up"
        );
        apply(&mut s, &mv("2027-01-04", "RIDE TRIP 1", 1_000, "Housing", false), &["Housing"]).unwrap();
        assert_eq!(cats(&s)[2], "Housing", "a budget line's own category");
    }

    #[test]
    fn a_hidden_store_stays_hidden_whichever_button_moves_it() {
        for always in [false, true] {
            let mut s = start();
            apply(&mut s, &mv("2027-01-05", "Other", 9_000, "Shopping", always), &[]).unwrap();
            assert_eq!(shown(&s)[3], ("Shopping".into(), "Other".into()));
            s.purchases.push(buy("2027-01-07", "SECRET SHOP 4", "Shopping", 100));
            assert_eq!(shown(&s)[5], ("Other".into(), "Other".into()), "a later one is hidden too");
        }
    }

    #[test]
    fn what_cannot_be_moved_changes_nothing() {
        for (m, why) in [
            (mv("2027-01-02", "RIDE EATS TOWN", 2_000, "Made up", false), "not in the budget"),
            (mv("2027-01-02", "RIDE EATS TOWN", 2_000, UNSORTED, false), "not in the budget"),
            (mv("2027-01-02", "RIDE EATS TOWN", 2_001, "Shopping", false), "not in the list"),
            (mv("2027-01-05", "SECRET SHOP", 9_000, "Shopping", false), "not in the list"),
            (mv("2027-01-06", "SQ", 700, "Shopping", true), "too short"),
        ] {
            let mut s = start();
            assert!(apply(&mut s, &m, &[]).unwrap_err().contains(why), "{why}");
            assert_eq!(s, start());
        }
    }

    #[test]
    fn undo_puts_the_rules_back_once_and_keeps_newer_purchases() {
        let dir = std::env::temp_dir().join(format!("budget-peek-sort-{}", std::process::id()));
        spend::save(&dir, &start()).unwrap();
        assert!(undo(&dir).is_err());
        sort(&dir, &mv("2027-01-02", "RIDE EATS TOWN", 2_000, "Shopping", true), &[]).unwrap();
        let prev = crate::store::read_json::<Spending>(&dir.join("spending.prev.json")).unwrap();
        assert_eq!(prev, Some(start()), "the version before is kept");
        let mut s = spend::load(&dir).unwrap();
        s.purchases.push(buy("2027-01-07", "NEW", "", 1));
        spend::save(&dir, &s).unwrap();
        undo(&dir).unwrap();
        let log = std::fs::read_to_string(dir.join("sort.log")).unwrap();
        let lines: Vec<_> = log.lines().map(|l| &l[18..]).collect();
        assert_eq!(
            lines,
            [
                "RIDE EATS TOWN $20 on 2027-01-02: Transit to Shopping, every one from this store",
                "Last move undone"
            ]
        );
        let s = spend::load(&dir).unwrap();
        assert_eq!((s.rules, s.purchases.len()), (start().rules, 6));
        assert!(undo(&dir).is_err());
        sort(&dir, &mv("2027-01-02", "RIDE EATS TOWN", 2_000, "Shopping", true), &[]).unwrap();
        let mut s = spend::load(&dir).unwrap();
        s.rules.push(rule("X", "Y"));
        spend::save(&dir, &s).unwrap();
        assert!(undo(&dir).unwrap_err().contains("changed since"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
