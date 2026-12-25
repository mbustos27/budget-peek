//! What a store sells, from the list in assets/stores.tsv. The list is part of the program: nothing is looked up online.

use crate::sort::{categories, store_text};
use crate::spend::{Rule, Spending};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

/// Each kind of store, and the words a budget's own category for it can have. The first word that fits wins.
const WORDS: [(&str, &[&str]); 24] = [
    ("groceries", &["grocer", "supermarket", "food"]),
    ("eating", &["dining", "restaurant", "eating", "takeout", "food"]),
    ("coffee", &["coffee", "cafe", "snack", "dining", "restaurant", "eating"]),
    ("snacks", &["snack", "dessert", "treat", "coffee", "dining", "restaurant", "eating"]),
    ("fuel", &["fuel", "gas", "car", "auto", "transport"]),
    ("charging", &["charging", "fuel", "car", "auto", "transport"]),
    ("convenience", &["convenience", "snack"]),
    ("car", &["car", "auto", "vehicle", "transport"]),
    ("health", &["health", "medical", "pharmacy", "doctor"]),
    ("fitness", &["fitness", "gym", "sport", "health"]),
    ("beauty", &["beauty", "personal care", "shopping"]),
    ("clothes", &["cloth", "shopping"]),
    ("home", &["household", "home", "furniture", "shopping"]),
    ("electronics", &["electronic", "shopping"]),
    ("shopping", &["shopping"]),
    ("general", &["shopping"]),
    ("fun", &["entertainment", "fun", "hobby", "hobbies"]),
    ("travel", &["travel", "vacation"]),
    ("pets", &["pet"]),
    ("phone", &["phone", "cell", "mobile"]),
    ("internet", &["internet", "utilities", "phone"]),
    ("streaming", &["subscription", "streaming", "entertainment"]),
    ("games", &["game", "entertainment", "hobby", "hobbies"]),
    ("rides", &["ride", "transport", "travel"]),
];

/// Written in front of the store's own name by the company that took the card.
const IN_FRONT: [&str; 9] = ["sq", "tst", "py", "sp", "dd", "paypal", "pos", "debit", "purchase"];

/// Names so short that they need this exception to stand for a store when more words follow.
const SHORT: [&str; 11] = ["amc", "arco", "cvs", "etsy", "hulu", "ikea", "lyft", "temu", "uber", "ulta", "usps"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Store {
    pub name: String,
    pub kinds: Vec<&'static str>,
}

fn list() -> &'static HashMap<&'static str, Store> {
    static LIST: OnceLock<HashMap<&'static str, Store>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("../assets/stores.tsv")
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                let (key, name, kinds) = (f.next()?, f.next()?, f.next()?);
                Some((
                    key,
                    Store {
                        name: name.into(),
                        kinds: kinds.split(',').collect(),
                    },
                ))
            })
            .collect()
    })
}

/// The words of a name, small and without marks, from the store's own name on.
pub fn name_words(merchant: &str) -> Vec<String> {
    // Apostrophes and dots sit inside a name; every other mark parts two words.
    let web = merchant.to_lowercase().replace("www.", " ").replace(".com", " ");
    let plain = web.replace(['\'', '’', '.'], "").replace('&', " and ");
    let mut words: Vec<String> = plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    while words.len() > 1 && IN_FRONT.contains(&&*words[0]) {
        words.remove(0);
    }
    words
}

/// A name the way stores.tsv keeps it.
pub fn key(name: &str) -> String {
    name_words(name).concat()
}

/// The store a bank's name starts with. The most words that fit win, so "Costco Gas" is not Costco.
pub fn find(merchant: &str) -> Option<&'static Store> {
    let words = name_words(merchant);
    // Toast takes cards for places that serve food, so a shop of the same name is another store.
    let food = merchant.get(..3).is_some_and(|x| x.eq_ignore_ascii_case("tst")) && !words.first().is_some_and(|w| w.starts_with("tst"));
    (1..=words.len().min(6)).rev().find_map(|n| {
        let key = words[..n].concat();
        // A short word such as "sun" starts too many names to say anything by itself.
        (key.len() >= 5 || SHORT.contains(&&*key) || n == words.len() || n > 1 || words[n].chars().any(|c| c.is_ascii_digit()))
            .then(|| list().get(&*key))
            .flatten()
            .filter(|s| !food || s.kinds.iter().any(|k| ["eating", "coffee", "snacks"].contains(k)))
    })
}

/// A short word has to stand alone, so "car" fits "Car repairs" and not "Child care". A longer one can be a start.
fn says(category: &str, word: &str) -> bool {
    let c = category.to_lowercase();
    if word.contains(' ') || word.len() > 4 {
        return format!(" {c}").contains(&format!(" {word}"));
    }
    c.split(|x: char| !x.is_alphanumeric())
        .any(|w| w == word || w.strip_suffix('s') == Some(word))
}

/// The budget's own category for a store. None when the store sells several kinds that go in different ones.
fn category(store: &Store, own: &[String]) -> Option<String> {
    // A gas station has a shop and often a car wash; the gas is what the money mostly goes to.
    let fuel = store.kinds.contains(&"fuel");
    let mut all = store.kinds.iter().filter(|k| !fuel || **k == "fuel").map(|k| {
        let words = WORDS.iter().find(|(kind, _)| kind == k)?.1;
        words.iter().find_map(|w| own.iter().find(|c| says(c, w)))
    });
    let first = all.next()??;
    all.all(|c| c == Some(first)).then(|| first.clone())
}

/// A store without a category yet.
#[derive(Debug, PartialEq, Serialize)]
pub struct New {
    pub text: String,
    pub cents: i64,
    pub date: chrono::NaiveDate,
    /// The one answer, when there is one.
    pub category: Option<String>,
    pub store: Option<Store>,
    /// Who said so: the list, the map or the model.
    pub by: Option<&'static str>,
}

impl New {
    pub fn tell(&mut self, store: Store, own: &[String], by: &'static str) {
        self.category = category(&store, own);
        self.store = Some(store);
        self.by = Some(by);
    }
}

/// Every store no rule and no bank category covers, once each, the newest purchase of it.
pub fn new(s: &Spending, lines: &[&str]) -> Vec<New> {
    let own = categories(s, lines);
    let mut found = BTreeMap::new();
    for p in s
        .purchases
        .iter()
        .filter(|p| p.category.is_empty() && !s.ignored(&p.merchant) && s.rule(p).is_none())
    {
        let Some(text) = store_text(&p.merchant) else { continue };
        let mut one = New {
            text: text.clone(),
            cents: p.cents,
            date: p.date,
            category: None,
            store: None,
            by: None,
        };
        if let Some(x) = find(&p.merchant) {
            one.tell(x.clone(), &own, "list");
        }
        if found.get(&text).is_none_or(|o: &New| o.date < p.date) {
            found.insert(text, one);
        }
    }
    found.into_values().collect()
}

/// Makes a rule for each store with one answer. The same rule a tap makes, so a tap replaces it.
pub fn save(s: &mut Spending, new: &[New]) -> usize {
    let mut n = 0;
    for x in new {
        if let (Some(category), Some(store)) = (&x.category, &x.store) {
            n += 1;
            s.rules.push(Rule {
                text: x.text.clone(),
                category: category.clone(),
                name: Some(store.name.clone()),
                ..Rule::default()
            });
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spend::Purchase;

    #[test]
    fn a_bank_name_finds_its_store() {
        let name = |m: &str| find(m).map(|s| &*s.name);
        for (bank, store) in [
            ("STARBUCKS STORE 01234 ANYTOWN", "Starbucks"),
            ("TST* CHILI'S 0042", "Chili's"),
            ("IN-N-OUT BURGER 123", "In-N-Out"),
            ("SMART & FINAL 456", "Smart & Final"),
            ("COSTCO GAS #0123", "Costco Gas"),
            ("COSTCO WHSE #0123", "Costco"),
            ("WM SUPERCENTER #1234", "Walmart"),
            ("AMZN Mktp US*AB12C", "Amazon"),
            ("NETFLIX.COM", "Netflix"),
            ("7-ELEVEN 01234", "7-Eleven"),
            ("AMAZON PRIME Amzn.com/bill", "Amazon Prime"),
            ("OLD NAVY 0123", "Old Navy"),
            ("APPLE.COM/BILL 866-712-7753", "Apple"),
            ("GOOGLE *YouTube", "YouTube"),
            ("DD *DOORDASH DINER", "DoorDash"),
            ("WWW.TARGET.COM", "Target"),
            ("ARCO ANYTOWN", "Arco"),
        ] {
            assert_eq!(name(bank), Some(store), "{bank}");
        }
        for none in ["QZX HOLDINGS", "", "***", "JOE SAMPLE", "SUN AND MOON GIFTS", "TST* OLD NAVY GRILL"] {
            assert_eq!(name(none), None, "{none}");
        }
    }

    #[test]
    fn a_category_is_the_budgets_own_or_none() {
        let own = |c: &[&str]| c.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let at = |m: &str, c: &[&str]| category(find(m).unwrap(), &own(c));
        assert_eq!(at("STARBUCKS", &["Coffee", "Dining out"]).as_deref(), Some("Coffee"));
        assert_eq!(at("STARBUCKS", &["Dining out"]).as_deref(), Some("Dining out"));
        assert_eq!(at("STARBUCKS", &["Rent"]), None);
        assert_eq!(at("COSTCO WHSE", &["Groceries", "Shopping"]), None, "it sells both");
        assert_eq!(at("CHEVRON", &["Child care", "Scarves"]), None);
        assert_eq!(at("CHEVRON", &["Child care", "Car"]).as_deref(), Some("Car"));
    }

    #[test]
    fn only_new_stores_are_sorted_and_a_rule_made_by_hand_stays() {
        let buy = |d: &str, m: &str, cents| Purchase {
            date: d.parse().unwrap(),
            merchant: m.into(),
            category: String::new(),
            cents,
            seen: None,
        };
        let rule = |t: &str, c: &str| Rule {
            text: t.into(),
            category: c.into(),
            ..Rule::default()
        };
        let mut s = Spending {
            rules: vec![rule("CHEVRON", "Work"), rule("diner", "Dining out"), rule("market", "Groceries")],
            purchases: vec![
                buy("2027-01-02", "SUBWAY 01234", 900),
                buy("2027-01-04", "SUBWAY 05678", 1100),
                buy("2027-01-03", "CHEVRON 0099", 4000),
                buy("2027-01-03", "QZX HOLDINGS", 700),
            ],
            ..Spending::default()
        };
        let got = new(&s, &[]);
        let short: Vec<_> = got.iter().map(|x| (&*x.text, x.cents, x.category.as_deref())).collect();
        assert_eq!(short, [("QZX HOLDINGS", 700, None), ("SUBWAY", 1100, Some("Dining out"))]);
        assert_eq!(save(&mut s, &got), 1);
        assert_eq!(s.sort(&s.purchases[0]), ("Dining out".into(), "Subway".into()));
        assert_eq!(s.sort(&s.purchases[2]).0, "Work");
        assert_eq!(new(&s, &[]).len(), 1, "asked once");
    }
}
