//! What each thing on the shopping list costs at different stores. The prices come from a file that another tool or a
//! person wrote: this program asks no store. Each one keeps the day it was seen.

use crate::{list, store};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

const FILE: &str = "prices.json";
const SETS: &str = "sets.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub store: String,
    /// What the store calls it, with the size.
    #[serde(default)]
    pub title: String,
    pub cents: i64,
    /// How much is in it in all, so a pack of two 13.5 fl oz bottles is 27.
    #[serde(default)]
    pub size: Option<f64>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub url: String,
    /// Such as "with the store's card".
    #[serde(default)]
    pub note: String,
    /// The day the price was seen.
    pub on: NaiveDate,
    /// The last day of a sale or coupon. The page leaves the price out after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<NaiveDate>,
    /// Only sent to the door, so no trip can pick it up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ships: bool,
    /// Read somewhere else than at the store. It stands after the others and is never called the lowest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unconfirmed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Found {
    /// An item on the list: its name, or a part only it has.
    #[serde(default)]
    item: String,
    /// In place of `item`: the things that one pack holds together.
    #[serde(default)]
    items: Vec<String>,
    offers: Vec<Offer>,
}

/// One pack that holds several things on the list, such as a shampoo with its conditioner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Set {
    /// The ids of its items, sorted.
    pub items: Vec<String>,
    pub offers: Vec<Offer>,
}

type Prices = BTreeMap<String, Vec<Offer>>;

/// The prices of what is on the list now, by the item's id.
pub fn load(dir: &Path, list: &[list::Item]) -> Result<Prices, String> {
    let mut all: Prices = store::read_json(&dir.join(FILE))?.unwrap_or_default();
    all.retain(|id, o| !o.is_empty() && list.iter().any(|x| x.id == *id));
    Ok(all)
}

/// The sets whose every item is on the list now.
pub fn sets(dir: &Path, list: &[list::Item]) -> Result<Vec<Set>, String> {
    let mut all: Vec<Set> = store::read_json(&dir.join(SETS))?.unwrap_or_default();
    all.retain(|s| !s.offers.is_empty() && s.items.iter().all(|id| list.iter().any(|x| x.id == *id)));
    Ok(all)
}

fn check(o: &Offer, today: NaiveDate) -> Result<(), String> {
    let wrong = |what: &str| Err(format!("A price from \"{}\" {what}", o.store));
    if o.store.trim().is_empty() || [&o.store, &o.title, &o.note, &o.unit].iter().any(|t| t.chars().count() > 160) {
        return wrong("needs a store, and texts of up to 160 letters.");
    }
    if !(1..10_000_000).contains(&o.cents) {
        return wrong("is not above $0 and under $100,000.");
    }
    if o.size.is_some_and(|s| !(s > 0.0 && s < 1e6)) || o.size.is_some() == o.unit.trim().is_empty() {
        return wrong("needs both a size above 0 and its unit, or neither.");
    }
    if !o.url.is_empty() && !o.url.starts_with("https://") {
        return wrong("has a link that does not start with https://.");
    }
    if o.on > today {
        return wrong("was seen on a day that has not come yet.");
    }
    Ok(())
}

/// Takes the file's prices in place of the ones each of its items had. Any mistake refuses the whole file.
pub fn import(dir: &Path, file: &Path, today: NaiveDate) -> Result<usize, String> {
    let found: Vec<Found> = store::read_json(file)?.ok_or_else(|| format!("{} is not there.", file.display()))?;
    let list = list::load(dir)?;
    let mut all = load(dir, &list)?;
    let mut sets = sets(dir, &list)?;
    for f in &found {
        f.offers.iter().try_for_each(|o| check(o, today))?;
        if f.items.is_empty() {
            all.insert(list::find(&list, &f.item)?.id, f.offers.clone());
            continue;
        }
        let ids = f.items.iter().map(|x| Ok(list::find(&list, x)?.id));
        let mut items = ids.collect::<Result<Vec<_>, String>>()?;
        items.sort();
        items.dedup();
        if !f.item.is_empty() || items.len() < 2 {
            return Err("A set names two or more different items in \"items\", and has no \"item\".".into());
        }
        sets.retain(|s| s.items != items);
        let offers = f.offers.clone();
        sets.push(Set { items, offers });
    }
    store::write_json(&dir.join(FILE), &all)?;
    store::write_json(&dir.join(SETS), &sets)?;
    Ok(found.len())
}

/// Made-up prices for the window's first look around.
pub fn sample(today: NaiveDate) -> Prices {
    let offer = |store: &str, cents, size| Offer {
        store: store.into(),
        title: format!("Dish soap, {size} fl oz"),
        cents,
        size: Some(size),
        unit: "fl oz".into(),
        url: String::new(),
        note: String::new(),
        on: today,
        until: None,
        ships: false,
        unconfirmed: false,
    };
    BTreeMap::from([(
        "sample-1".into(),
        vec![offer("Corner Market", 449, 18.0), offer("Big Box", 699, 38.0)],
    )])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_follow_their_item_and_a_mistake_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("budget-peek-prices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        list::add(&dir, "Dish soap", None).unwrap();
        list::add(&dir, "Rice", None).unwrap();
        let day = |s: &str| s.parse::<NaiveDate>().unwrap();
        let f = dir.join("in.json");
        let go = |text: &str| {
            std::fs::write(&f, text).unwrap();
            import(&dir, &f, day("2027-01-05"))
        };
        let shown = || load(&dir, &list::load(&dir).unwrap()).unwrap();
        let good = r#"[{"item":"soap","offers":[{"store":"Big Box","cents":699,"size":38,"unit":"fl oz","url":"https://shop.example/1","on":"2027-01-04"}]}]"#;
        assert_eq!(go(good).unwrap(), 1);
        assert_eq!(shown().values().next().unwrap()[0].cents, 699);
        for (from, to) in [
            ("https://", "javascript:"),
            ("\"size\":38,", ""),
            ("\"size\":38", "\"size\":0"),
            ("2027-01-04", "2027-01-06"),
            ("699", "0"),
            ("\"soap\"", "\"tea\""),
        ] {
            assert!(go(&good.replace(from, to)).is_err(), "{to}");
        }
        assert_eq!(shown().len(), 1);
        let sets = || super::sets(&dir, &list::load(&dir).unwrap()).unwrap();
        let set = good.replace(r#""item":"soap""#, r#""items":["rice","soap"]"#);
        go(&set).unwrap();
        go(&set.replace(r#"["rice","soap"]"#, r#"["soap","rice"]"#).replace("699", "650")).unwrap();
        assert_eq!(
            (sets().len(), sets()[0].offers[0].cents),
            (1, 650),
            "the same items in either order are one set"
        );
        assert_eq!(
            shown().values().next().unwrap()[0].cents,
            699,
            "a set leaves the prices apart alone"
        );
        for to in [r#"["soap"]"#, r#"["soap","dish"]"#, r#"["soap","tea"]"#] {
            assert!(go(&set.replace(r#"["rice","soap"]"#, to)).is_err(), "{to}");
        }
        assert_eq!(sets().len(), 1);
        let soap = list::find(&list::load(&dir).unwrap(), "soap").unwrap();
        list::put(&dir, vec![list::Item { gone: true, ..soap }], list::now()).unwrap();
        assert!(shown().is_empty(), "the item is off the list");
        assert!(sets().is_empty(), "a set needs all of its items");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
