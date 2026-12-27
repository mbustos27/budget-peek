//! What was spent and on what: spending.json, the rules that sort merchants, and the totals the
//! window shows. Read from a CSV export; nothing here talks to a bank.

use crate::model::parse_money;
use chrono::{Datelike, Duration, Months, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Spending {
    /// First day of the spending week.
    pub week_start: Weekday,
    /// The last day the purchases cover.
    pub through: Option<NaiveDate>,
    pub rules: Vec<Rule>,
    /// Purchases whose name holds one of these are money moved, not spent: they are never counted.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignore: Vec<String>,
    pub purchases: Vec<Purchase>,
    /// Kept in splits.json, a file of its own, so an earlier version still reads the rest.
    #[serde(skip)]
    pub splits: Vec<Split>,
    /// Totals of earlier months, kept in months.json.
    #[serde(skip)]
    pub months: Vec<crate::months::Saved>,
    /// Pay of earlier months, kept in pay-months.json.
    #[serde(skip)]
    pub paid: Vec<crate::months::Paid>,
}

/// One purchase counted in two categories: `part` of it in `category`, and the rest where the rules put it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Split {
    pub date: NaiveDate,
    pub merchant: String,
    pub cents: i64,
    pub part: i64,
    pub category: String,
}

impl Default for Spending {
    fn default() -> Self {
        Spending {
            week_start: Weekday::Mon,
            through: None,
            rules: vec![],
            ignore: vec![],
            purchases: vec![],
            splits: vec![],
            months: vec![],
            paid: vec![],
        }
    }
}

/// Merchants whose name contains `text` go in `category`. The longest matching text wins, and a
/// private rule beats every other. A rule with dates beats one without.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub text: String,
    pub category: String,
    /// The name to show. On a private rule it stands in for "Private".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Count the money, never show the merchant (a gift for someone who reads this page).
    #[serde(default)]
    pub private: bool,
    /// Only purchases from this day on, up to and including `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Purchase {
    pub date: NaiveDate,
    pub merchant: String,
    #[serde(default)]
    pub category: String,
    /// Positive is spent, negative is a refund.
    pub cents: i64,
    /// The day an import first had it. None for the ones from before this was kept, and for a first import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
pub struct SpendView {
    pub through: Option<NaiveDate>,
    pub periods: Vec<Period>,
    /// Up to 8 weeks, oldest first, for the bars. Only weeks the purchases cover from their first days.
    pub weeks: Vec<Period>,
    /// Up to 10 months before last month, oldest first.
    pub older: Vec<crate::months::Month>,
    /// Pay by month, where it is known. Filled in with the budget's paychecks.
    pub paid: BTreeMap<NaiveDate, i64>,
}

impl SpendView {
    /// The day of the newest subscription charge that is higher than last month's. As on the page, one charge in
    /// each month is a price that can be compared, and several are different things.
    pub fn raised(&self) -> Option<NaiveDate> {
        let find = |l: &str| self.periods.iter().find(|p| p.label == l);
        let charges = |p: &Period| {
            let mut by: HashMap<String, Vec<(i64, NaiveDate)>> = HashMap::new();
            for x in &p.purchases {
                let sub = ["subscription", "subscriptions"].contains(&&*x.category.to_lowercase());
                if sub && x.cents > 0 && x.of.is_none() {
                    by.entry(x.name.clone()).or_default().push((x.cents, x.date));
                }
            }
            by
        };
        let old = charges(find("Last month")?);
        charges(find("This month")?)
            .iter()
            .filter_map(|(name, now)| match (&now[..], &old.get(name)?[..]) {
                ([(new, day)], [(was, _)]) if new > was => Some(*day),
                _ => None,
            })
            .max()
    }
}

const WEEKS: i64 = 8;

#[derive(Debug, Serialize)]
pub struct Period {
    pub label: &'static str,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub cents: i64,
    /// The part in categories that a budget line already covers.
    pub covered_cents: i64,
    /// The rest: what a day-to-day choice decided.
    pub everyday_cents: i64,
    /// One everyday total per day, from `from` to `to`.
    pub days: Vec<i64>,
    /// Everyday categories first, then the covered ones.
    pub categories: Vec<Category>,
    pub purchases: Vec<Buy>,
    /// The same days of the period before; None when the purchases do not reach back that far.
    pub before: Option<Before>,
}

/// One purchase as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Buy {
    pub date: NaiveDate,
    pub name: String,
    pub category: String,
    pub cents: i64,
    pub covered: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen: Option<NaiveDate>,
    /// On both parts of a split purchase: what the whole one cost.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<i64>,
    /// The part that was put in another category.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Before {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub everyday_cents: i64,
    pub categories: BTreeMap<String, i64>,
}

#[derive(Debug, Serialize)]
pub struct Category {
    pub name: String,
    pub cents: i64,
    pub covered: bool,
    pub merchants: Vec<Merchant>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Merchant {
    pub name: String,
    pub cents: i64,
    pub count: usize,
}

pub const UNSORTED: &str = "Not sorted yet";
const PRIVATE: &str = "Private";

/// Drops card digits, phone numbers and reference codes: any word with four or more digits.
pub(crate) fn clean(merchant: &str) -> String {
    let words: Vec<&str> = merchant
        .split_whitespace()
        .filter(|w| w.chars().filter(char::is_ascii_digit).count() < 4)
        .collect();
    if words.is_empty() {
        "Unnamed".into()
    } else {
        words.join(" ")
    }
}

impl Spending {
    /// (category, name to show) for a purchase.
    pub(crate) fn sort(&self, p: &Purchase) -> (String, String) {
        match self.rule(p) {
            Some(r) if r.private => (r.category.clone(), r.name.clone().unwrap_or_else(|| PRIVATE.into())),
            Some(r) => (r.category.clone(), r.name.clone().unwrap_or_else(|| clean(&p.merchant))),
            None if p.category.is_empty() => (UNSORTED.into(), clean(&p.merchant)),
            None => (p.category.clone(), clean(&p.merchant)),
        }
    }

    /// The rule that decides a purchase.
    pub(crate) fn rule(&self, p: &Purchase) -> Option<&Rule> {
        let hay = p.merchant.to_lowercase();
        self.rules
            .iter()
            .filter(|r| hay.contains(&r.text.to_lowercase()))
            .filter(|r| r.from.is_none_or(|d| p.date >= d) && r.to.is_none_or(|d| p.date <= d))
            .max_by_key(|r| (r.private, r.from.is_some() || r.to.is_some(), r.text.len()))
    }

    pub fn view(&self, today: NaiveDate, covered: &[&str]) -> Option<SpendView> {
        self.through?;
        let week = today.week(self.week_start).first_day();
        let month = today.with_day(1).expect("day 1 exists");
        let last_month = month - Months::new(1);
        let day = Duration::days(1);
        // Each period, and the first day of the one before it.
        let spans = [
            ("This week", week, week + day * 6, week - day * 7),
            ("Last week", week - day * 7, week - day, week - day * 14),
            ("This month", month, month + Months::new(1) - day, last_month),
            ("Last month", last_month, month - day, last_month - Months::new(1)),
        ];
        let first = self.purchases.iter().map(|p| p.date).min()?;
        let weeks = (0..WEEKS)
            .rev()
            .map(|i| week - day * 7 * i as i32)
            // As in `before`: the first day of a loaded week can have no purchase.
            .filter(|a| first <= *a + day && Some(*a) <= self.through)
            .map(|a| Period {
                before: self.before(a, a + day * 6, a - day * 7, covered),
                ..self.period("Week", a, a + day * 6, covered)
            })
            .collect();
        Some(SpendView {
            weeks,
            paid: BTreeMap::new(),
            older: crate::months::older(self, today, covered),
            through: self.through,
            periods: spans
                .into_iter()
                .map(|(l, a, b, prev)| Period {
                    before: self.before(a, b, prev, covered),
                    ..self.period(l, a, b, covered)
                })
                .collect(),
        })
    }

    /// Every purchase from `from` to `to`, as shown.
    pub(crate) fn buys<'a>(&'a self, from: NaiveDate, to: NaiveDate, covered: &'a [&str]) -> impl Iterator<Item = Buy> + 'a {
        let splits = self.split_purchases();
        let shown = move |(_, p): &(usize, &Purchase)| p.date >= from && p.date <= to && !self.ignored(&p.merchant);
        self.purchases.iter().enumerate().filter(shown).flat_map(move |(i, p)| {
            let (category, name) = self.sort(p);
            let split = splits.get(&i).map(|n| &self.splits[*n]);
            let bill = |c: &str| covered.iter().any(|x| x.eq_ignore_ascii_case(c));
            let whole = Buy {
                date: p.date,
                name,
                cents: p.cents - split.map_or(0, |x| x.part),
                seen: p.seen,
                covered: bill(&category),
                category,
                of: split.map(|_| p.cents),
                cut: false,
            };
            let part = split.map(|x| Buy {
                cents: x.part,
                covered: bill(&x.category),
                category: x.category.clone(),
                cut: true,
                ..whole.clone()
            });
            std::iter::once(whole).chain(part)
        })
    }

    /// Which purchase each split belongs to: the place in `purchases`, and the place in `splits`. A pending
    /// purchase can post under another name or day, as in `import`.
    pub(crate) fn split_purchases(&self) -> HashMap<usize, usize> {
        let mut found: HashMap<usize, usize> = HashMap::new();
        let mut left = vec![];
        for (n, x) in self.splits.iter().enumerate() {
            let same = |p: &Purchase| (p.date, &p.merchant, p.cents) == (x.date, &x.merchant, x.cents);
            match (0..self.purchases.len()).find(|i| !found.contains_key(i) && same(&self.purchases[*i])) {
                Some(i) => drop(found.insert(i, n)),
                None => left.push(n),
            }
        }
        for n in left {
            let x = &self.splits[n];
            let near = |p: &Purchase| p.cents == x.cents && (p.date - x.date).num_days().abs() <= 5 && !self.ignored(&p.merchant);
            if let Some(i) = (0..self.purchases.len()).find(|i| !found.contains_key(i) && near(&self.purchases[*i])) {
                found.insert(i, n);
            }
        }
        found
    }

    /// As many days of the period before as this one has purchases for, so a week that is still
    /// running is never compared with a whole one.
    fn before(&self, from: NaiveDate, to: NaiveDate, prev: NaiveDate, covered: &[&str]) -> Option<Before> {
        let loaded = (self.through?.min(to) - from).num_days();
        // The first day or two of a period can have no purchase and still be loaded.
        let slack = Duration::days((to - from).num_days() / 5);
        if loaded < 0 || self.purchases.iter().map(|p| p.date).min()? > prev + slack {
            return None;
        }
        let end = (prev + Duration::days(loaded)).min(from - Duration::days(1));
        let mut b = Before {
            from: prev,
            to: if self.through? >= to { from - Duration::days(1) } else { end },
            everyday_cents: 0,
            categories: BTreeMap::new(),
        };
        for x in self.buys(b.from, b.to, covered) {
            if !x.covered {
                b.everyday_cents += x.cents;
            }
            *b.categories.entry(x.category).or_default() += x.cents;
        }
        Some(b)
    }

    fn period(&self, label: &'static str, from: NaiveDate, to: NaiveDate, covered: &[&str]) -> Period {
        let purchases: Vec<Buy> = self.buys(from, to, covered).collect();
        let mut days = vec![0; (to - from).num_days() as usize + 1];
        let mut by: HashMap<(bool, String), HashMap<String, (i64, usize)>> = HashMap::new();
        for p in &purchases {
            if !p.covered {
                days[(p.date - from).num_days() as usize] += p.cents;
            }
            let m = by
                .entry((p.covered, p.category.clone()))
                .or_default()
                .entry(p.name.clone())
                .or_default();
            m.0 += p.cents;
            m.1 += 1;
        }
        let list = |m: HashMap<String, (i64, usize)>| {
            let mut v: Vec<Merchant> = m
                .into_iter()
                .map(|(name, (cents, count))| Merchant { name, cents, count })
                .collect();
            v.sort_by(|a, b| b.cents.cmp(&a.cents).then_with(|| a.name.cmp(&b.name)));
            v
        };
        let mut categories: Vec<Category> = by
            .into_iter()
            .map(|((covered, name), m)| Category {
                cents: m.values().map(|x| x.0).sum(),
                covered,
                merchants: list(m),
                name,
            })
            .collect();
        categories.sort_by(|a, b| (a.covered, -a.cents, &a.name).cmp(&(b.covered, -b.cents, &b.name)));
        let sum = |bills: bool| purchases.iter().filter(|p| p.covered == bills).map(|p| p.cents).sum::<i64>();
        Period {
            label,
            from,
            to,
            cents: sum(true) + sum(false),
            covered_cents: sum(true),
            everyday_cents: sum(false),
            days,
            categories,
            purchases,
            before: None,
        }
    }

    /// Everyday spending from `from` to `to`.
    pub fn everyday(&self, from: NaiveDate, to: NaiveDate, covered: &[&str]) -> i64 {
        self.buys(from, to, covered).filter(|p| !p.covered).map(|p| p.cents).sum()
    }

    pub fn ignored(&self, merchant: &str) -> bool {
        let m = merchant.to_lowercase();
        self.ignore.iter().any(|t| m.contains(&t.to_lowercase()))
    }

    /// Replaces every purchase from the first new day to `through`, the day the export was read up to, so
    /// importing the same export twice changes nothing. Says how many it read, and how many that were here
    /// are not in it.
    pub fn import(&mut self, mut new: Vec<Purchase>, through: NaiveDate, today: NaiveDate) -> Result<(usize, usize), String> {
        let first = new.iter().map(|p| p.date).min().ok_or("The file has no purchases.")?;
        if let Some(p) = new.iter().find(|p| p.date > through) {
            return Err(format!("The file has a purchase on {}, after --through {through}.", p.date));
        }
        let mut gone = 0;
        if !self.purchases.is_empty() {
            // Each earlier purchase accounts for one in the file, so a second coffee at the same price is new.
            let mut old = self.purchases.clone();
            for p in &mut new {
                let was = old
                    .iter()
                    .position(|o| (o.date, &o.merchant, o.cents) == (p.date, &p.merchant, p.cents));
                p.seen = was.map_or(Some(today), |i| old.swap_remove(i).seen);
            }
            // A pending purchase can post under another name or day. The one that left the file is then the same.
            old.retain(|o| o.date >= first && o.date <= through);
            for p in new.iter_mut().filter(|p| p.seen == Some(today)) {
                let was = old
                    .iter()
                    .position(|o| o.cents == p.cents && (p.date - o.date).num_days().abs() <= 5);
                if let Some(i) = was {
                    p.seen = old.swap_remove(i).seen;
                }
            }
            gone = old.len();
        }
        self.purchases.retain(|p| p.date < first || p.date > through);
        let n = new.len();
        self.purchases.extend(new);
        self.purchases.sort_by_key(|p| p.date);
        self.through = self.through.max(Some(through));
        Ok((n, gone))
    }
}

/// This program's own layout, or a bank's.
pub fn read(text: &str) -> Result<crate::bank::File, String> {
    let head = text.trim_start_matches('\u{feff}').lines().next().unwrap_or("").to_lowercase();
    if !head.split(',').any(|h| h.trim().trim_matches('"') == "merchant") {
        return crate::bank::read(text);
    }
    Ok(crate::bank::File {
        format: "date, merchant and amount",
        purchases: read_csv(text)?,
        left_out: 0,
    })
}

/// Columns by name, in any order: date, merchant, amount, and optionally category.
fn read_csv(text: &str) -> Result<Vec<Purchase>, String> {
    let mut rows = cells(text.trim_start_matches('\u{feff}'))?.into_iter();
    let head = rows.next().ok_or("The file is empty.")?;
    let col = |n: &str| head.iter().position(|h| h.trim().eq_ignore_ascii_case(n));
    let need = |n: &str| col(n).ok_or_else(|| format!("The file has no \"{n}\" column. It needs date, merchant and amount."));
    let (d, m, a, c) = (need("date")?, need("merchant")?, need("amount")?, col("category"));
    rows.enumerate()
        .map(|(i, r)| {
            let at = |k: usize| r.get(k).map(|s| s.trim()).unwrap_or("");
            let line = |e: String| format!("Row {}: {e}", i + 2);
            let (neg, amount) = at(a).strip_prefix('-').map_or((false, at(a)), |x| (true, x));
            let cents = parse_money(amount).map_err(line)?;
            Ok(Purchase {
                date: at(d)
                    .parse()
                    .map_err(|_| line(format!("\"{}\" is not a date like 2027-03-08.", at(d))))?,
                merchant: at(m).to_string(),
                category: c.map(at).unwrap_or("").to_string(),
                cents: if neg { -cents } else { cents },
                seen: None,
            })
        })
        .collect()
}

pub(crate) fn cells(text: &str) -> Result<Vec<Vec<String>>, String> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(ch) = it.next() {
        match ch {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => cell.push(c),
        }
    }
    if quoted {
        return Err("The file ends inside a quoted cell.".into());
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|r: &Vec<String>| r.iter().any(|c| !c.trim().is_empty()));
    Ok(rows)
}

pub fn load(dir: &Path) -> Result<Spending, String> {
    let mut s: Spending = crate::store::read_json(&dir.join("spending.json"))?.unwrap_or_default();
    s.splits = crate::store::read_json(&dir.join("splits.json"))?.unwrap_or_default();
    s.months = crate::months::load(dir)?;
    s.paid = crate::months::load_paid(dir)?;
    Ok(s)
}

pub fn save_splits(dir: &Path, all: &[Split]) -> Result<(), String> {
    crate::store::write_json(&dir.join("splits.json"), &all)
}

fn prev(dir: &Path) -> PathBuf {
    dir.join("spending.prev.json")
}

/// The version before the last change.
pub fn previous(dir: &Path) -> Result<Spending, String> {
    crate::store::read_json(&prev(dir))?.ok_or("There is no earlier version of the purchases to go back to.".into())
}

/// The version before stays beside it as spending.prev.json: the rules in it were made by hand. Saving the
/// same thing again keeps it.
pub fn save(dir: &Path, s: &Spending) -> Result<(), String> {
    let p = dir.join("spending.json");
    let same = |old: Spending| {
        Spending {
            splits: s.splits.clone(),
            months: s.months.clone(),
            paid: s.paid.clone(),
            ..old
        } == *s
    };
    if p.exists() && !crate::store::read_json(&p).ok().flatten().is_some_and(same) {
        let prev = prev(dir);
        std::fs::copy(&p, &prev).map_err(|e| format!("{} could not be written: {e}", prev.display()))?;
    }
    crate::store::write_json(&p, s)
}

/// Made-up purchases for `peek init`.
pub fn sample(today: NaiveDate) -> Spending {
    let shops = [
        ("Corner Market", "Groceries", 6_240),
        ("Noodle House", "Dining out", 2_875),
        ("City Fuel", "Fuel", 4_110),
        ("Book Nook", "Shopping", 1_999),
        ("Phone Co", "Phone", 5_000),
        ("Film Club", "Subscriptions", 1_499),
    ];
    let purchases = (0..45i64)
        .step_by(2)
        .map(|i| {
            let (m, c, cents) = shops[(i as usize / 2) % shops.len()];
            Purchase {
                date: today - Duration::days(i),
                merchant: m.into(),
                category: c.into(),
                cents: cents + i * 13,
                seen: None,
            }
        })
        .collect();
    Spending {
        through: Some(today),
        purchases,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    const CSV: &str = "Date,Merchant,Category,Amount\r\n2026-12-18,\"SHOP, INC 5551234\",Shopping,10.50\r\n2026-12-20,SHOP RETURN,Shopping,-3\n2026-12-23,JEWEL BOX,,154\n2026-12-01,GARAGE,Car,600\n2026-11-30,CAFE,Dining out,4.25\n";

    fn spending() -> Spending {
        let mut s = Spending {
            week_start: Weekday::Fri,
            ..Default::default()
        };
        s.import(read_csv(CSV).unwrap(), d("2026-12-23"), d("2026-12-23")).unwrap();
        s.rules.push(Rule {
            text: "jewel".into(),
            category: "Gifts".into(),
            name: None,
            private: true,
            ..Default::default()
        });
        s
    }

    #[test]
    fn only_one_charge_in_each_month_can_have_gone_up() {
        let buy = |date: &str, merchant: &str, cents: i64| Purchase {
            date: d(date),
            merchant: merchant.into(),
            category: if merchant == "Cafe" { "Coffee" } else { "Subscriptions" }.into(),
            cents,
            seen: None,
        };
        let raised = |all: &[(&str, &str, i64)]| {
            let s = Spending {
                through: Some(d("2027-02-20")),
                purchases: all.iter().map(|(a, b, c)| buy(a, b, *c)).collect(),
                ..Default::default()
            };
            s.view(d("2027-02-20"), &["Subscriptions"]).unwrap().raised()
        };
        let film = ("2027-01-10", "Film Club", 1_599);
        assert_eq!(raised(&[film, ("2027-02-10", "Film Club", 1_849)]), Some(d("2027-02-10")));
        assert_eq!(raised(&[film, ("2027-02-10", "Film Club", 1_599)]), None);
        assert_eq!(raised(&[film, ("2027-02-10", "Film Club", 1_499)]), None);
        assert_eq!(raised(&[film, ("2027-02-10", "News", 900)]), None, "a new one is not a higher one");
        let twice = [film, ("2027-02-10", "Film Club", 1_849), ("2027-02-12", "Film Club", 500)];
        assert_eq!(raised(&twice), None);
        assert_eq!(raised(&[("2027-01-10", "Cafe", 400), ("2027-02-10", "Cafe", 900)]), None);
    }

    #[test]
    fn week_bars_start_at_the_first_whole_week_and_stop_at_the_last_loaded_one() {
        let got = |s: &Spending, today: &str| -> Vec<(String, i64)> {
            let v = s.view(d(today), &["car"]).unwrap();
            v.weeks.iter().map(|w| (w.from.to_string(), w.everyday_cents)).collect()
        };
        let s = spending();
        // The first purchase is Monday Nov 30, so the week of Friday Nov 27 is not whole.
        let want = [
            ("2026-12-04".to_string(), 0),
            ("2026-12-11".into(), 0),
            ("2026-12-18".into(), 16_150),
        ];
        assert_eq!(got(&s, "2026-12-24"), want);
        assert_eq!(got(&s, "2026-12-25"), want, "nothing is loaded for the week that starts today");
        let mut long = spending();
        long.import(
            read_csv("date,merchant,amount\n2026-01-02,OLD,1\n2026-12-23,NEW,2\n").unwrap(),
            d("2026-12-23"),
            d("2026-12-23"),
        )
        .unwrap();
        assert_eq!(got(&long, "2026-12-24").len(), 8);
    }

    #[test]
    fn weeks_and_months_hold_the_right_days() {
        let v = spending().view(d("2026-12-23"), &["car"]).unwrap();
        let got: Vec<_> = v
            .periods
            .iter()
            .map(|p| (p.label, p.from.to_string(), p.to.to_string(), p.cents, p.covered_cents))
            .collect();
        assert_eq!(
            got,
            [
                ("This week", "2026-12-18".into(), "2026-12-24".into(), 1_050 - 300 + 15_400, 0),
                ("Last week", "2026-12-11".into(), "2026-12-17".into(), 0, 0),
                (
                    "This month",
                    "2026-12-01".into(),
                    "2026-12-31".into(),
                    1_050 - 300 + 15_400 + 60_000,
                    60_000
                ),
                ("Last month", "2026-11-01".into(), "2026-11-30".into(), 425, 0),
            ]
        );
    }

    #[test]
    fn each_day_has_its_own_total_and_they_add_up() {
        let v = spending().view(d("2026-12-23"), &[]).unwrap();
        assert_eq!(v.periods[0].days, [1_050, 0, -300, 0, 0, 15_400, 0]);
        for p in &v.periods {
            assert_eq!(p.days.iter().sum::<i64>(), p.everyday_cents, "{}", p.label);
        }
        assert_eq!((v.periods[2].days.len(), v.periods[3].days.len()), (31, 30));
    }

    #[test]
    fn bills_stay_out_of_the_days_and_sort_last() {
        let v = spending().view(d("2026-12-23"), &["Shopping"]).unwrap();
        let w = &v.periods[0];
        assert_eq!((w.cents, w.covered_cents, w.everyday_cents), (16_150, 750, 15_400));
        assert_eq!(w.days, [0, 0, 0, 0, 0, 15_400, 0]);
        let names: Vec<_> = w.categories.iter().map(|c| (c.name.as_str(), c.covered)).collect();
        assert_eq!(names, [("Gifts", false), ("Shopping", true)]);
        let bought: Vec<_> = w.purchases.iter().map(|p| (p.date.to_string(), p.name.as_str(), p.cents)).collect();
        assert_eq!(bought[0], ("2026-12-18".into(), "SHOP, INC", 1_050));
        assert_eq!(bought[2], ("2026-12-23".into(), "Private", 15_400));
    }

    #[test]
    fn a_dated_private_rule_hides_only_the_purchases_in_its_days() {
        let mut s = Spending {
            week_start: Weekday::Fri,
            ..Default::default()
        };
        let csv = "date,merchant,category,amount\n2026-12-17,TOY SHOP,,5\n2026-12-18,TOY SHOP,,10\n2026-12-20,TOY SHOP,,20\n2026-12-21,TOY SHOP,,40\n";
        s.import(read_csv(csv).unwrap(), d("2026-12-22"), d("2026-12-22")).unwrap();
        let hide = Rule {
            text: "toy".into(),
            category: "Other".into(),
            name: Some("Other".into()),
            private: true,
            from: Some(d("2026-12-18")),
            to: Some(d("2026-12-20")),
        };
        let plain = Rule {
            text: "TOY SHOP".into(),
            category: "Shopping".into(),
            name: Some("Toy Shop".into()),
            ..Default::default()
        };
        for rules in [vec![hide.clone(), plain.clone()], vec![plain, hide]] {
            s.rules = rules;
            let v = s.view(d("2026-12-23"), &[]).unwrap();
            let got: Vec<_> = v.periods[0]
                .purchases
                .iter()
                .map(|p| (p.name.as_str(), p.category.as_str(), p.cents))
                .collect();
            assert_eq!(
                got,
                [
                    ("Other", "Other", 1_000),
                    ("Other", "Other", 2_000),
                    ("Toy Shop", "Shopping", 4_000)
                ]
            );
            assert_eq!(v.periods[0].everyday_cents, 7_000);
            assert_eq!(v.periods[1].purchases[0].name, "Toy Shop");
        }
    }

    #[test]
    fn a_running_week_is_compared_with_the_same_days_only() {
        let mut s = Spending {
            week_start: Weekday::Fri,
            ..Default::default()
        };
        let csv = "date,merchant,category,amount\n2026-12-01,A,Food,1\n2026-12-11,A,Food,10\n2026-12-15,A,Food,20\n2026-12-15,P,Phone,99\n2026-12-16,A,Food,400\n2026-12-18,A,Food,50\n";
        s.import(read_csv(csv).unwrap(), d("2026-12-22"), d("2026-12-22")).unwrap();
        let p = s.view(d("2026-12-23"), &["phone"]).unwrap().periods;
        let b = p[0].before.as_ref().unwrap();
        assert_eq!((b.from, b.to, b.everyday_cents), (d("2026-12-11"), d("2026-12-15"), 3_000));
        assert_eq!((b.categories["Food"], b.categories["Phone"]), (3_000, 9_900));
        // A finished week is compared with the whole week before it.
        let b = p[1].before.as_ref().unwrap();
        assert_eq!((b.from, b.to, b.everyday_cents), (d("2026-12-04"), d("2026-12-10"), 0));
        // November is not loaded.
        assert!(p[2].before.is_none() && p[3].before.is_none());
    }

    #[test]
    fn private_merchants_and_long_numbers_never_reach_the_page() {
        let v = serde_json::to_string(&spending().view(d("2026-12-23"), &[]).unwrap()).unwrap();
        assert!(!v.to_lowercase().contains("jewel") && !v.contains("5551234"), "{v}");
        assert!(v.contains("Private") && v.contains("SHOP, INC") && v.contains("Gifts"));
    }

    #[test]
    fn a_longer_public_rule_does_not_reveal_a_private_merchant() {
        let mut s = spending();
        s.rules.push(Rule {
            text: "jewel box".into(),
            category: "Shopping".into(),
            name: None,
            private: false,
            ..Default::default()
        });
        assert!(!serde_json::to_string(&s.view(d("2026-12-23"), &[]).unwrap())
            .unwrap()
            .to_lowercase()
            .contains("jewel"));
    }

    #[test]
    fn longest_rule_wins_and_unmatched_is_said_plainly() {
        let mut s = spending();
        s.purchases = vec![Purchase {
            date: d("2026-12-23"),
            merchant: "UBER EATS X".into(),
            category: String::new(),
            cents: 1,
            seen: None,
        }];
        assert_eq!(s.sort(&s.purchases[0]).0, UNSORTED);
        for (t, c) in [("uber", "Rides"), ("uber eats", "Dining out"), ("eats", "Other")] {
            s.rules.push(Rule {
                text: t.into(),
                category: c.into(),
                name: Some("Uber".into()),
                private: false,
                ..Default::default()
            });
        }
        assert_eq!(s.sort(&s.purchases[0]), ("Dining out".into(), "Uber".into()));
    }

    #[test]
    fn ignored_names_are_not_counted_until_they_are_put_back() {
        let mut s = spending();
        let week = |s: &Spending| s.view(d("2026-12-23"), &[]).unwrap().periods[0].cents;
        assert_eq!(week(&s), 16_150);
        s.ignore.push("jewel".into());
        assert_eq!(week(&s), 750);
        s.ignore.clear();
        assert_eq!(week(&s), 16_150);
    }

    #[test]
    fn an_older_file_leaves_later_purchases_and_a_missing_one_is_counted() {
        let mut s = spending();
        let before = s.purchases.clone();
        let old = "date,merchant,amount\n2026-10-03,OLD SHOP,5\n2026-10-28,OLD CAFE,6";
        let load = |s: &mut Spending, csv: &str, through: &str| s.import(read_csv(csv).unwrap(), d(through), d("2026-12-24"));
        assert_eq!(load(&mut s, old, "2026-10-31"), Ok((2, 0)));
        assert_eq!(s.through, Some(d("2026-12-23")));
        assert_eq!(s.purchases[2..], before[..]);
        // The same file without its last day replaces everything from October 3 on, and says so.
        assert_eq!(load(&mut s, old, "2026-12-24"), Ok((2, before.len())));
        assert_eq!(s.purchases.len(), 2);
    }

    #[test]
    fn importing_twice_changes_nothing_and_keeps_older_purchases() {
        let mut s = spending();
        s.purchases.insert(
            0,
            Purchase {
                date: d("2026-01-01"),
                merchant: "OLD".into(),
                category: String::new(),
                cents: 1,
                seen: None,
            },
        );
        let before = s.clone();
        assert_eq!(s.import(read_csv(CSV).unwrap(), d("2026-12-23"), d("2026-12-23")), Ok((5, 0)));
        assert_eq!(s, before);
        // Two at the same price: the one already here keeps its day, and only the other is new.
        let again = format!("{}\n2026-12-20,NEW PLACE,,4.00\n2026-12-20,NEW PLACE,,4.00\n", CSV.trim_end());
        let one = again.trim_end().rsplit_once('\n').unwrap().0.to_string();
        s.import(read_csv(&one).unwrap(), d("2026-12-23"), d("2026-12-24")).unwrap();
        s.import(read_csv(&again).unwrap(), d("2026-12-23"), d("2026-12-25")).unwrap();
        let mut seen: Vec<_> = s.purchases.iter().filter_map(|p| p.seen).collect();
        seen.sort();
        assert_eq!(seen, [d("2026-12-24"), d("2026-12-25")]);
        // Posted two days later under a longer name: still the purchase from before.
        let posted = again.replacen("2026-12-20,NEW PLACE,", "2026-12-22,NEW PLACE STORE 12,", 1);
        s.import(read_csv(&posted).unwrap(), d("2026-12-23"), d("2026-12-26")).unwrap();
        assert!(s.purchases.iter().all(|p| p.seen != Some(d("2026-12-26"))));
        s = before.clone();
        for (csv, why) in [
            ("a,b\n1,2", "no \"date\""),
            ("date,merchant,amount\nx,y,1", "Row 2"),
            ("date,merchant,amount\n2026-12-01,y,abc", "Row 2"),
            ("date,merchant,amount\n2027-01-01,y,1", "after --through"),
            ("date,merchant,amount\n", "no purchases"),
        ] {
            assert!(
                read_csv(csv)
                    .and_then(|p| s.import(p, d("2026-12-23"), d("2026-12-23")))
                    .unwrap_err()
                    .contains(why),
                "{csv}"
            );
        }
        assert_eq!(s, before, "a refused file changes nothing");
    }
}
