//! Months from before the purchases that are kept: what each came to in every category. months.json holds
//! only these totals, so a year fits on the page without a year of purchases.

use crate::spend::{Purchase, Spending};
use chrono::{Datelike, Duration, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const FILE: &str = "months.json";
const PAID: &str = "pay-months.json";
/// With this month and last month, a year.
const OLDER: u32 = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    /// The first day of the month.
    pub from: NaiveDate,
    /// How many purchases it was added up from.
    pub count: usize,
    pub categories: BTreeMap<String, i64>,
}

/// What was paid in one month, and in how many checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paid {
    pub from: NaiveDate,
    pub count: usize,
    pub cents: i64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Month {
    pub from: NaiveDate,
    pub everyday_cents: i64,
    /// The everyday categories, largest first.
    pub categories: Vec<(String, i64)>,
}

pub fn load(dir: &Path) -> Result<Vec<Saved>, String> {
    Ok(crate::store::read_json(&dir.join(FILE))?.unwrap_or_default())
}

pub fn save(dir: &Path, all: &[Saved]) -> Result<(), String> {
    crate::store::write_json(&dir.join(FILE), &all)
}

pub fn load_paid(dir: &Path) -> Result<Vec<Paid>, String> {
    Ok(crate::store::read_json(&dir.join(PAID))?.unwrap_or_default())
}

pub fn save_paid(dir: &Path, all: &[Paid]) -> Result<(), String> {
    crate::store::write_json(&dir.join(PAID), &all)
}

/// Adds up the pay of each month that is over by `through`. As in `add`, a file with fewer checks changes nothing.
pub fn add_paid(all: &mut Vec<Paid>, checks: &[(NaiveDate, i64)], through: NaiveDate) -> usize {
    let mut by: BTreeMap<NaiveDate, (usize, i64)> = BTreeMap::new();
    for (d, cents) in checks {
        let m = by.entry(first_day(*d)).or_default();
        *m = (m.0 + 1, m.1 + cents);
    }
    let mut n = 0;
    for (from, (count, cents)) in by.into_iter().filter(|x| last_day(x.0) <= through) {
        if all.iter().any(|p| p.from == from && p.count > count) {
            continue;
        }
        all.retain(|p| p.from != from);
        all.push(Paid { from, count, cents });
        n += 1;
    }
    all.sort_by_key(|p| p.from);
    n
}

/// Pay by month for the last year. The budget's own paychecks fill in the months they cover from the start.
pub fn paid(all: &[Paid], checks: &[(NaiveDate, i64)], today: NaiveDate) -> BTreeMap<NaiveDate, i64> {
    let this = first_day(today);
    let first = checks.iter().map(|c| c.0).min();
    (0..2 + OLDER)
        .map(|n| this - Months::new(n))
        .filter_map(|m| {
            let saved = all.iter().find(|p| p.from == m).map(|p| p.cents);
            let own = || {
                first
                    .is_some_and(|f| whole_from(f, m))
                    .then(|| checks.iter().filter(|c| first_day(c.0) == m && c.0 <= today).map(|c| c.1).sum())
            };
            Some((m, saved.or_else(own)?))
        })
        .collect()
}

fn first_day(d: NaiveDate) -> NaiveDate {
    d.with_day(1).expect("day 1 exists")
}

fn last_day(from: NaiveDate) -> NaiveDate {
    from + Months::new(1) - Duration::days(1)
}

/// The first days of a month can have no purchase and still be loaded.
fn whole_from(first: NaiveDate, month: NaiveDate) -> bool {
    first <= month + Duration::days(6)
}

fn add_up(s: &Spending, from: NaiveDate) -> Saved {
    let (mut count, mut categories) = (0, BTreeMap::new());
    for b in s.buys(from, last_day(from), &[]) {
        count += usize::from(!b.cut);
        *categories.entry(b.category).or_default() += b.cents;
    }
    Saved { from, count, categories }
}

/// Adds up the whole months in `purchases` with the rules of `s`. A month that is already there is replaced
/// only by one with as many purchases, so a file that holds part of a month never takes the place of all of it.
/// Gives the months that were taken.
pub fn add(s: &mut Spending, purchases: Vec<Purchase>, through: NaiveDate) -> Vec<NaiveDate> {
    let Some(first) = purchases.iter().map(|p| p.date).min() else {
        return vec![];
    };
    let file = Spending { purchases, ..s.clone() };
    let mut month = first_day(first);
    if !whole_from(first, month) {
        month = month + Months::new(1);
    }
    let mut taken = vec![];
    while last_day(month) <= through {
        let new = add_up(&file, month);
        let had = s.months.iter().position(|m| m.from == month);
        if new.count > 0 && had.is_none_or(|i| s.months[i].count <= new.count) {
            if let Some(i) = had {
                s.months.remove(i);
            }
            s.months.push(new);
            taken.push(month);
        }
        month = month + Months::new(1);
    }
    s.months.sort_by_key(|m| m.from);
    taken
}

/// The months before last month, oldest first. A month that is not known is left out.
pub fn older(s: &Spending, today: NaiveDate, covered: &[&str]) -> Vec<Month> {
    let this = first_day(today);
    let first = s.purchases.iter().map(|p| p.date).min();
    (2..2 + OLDER)
        .rev()
        .map(|n| this - Months::new(n))
        .filter_map(|m| {
            let kept = first.is_some_and(|f| whole_from(f, m));
            let sum = if kept {
                add_up(s, m)
            } else {
                s.months.iter().find(|x| x.from == m)?.clone()
            };
            let bill = |c: &str| covered.iter().any(|x| x.eq_ignore_ascii_case(c));
            let mut categories: Vec<_> = sum.categories.into_iter().filter(|(c, _)| !bill(c)).collect();
            let everyday_cents = categories.iter().map(|x| x.1).sum();
            categories.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            Some(Month {
                from: m,
                everyday_cents,
                categories,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn read(text: &str) -> Vec<Purchase> {
        crate::spend::read(&format!("Date,Merchant,Category,Amount\n{text}"))
            .unwrap()
            .purchases
    }

    #[test]
    fn pay_comes_from_the_file_and_then_from_the_budget() {
        let mut all = vec![];
        let file = [(d("2026-11-06"), 500), (d("2026-11-13"), 600), (d("2026-12-04"), 700)];
        assert_eq!(add_paid(&mut all, &file, d("2026-12-20")), 1, "December is not over");
        assert_eq!(add_paid(&mut all, &file[..1], d("2026-12-20")), 0, "part of November");
        let own = [(d("2026-12-04"), 700), (d("2027-01-08"), 800), (d("2027-01-29"), 900)];
        let all = paid(&all, &own, d("2027-01-10"));
        let see: Vec<_> = all.into_iter().map(|(m, c)| (m.to_string(), c)).collect();
        assert_eq!(
            see,
            [("2026-11-01".into(), 1_100), ("2026-12-01".into(), 700), ("2027-01-01".into(), 800)],
            "a check that has not come is not pay"
        );
        assert!(
            paid(&[], &own[1..], d("2026-12-20")).is_empty(),
            "nothing is known before the first check"
        );
    }

    #[test]
    fn months_from_a_file_and_from_the_kept_purchases_make_one_list() {
        let mut s = Spending {
            through: Some(d("2027-03-20")),
            ignore: vec!["autopay".into()],
            purchases: read("2027-01-03,CAFE,Dining out,7\n2027-02-03,CAFE,Dining out,8\n"),
            ..Default::default()
        };
        let old = "2026-10-20,CAFE,Dining out,1\n2026-11-02,CAFE,Dining out,5\n2026-11-09,GARAGE,Car,600\n2026-11-10,AUTOPAY,,90\n2026-11-30,SHOP,Shopping,20\n2026-12-01,CAFE,Dining out,4\n";
        assert_eq!(
            add(&mut s, read(old), d("2026-12-15")),
            [d("2026-11-01")],
            "not a month that starts late or is still running"
        );
        let see = |s: &Spending| {
            let all = older(s, d("2027-03-20"), &["car"]);
            all.into_iter()
                .map(|m| (m.from.to_string(), m.everyday_cents, m.categories))
                .collect::<Vec<_>>()
        };
        let nov = (
            "2026-11-01".to_string(),
            2_500,
            vec![("Shopping".to_string(), 2_000), ("Dining out".to_string(), 500)],
        );
        let jan = ("2027-01-01".to_string(), 700, vec![("Dining out".to_string(), 700)]);
        assert_eq!(
            see(&s),
            [nov.clone(), jan.clone()],
            "without the bill, the money moved, and last month"
        );
        assert_eq!(
            add(&mut s, read("2026-11-02,CAFE,Dining out,5\n"), d("2026-12-15")),
            [],
            "part of a month"
        );
        assert_eq!(see(&s), [nov, jan]);
        assert_eq!(
            add(&mut s, read(&old.replace(",20\n", ",30\n")), d("2026-12-31")),
            [d("2026-11-01"), d("2026-12-01")]
        );
        assert_eq!(see(&s).iter().map(|m| m.1).collect::<Vec<_>>(), [3_500, 400, 700]);
    }
}
