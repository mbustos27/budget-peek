//! The ledger: what people owe, the payments that came in, and which payment covers what.

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Unsorted,
    Payback,
    /// A gift, pay for work, or anything else that is not a payback.
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub owed: u32,
    pub cents: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Payment {
    pub id: u32,
    pub from: String,
    pub cents: i64,
    pub date: NaiveDate,
    #[serde(default)]
    pub memo: String,
    /// Zelle, Venmo, Cash and so on.
    pub service: String,
    /// The service's own transaction number, which is the same in every email about the payment.
    #[serde(default)]
    pub number: Option<String>,
    #[serde(default)]
    pub link: Option<String>,
    /// The bank deposit that matches, once one was seen.
    #[serde(default)]
    pub bank: Option<String>,
    #[serde(default)]
    pub sort: Sort,
    /// How it got sorted: "memo", "amount" or "you".
    #[serde(default)]
    pub by: String,
    /// Set when the person undid a match, so the same match is not made again.
    #[serde(default)]
    pub hands_off: bool,
    #[serde(default)]
    pub parts: Vec<Part>,
}

impl Payment {
    fn free(&self) -> i64 {
        self.cents - self.parts.iter().map(|p| p.cents).sum::<i64>()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Owed {
    pub id: u32,
    pub who: String,
    pub what: String,
    pub cents: i64,
    pub date: NaiveDate,
    #[serde(default)]
    pub written_off: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    pub last_id: u32,
    pub payments: Vec<Payment>,
    pub owed: Vec<Owed>,
    /// The days the bank rows cover, first and last.
    #[serde(default)]
    pub bank_days: Option<(NaiveDate, NaiveDate)>,
}

/// Something the person bought, to pick from when adding what someone owes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Purchase {
    pub date: NaiveDate,
    pub name: String,
    pub cents: i64,
}

/// Every change a person can make, from the window or the command line.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    Owe {
        who: String,
        amount: String,
        what: String,
        date: Option<NaiveDate>,
    },
    /// A payment is a payback, toward one thing owed when given.
    Payback {
        payment: u32,
        owed: Option<u32>,
    },
    /// A payment is not a payback.
    Other {
        payment: u32,
    },
    /// Every other waiting payment with the same name gets sorted like this one.
    Same {
        payment: u32,
    },
    /// Back to the list of payments to sort.
    Unsort {
        payment: u32,
    },
    /// Paid back outside the emails. Without an amount, all that is open.
    Paid {
        owed: u32,
        amount: Option<String>,
    },
    #[serde(rename = "writeoff")]
    WriteOff {
        owed: u32,
    },
    Remove {
        owed: u32,
    },
}

/// "1,234.50", "$25" or "25" to cents.
pub fn cents(s: &str) -> Result<i64, String> {
    let bad = || format!("\"{}\" is not an amount.", s.trim());
    let t = s.trim().trim_start_matches('$').replace(',', "");
    let (whole, frac) = t.split_once('.').unwrap_or((&t, ""));
    let digits = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
    if whole.len() + frac.len() == 0 || whole.len() > 7 || frac.len() > 2 || !digits(whole) || !digits(frac) {
        return Err(bad());
    }
    let c = format!("{whole}{frac:0<2}").parse::<i64>().map_err(|_| bad())?;
    if c == 0 {
        return Err("The amount has to be more than zero.".into());
    }
    Ok(c)
}

pub fn dollars(c: i64) -> String {
    let whole = (c / 100).to_string();
    let mut s = String::new();
    for (i, d) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            s.push(',');
        }
        s.push(d);
    }
    match c % 100 {
        0 => format!("${s}"),
        f => format!("${s}.{f:02}"),
    }
}

/// One line of plain text, without control characters.
pub fn plain(s: &str, max: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// "Sam" and "SAM RIVERA" are the same person: every word of the shorter name is in the longer one.
pub fn same_person(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    !short.is_empty() && short.iter().all(|w| long.contains(w))
}

/// What the memo itself says. Everything else waits for the person.
pub fn sort_by_memo(memo: &str) -> Sort {
    let w = words(memo);
    let any = |list: &[&str]| w.iter().any(|x| list.iter().any(|l| x.starts_with(l)));
    if any(&["reimb", "payback", "repay"]) || memo.to_lowercase().contains("pay back") {
        Sort::Payback
    } else if any(&["birthday", "bday", "gift", "christmas", "xmas"]) {
        Sort::Other
    } else {
        Sort::Unsorted
    }
}

impl Ledger {
    pub fn next_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    pub fn paid(&self, owed: u32) -> i64 {
        self.payments
            .iter()
            .flat_map(|p| &p.parts)
            .filter(|x| x.owed == owed)
            .map(|x| x.cents)
            .sum()
    }

    /// What is still open on one thing owed.
    pub fn open(&self, o: &Owed) -> i64 {
        if o.written_off {
            0
        } else {
            o.cents - self.paid(o.id)
        }
    }

    fn find_owed(&self, id: u32) -> Result<&Owed, String> {
        self.owed
            .iter()
            .find(|o| o.id == id)
            .ok_or(format!("Nothing owed has the number {id}."))
    }

    fn payment(&mut self, id: u32) -> Result<&mut Payment, String> {
        self.payments
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(format!("No payment has the number {id}."))
    }

    /// Does one change and says what happened.
    pub fn act(&mut self, a: Action, today: NaiveDate) -> Result<String, String> {
        match a {
            Action::Owe { who, amount, what, date } => {
                let (who, what) = (plain(&who, 60), plain(&what, 80));
                if words(&who).is_empty() {
                    return Err("Who owes it is missing.".into());
                }
                let (cents, date) = (cents(&amount)?, date.unwrap_or(today));
                if date > today {
                    return Err("The date is in the future.".into());
                }
                let id = self.next_id();
                let said = format!("{who} owes {}.", dollars(cents));
                self.owed.push(Owed {
                    id,
                    who,
                    what,
                    cents,
                    date,
                    written_off: false,
                });
                self.match_exact();
                Ok(match self.payments.iter().find(|p| p.parts.iter().any(|x| x.owed == id)) {
                    Some(p) => format!(
                        "{said} The {} payment from {} covers it.",
                        dollars(p.cents),
                        p.date.format("%b %-d")
                    ),
                    None => said,
                })
            }
            Action::Payback { payment, owed } => {
                let open = match owed {
                    Some(id) => {
                        let open = self.open(self.find_owed(id)?);
                        if open <= 0 {
                            return Err("That is already settled.".into());
                        }
                        Some((id, open))
                    }
                    None => None,
                };
                let p = self.payment(payment)?;
                p.sort = Sort::Payback;
                p.by = "you".into();
                if let Some((id, open)) = open {
                    let part = open.min(p.free());
                    if part <= 0 {
                        return Err("All of this payment is already used.".into());
                    }
                    p.parts.push(Part { owed: id, cents: part });
                    return Ok(format!("{} of {}'s payment put toward it.", dollars(part), p.from));
                }
                Ok(format!("{} from {} is a payback.", dollars(p.cents), p.from))
            }
            Action::Other { payment } | Action::Unsort { payment } => {
                let p = self.payment(payment)?;
                p.sort = if matches!(a, Action::Other { .. }) {
                    Sort::Other
                } else {
                    Sort::Unsorted
                };
                p.by = "you".into();
                p.hands_off = true;
                p.parts.clear();
                Ok(match p.sort {
                    Sort::Other => format!("{} from {} is not a payback.", dollars(p.cents), p.from),
                    _ => format!("{} from {} is back in the list to sort.", dollars(p.cents), p.from),
                })
            }
            Action::Same { payment } => {
                let like = self.payment(payment)?.clone();
                if like.sort == Sort::Unsorted {
                    return Err("That payment is not sorted yet.".into());
                }
                let (mut n, mut sum) = (0, 0);
                for p in self.payments.iter_mut().filter(|p| p.sort == Sort::Unsorted && p.from == like.from) {
                    p.sort = like.sort;
                    p.by = "you".into();
                    p.hands_off = like.sort == Sort::Other;
                    (n, sum) = (n + 1, sum + p.cents);
                }
                let what = if like.sort == Sort::Other { "not paybacks" } else { "paybacks" };
                match n {
                    0 => Err(format!("No other payment from {} is waiting.", like.from)),
                    _ => Ok(format!("{n} more from {} sorted as {what}, {} in all.", like.from, dollars(sum))),
                }
            }
            Action::Paid { owed, amount } => {
                let o = self.find_owed(owed)?.clone();
                let open = self.open(&o);
                if open <= 0 {
                    return Err("That is already settled.".into());
                }
                let c = amount.map_or(Ok(open), |a| cents(&a))?;
                if c > open {
                    return Err(format!("Only {} is open.", dollars(open)));
                }
                let id = self.next_id();
                self.payments.push(Payment {
                    id,
                    from: o.who.clone(),
                    cents: c,
                    date: today,
                    memo: o.what,
                    service: "By hand".into(),
                    number: None,
                    link: None,
                    bank: None,
                    sort: Sort::Payback,
                    by: "you".into(),
                    hands_off: true,
                    parts: vec![Part { owed, cents: c }],
                });
                Ok(format!("{} paid {}.", o.who, dollars(c)))
            }
            Action::WriteOff { owed } => {
                let open = self.open(self.find_owed(owed)?);
                let o = self.owed.iter_mut().find(|o| o.id == owed).ok_or("Not found.")?;
                o.written_off = true;
                Ok(format!("{} from {} is written off.", dollars(open), o.who))
            }
            Action::Remove { owed } => {
                let o = self.find_owed(owed)?.clone();
                self.owed.retain(|x| x.id != owed);
                // Money entered by hand belonged to this row only. Real payments stay.
                self.payments
                    .retain(|p| p.service != "By hand" || !p.parts.iter().any(|x| x.owed == owed));
                self.payments.iter_mut().for_each(|p| p.parts.retain(|x| x.owed != owed));
                Ok(format!("{} from {} is removed.", dollars(o.cents), o.who))
            }
        }
    }

    /// Joins a payment to something owed when the person and the amount agree and nothing else fits either one.
    pub fn match_exact(&mut self) {
        let fits = |l: &Ledger, o: &Owed, p: &Payment| {
            p.sort != Sort::Other
                && !p.hands_off
                && p.parts.is_empty()
                && p.cents == o.cents
                && l.open(o) == o.cents
                && p.date >= o.date
                && same_person(&p.from, &o.who)
        };
        let pairs: Vec<(u32, u32)> = self
            .owed
            .iter()
            .flat_map(|o| self.payments.iter().filter(|p| fits(self, o, p)).map(|p| (o.id, p.id)))
            .collect();
        for &(o, p) in &pairs {
            if pairs.iter().filter(|x| x.0 == o || x.1 == p).count() == 1 {
                let pay = self.payments.iter_mut().find(|x| x.id == p).expect("listed above");
                pay.parts.push(Part { owed: o, cents: pay.cents });
                if pay.sort == Sort::Unsorted {
                    pay.sort = Sort::Payback;
                    pay.by = "amount".into();
                }
            }
        }
    }

    /// "bank", "hand", "missing" (the bank rows cover the day and have no such deposit) or "email".
    fn seen(&self, p: &Payment) -> &'static str {
        if p.bank.is_some() {
            return "bank";
        }
        if p.service == "By hand" {
            return "hand";
        }
        // Deposits outside Zelle reach a bank as one transfer of a balance, so only Zelle can be missing.
        let covered = self.bank_days.is_some_and(|(a, b)| p.date >= a && p.date + Days::new(6) <= b);
        if covered && p.service == "Zelle" {
            "missing"
        } else {
            "email"
        }
    }

    /// Payments whose email the bank rows do not back up.
    pub fn missing(&self) -> impl Iterator<Item = &Payment> {
        self.payments.iter().filter(|p| self.seen(p) == "missing")
    }

    /// Everything the window shows.
    pub fn page(&self, today: NaiveDate) -> Value {
        let mut open: Vec<&Owed> = self.owed.iter().filter(|o| self.open(o) > 0).collect();
        open.sort_by_key(|o| (o.date, o.id));
        let mut payments: Vec<&Payment> = self.payments.iter().collect();
        payments.sort_by_key(|p| (std::cmp::Reverse(p.date), std::cmp::Reverse(p.id)));
        let back = payments.iter().filter(|p| p.sort == Sort::Payback);
        json!({
            "open_cents": open.iter().map(|o| self.open(o)).sum::<i64>(),
            "back_cents": back.map(|p| p.cents).sum::<i64>(),
            "since": payments.last().map(|p| p.date),
            "bank_through": self.bank_days.map(|d| d.1),
            "open": open.iter().map(|o| json!({
                "id": o.id, "who": o.who, "what": o.what, "date": o.date, "cents": o.cents, "open": self.open(o),
                "days": (today - o.date).num_days(),
            })).collect::<Vec<_>>(),
            "payments": payments.iter().map(|p| json!({
                "id": p.id, "from": p.from, "cents": p.cents, "date": p.date, "memo": p.memo, "service": p.service,
                "link": p.link, "sort": p.sort, "by": p.by, "seen": self.seen(p), "free": p.free(),
                "toward": p.parts.iter().filter_map(|x| self.owed.iter().find(|o| o.id == x.owed)).map(|o| o.what.clone()).collect::<Vec<_>>(),
                "fits": open.iter().filter(|o| same_person(&o.who, &p.from)).map(|o| o.id).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::import::email;
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    fn owe(l: &mut Ledger, who: &str, amount: &str, date: &str) -> Result<String, String> {
        let a = Action::Owe {
            who: who.into(),
            amount: amount.into(),
            what: "groceries".into(),
            date: Some(d(date)),
        };
        l.act(a, d("2026-12-24"))
    }
    fn pay(l: &mut Ledger, number: &str, amount: &str, date: &str, memo: &str) {
        let row = json!([{ "service": "Zelle", "number": number, "sender": "no.reply.alerts@chase.com", "from": "SAM RIVERA",
            "amount": amount, "date": date, "memo": memo, "link": null }]);
        let r = email(l, &row.to_string(), &Default::default(), d("2026-12-24")).unwrap();
        assert!(r.refused.is_empty(), "{:?}", r.refused);
    }

    #[test]
    fn an_exact_payment_settles_it_whichever_came_first() {
        for owed_first in [true, false] {
            let mut l = Ledger::default();
            if owed_first {
                owe(&mut l, "Sam", "40", "2026-12-01").unwrap();
            }
            pay(&mut l, "1", "40.00", "2026-12-03", "");
            if !owed_first {
                owe(&mut l, "Sam", "40", "2026-12-01").unwrap();
            }
            let v = l.page(d("2026-12-24"));
            assert_eq!(
                (&v["open_cents"], &v["back_cents"]),
                (&json!(0), &json!(4000)),
                "owed first: {owed_first}"
            );
            assert_eq!(v["payments"][0]["by"], "amount");
            // Undoing the match keeps it undone.
            l.act(Action::Unsort { payment: l.payments[0].id }, d("2026-12-24")).unwrap();
            l.match_exact();
            assert_eq!(l.page(d("2026-12-24"))["open_cents"], 4000);
        }
    }

    #[test]
    fn unclear_payments_wait_for_the_person() {
        let mut l = Ledger::default();
        owe(&mut l, "Sam", "40", "2026-12-01").unwrap();
        owe(&mut l, "Sam Rivera", "40", "2026-12-02").unwrap();
        pay(&mut l, "1", "40", "2026-12-03", ""); // two things fit
        pay(&mut l, "2", "15", "2026-12-04", "coffee"); // nothing fits
        owe(&mut l, "Sam", "15", "2026-12-05").unwrap(); // owed after the payment
        owe(&mut l, "Alex", "15", "2026-12-01").unwrap(); // someone else
        assert!(l.payments.iter().all(|p| p.sort == Sort::Unsorted && p.parts.is_empty()));
        assert_eq!(l.page(d("2026-12-24"))["open_cents"], 11000);
    }

    #[test]
    fn part_payments_by_hand_and_write_off() {
        let today = d("2026-12-24");
        let mut l = Ledger::default();
        owe(&mut l, "Sam", "100", "2026-12-01").unwrap();
        let owed = l.owed[0].id;
        pay(&mut l, "1", "30", "2026-12-03", "part");
        let payment = l.payments[0].id;
        l.act(Action::Payback { payment, owed: Some(owed) }, today).unwrap();
        assert_eq!(l.page(today)["open"][0]["open"], 7000);
        assert!(
            l.act(Action::Payback { payment, owed: Some(owed) }, today).is_err(),
            "the same money twice"
        );
        assert!(l
            .act(
                Action::Paid {
                    owed,
                    amount: Some("70.01".into())
                },
                today
            )
            .is_err());
        l.act(
            Action::Paid {
                owed,
                amount: Some("20".into()),
            },
            today,
        )
        .unwrap();
        assert_eq!(l.page(today)["open_cents"], 5000);
        l.act(Action::WriteOff { owed }, today).unwrap();
        let v = l.page(today);
        assert_eq!((&v["open_cents"], &v["back_cents"]), (&json!(0), &json!(5000)));
        l.act(Action::Remove { owed }, today).unwrap();
        assert_eq!(l.page(today)["back_cents"], 3000, "the emailed payment stays, the typed one goes");
    }

    #[test]
    fn the_same_for_everyone_with_that_name_and_nobody_else() {
        let today = d("2026-12-24");
        for (sort, want) in [("payback", Sort::Payback), ("other", Sort::Other)] {
            let mut l = Ledger::default();
            pay(&mut l, "1", "10", "2026-12-01", "");
            pay(&mut l, "2", "20", "2026-12-02", "");
            pay(&mut l, "3", "30", "2026-12-03", "happy birthday");
            pay(&mut l, "4", "40", "2026-12-04", "reimburse");
            l.payments[1].from = "Sam Lee".into();
            pay(&mut l, "5", "50", "2026-12-05", "");
            let first = l.payments[0].id;
            assert!(l.act(Action::Same { payment: first }, today).is_err(), "nothing to copy yet");
            l.act(serde_json::from_value(json!({ "do": sort, "payment": first })).unwrap(), today)
                .unwrap();
            let said = l.act(Action::Same { payment: first }, today).unwrap();
            assert!(said.starts_with("1 more") && said.contains("$50"), "{said}");
            let got: Vec<Sort> = l.payments.iter().map(|p| p.sort).collect();
            assert_eq!(
                got,
                [want, Sort::Unsorted, Sort::Other, Sort::Payback, want],
                "sorted ones stay as they were"
            );
        }
    }

    #[test]
    fn memos_amounts_and_names() {
        for (memo, s) in [
            ("REIMBURSE CORNER SHOP", Sort::Payback),
            ("REIMB PAINT", Sort::Payback),
            ("Happy Birthday", Sort::Other),
            ("Corner Shop", Sort::Unsorted),
            ("", Sort::Unsorted),
        ] {
            assert_eq!(sort_by_memo(memo), s, "{memo}");
        }
        assert_eq!((cents("$1,234.5"), cents("25"), cents(".50")), (Ok(123_450), Ok(2_500), Ok(50)));
        for bad in ["", "0", "-5", "1.234", "abc", "1e3", "99999999"] {
            assert!(cents(bad).is_err(), "{bad}");
        }
        assert_eq!((dollars(123_456_700), dollars(7_135)), ("$1,234,567".into(), "$71.35".into()));
        assert!(same_person("Sam", "SAM RIVERA") && !same_person("Sam", "SAMANTHA LEE") && !same_person("", "Sam"));
    }
}
