//! Money coming in: rows read from payment emails, and bank rows that confirm them.
//! An email can be faked, so its sender is checked here and the payment stays "email only" until the bank has it.

use super::model::{cents, plain, same_person, sort_by_memo, Ledger, Payment, Purchase, Sort};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// config.json, all optional.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// More sender domains to accept, by service: {"Zelle": ["mybank.com"]}.
    pub senders: BTreeMap<String, Vec<String>>,
}

const SENDERS: [(&str, &[&str]); 5] = [
    (
        "Zelle",
        &[
            "chase.com",
            "bankofamerica.com",
            "wellsfargo.com",
            "capitalone.com",
            "citi.com",
            "usbank.com",
            "pnc.com",
            "zellepay.com",
        ],
    ),
    ("Venmo", &["venmo.com"]),
    ("Cash App", &["cash.app", "square.com"]),
    ("PayPal", &["paypal.com"]),
    ("Apple Cash", &["apple.com"]),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    service: String,
    number: String,
    sender: String,
    from: String,
    amount: Value,
    date: NaiveDate,
    #[serde(default)]
    memo: Option<String>,
    #[serde(default)]
    link: Option<String>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub added: usize,
    /// Already known, or joined to its bank row or email.
    pub known: usize,
    pub refused: Vec<String>,
}

fn sender_ok(service: &str, sender: &str, c: &Config) -> bool {
    let host = sender.trim().trim_end_matches('>').rsplit('@').next().unwrap_or("").to_lowercase();
    let own = c
        .senders
        .iter()
        .filter(|(k, _)| *k == service)
        .flat_map(|(_, v)| v.iter().map(String::as_str));
    let known = SENDERS.iter().filter(|(k, _)| *k == service).flat_map(|(_, v)| v.iter().copied());
    sender.contains('@') && known.chain(own).any(|d| host == d || host.ends_with(&format!(".{d}")))
}

/// Same person, same amount, and the bank has it from a day before to five days after.
fn same_money(name: &str, cents: i64, sent: NaiveDate, bank_name: &str, bank_cents: i64, bank_day: NaiveDate) -> bool {
    cents == bank_cents && (-1..=5).contains(&(bank_day - sent).num_days()) && same_person(name, bank_name)
}

/// Adds rows from emails. The same payment twice changes nothing.
pub fn email(l: &mut Ledger, text: &str, c: &Config, today: NaiveDate) -> Result<Report, String> {
    let rows: Vec<Value> =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("The file is not a list of rows: {e}"))?;
    let mut r = Report::default();
    for (i, v) in rows.into_iter().enumerate() {
        match row(v, c, today) {
            Err(why) => r.refused.push(format!("Row {}: {why}", i + 1)),
            Ok(p) => {
                if l.payments.iter().any(|x| x.service == p.service && x.number == p.number) {
                    r.known += 1;
                    continue;
                }
                // The bank may have had it first.
                let from_bank = l.payments.iter_mut().find(|x| {
                    x.number.is_none()
                        && x.bank.is_some()
                        && x.service == p.service
                        && same_money(&p.from, p.cents, p.date, &x.from, x.cents, x.date)
                });
                if let Some(x) = from_bank {
                    (x.number, x.link, x.memo, x.from, x.date) = (p.number, p.link, p.memo, p.from, p.date);
                    if x.sort == Sort::Unsorted && x.by.is_empty() {
                        (x.sort, x.by) = (p.sort, p.by);
                    }
                    r.known += 1;
                    continue;
                }
                let id = l.next_id();
                l.payments.push(Payment { id, ..p });
                r.added += 1;
            }
        }
    }
    l.match_exact();
    Ok(r)
}

fn row(v: Value, c: &Config, today: NaiveDate) -> Result<Payment, String> {
    let r: Row = serde_json::from_value(v).map_err(|e| e.to_string())?;
    if !sender_ok(&r.service, &r.sender, c) {
        return Err(format!(
            "{} does not send {} emails. It may be fake.",
            plain(&r.sender, 80),
            plain(&r.service, 20)
        ));
    }
    let amount = match &r.amount {
        Value::String(s) => cents(s)?,
        Value::Number(n) => cents(&n.to_string())?,
        _ => return Err("the amount is missing.".into()),
    };
    if r.date > today {
        return Err("the date is in the future.".into());
    }
    let (from, number, memo) = (
        calm(&plain(&r.from, 60)),
        plain(&r.number, 40),
        plain(r.memo.as_deref().unwrap_or(""), 80),
    );
    if from.is_empty() || number.is_empty() {
        return Err("who sent it or the transaction number is missing.".into());
    }
    if r.link.as_ref().is_some_and(|x| !x.starts_with("https://mail.google.com/")) {
        return Err("the link does not go to Gmail.".into());
    }
    let sort = sort_by_memo(&memo);
    Ok(Payment {
        id: 0,
        from,
        cents: amount,
        date: r.date,
        by: if sort == Sort::Unsorted { String::new() } else { "memo".into() },
        memo,
        service: r.service,
        number: Some(number),
        link: r.link,
        bank: None,
        sort,
        hands_off: false,
        parts: vec![],
    })
}

/// "Zelle payment from SAM RIVERA 28494629455" to the name and the code at the end.
fn zelle_in(s: &str) -> Option<(String, Option<String>)> {
    let at = s.to_lowercase().find("zelle")?;
    // Lower case can change a letter's length, so the cut has to be on a letter's edge.
    let rest = s.get(at..)?;
    let from = rest.to_ascii_lowercase().find("from ")?;
    let mut w: Vec<&str> = rest[from + 5..].split_whitespace().collect();
    let code = w
        .last()
        .filter(|x| x.len() >= 8 && x.bytes().any(|b| b.is_ascii_digit()))
        .map(|x| x.to_string());
    if code.is_some() {
        w.pop();
    }
    (!w.is_empty()).then(|| (calm(&plain(&w.join(" "), 60)), code))
}

/// Banks send names in capitals: "SAM RIVERA" reads better as "Sam Rivera".
fn calm(name: &str) -> String {
    if name.chars().any(char::is_lowercase) {
        return name.into();
    }
    let word = |w: &str| {
        let mut c = w.chars();
        match c.next() {
            Some(first) if !["LLC", "LLP", "INC"].contains(&w) => first.to_string() + &c.as_str().to_lowercase(),
            _ => w.into(),
        }
    };
    name.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

fn split(line: &str) -> Vec<String> {
    let (mut out, mut cell, mut quoted) = (vec![], String::new(), false);
    for ch in line.chars() {
        match ch {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cell).trim().to_string()),
            c => cell.push(c),
        }
    }
    out.push(cell.trim().to_string());
    out
}

type BankRow = (NaiveDate, String, String);

/// The date, description and amount of each row in a bank's CSV. A row whose date is not readable is an error.
fn table(text: &str) -> Result<Vec<Result<BankRow, String>>, String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().filter(|x| !x.trim().is_empty());
    let head: Vec<String> = split(lines.next().unwrap_or("")).iter().map(|x| x.to_lowercase()).collect();
    let col = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let (Some(day), Some(name), Some(amount)) = (
        col(&["posting date", "transaction date", "date"]),
        col(&["description", "payee", "name"]),
        col(&["amount"]),
    ) else {
        return Err("The file needs a date, a description and an amount column.".into());
    };
    let row = |(i, line): (usize, &str)| {
        let cells = split(line);
        let at = |k: usize| cells.get(k).cloned().unwrap_or_default();
        let d = at(day);
        let date = d.parse().ok().or_else(|| NaiveDate::parse_from_str(&d, "%m/%d/%Y").ok());
        let date = date.ok_or_else(|| format!("Row {}: \"{}\" is not a date.", i + 2, plain(&d, 20)))?;
        Ok((date, at(name), at(amount)))
    };
    Ok(lines.enumerate().map(row).collect())
}

/// Money spent in the last 60 days, newest first, to pick from when adding what someone owes. Money out is negative.
pub fn purchases(text: &str, today: NaiveDate) -> Result<(Vec<Purchase>, Vec<String>), String> {
    let (mut out, mut refused) = (vec![], vec![]);
    for row in table(text)? {
        match row {
            Err(why) => refused.push(why),
            Ok((date, name, amount)) => {
                let spent = amount.strip_prefix('-').and_then(|a| cents(a).ok());
                let name = calm(&plain(&name, 60));
                if let (Some(cents), false, 0..=60) = (spent, name.is_empty(), (today - date).num_days()) {
                    out.push(Purchase { date, name, cents });
                }
            }
        }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.date));
    Ok((out, refused))
}

/// Reads a bank's CSV (money in is positive) and confirms payments with it.
/// A Zelle deposit without an email becomes a payment of its own.
pub fn bank(l: &mut Ledger, text: &str, since: Option<NaiveDate>) -> Result<Report, String> {
    let (mut r, mut days) = (Report::default(), vec![]);
    for row in table(text)? {
        let (date, name, amount) = match row {
            Ok(x) => x,
            Err(why) => {
                r.refused.push(why);
                continue;
            }
        };
        if since.is_some_and(|s| date < s) {
            continue;
        }
        days.push(date);
        let (Some((from, code)), Ok(got)) = (zelle_in(&name), cents(&amount)) else {
            continue; // Not a Zelle payment that came in.
        };
        let key = code.clone().unwrap_or_else(|| format!("{date} {got} {from}"));
        if l.payments.iter().any(|p| p.bank.as_deref() == Some(&key)) {
            r.known += 1;
            continue;
        }
        let waiting = |p: &&mut Payment| p.bank.is_none() && p.service == "Zelle";
        let by_number = l
            .payments
            .iter_mut()
            .filter(waiting)
            .find(|p| p.number == code && code.is_some() && p.cents == got);
        let found = match by_number {
            Some(p) => Some(p),
            None => l
                .payments
                .iter_mut()
                .filter(waiting)
                .find(|p| same_money(&p.from, p.cents, p.date, &from, got, date)),
        };
        if let Some(p) = found {
            p.bank = Some(key);
            r.known += 1;
            continue;
        }
        let id = l.next_id();
        l.payments.push(Payment {
            id,
            from,
            cents: got,
            date,
            memo: String::new(),
            service: "Zelle".into(),
            number: None,
            link: None,
            bank: Some(key),
            sort: Sort::Unsorted,
            by: String::new(),
            hands_off: false,
            parts: vec![],
        });
        r.added += 1;
    }
    if let (Some(&a), Some(&b)) = (days.iter().min(), days.iter().max()) {
        l.bank_days = Some(match l.bank_days {
            // Days between two files that do not touch were never seen.
            Some((x, y)) if a <= y.succ_opt().unwrap_or(y) && x <= b.succ_opt().unwrap_or(b) => (a.min(x), b.max(y)),
            _ => (a, b),
        });
    }
    l.match_exact();
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    fn mail(number: &str, sender: &str, date: &str) -> Value {
        json!({ "service": "Zelle", "number": number, "sender": sender, "from": "SAM RIVERA", "amount": "48.00",
            "date": date, "memo": "REIMBURSE MARKET", "link": "https://mail.google.com/mail/#all/1" })
    }
    fn take(l: &mut Ledger, rows: &[Value]) -> Report {
        email(l, &json!(rows).to_string(), &Config::default(), d("2026-12-24")).unwrap()
    }
    const CHASE: &str = "Details,Posting Date,Description,Amount,Type\n\
        CREDIT,12/03/2026,\"Zelle payment from SAM RIVERA 90000000001\",48.00,X\n\
        DEBIT,12/20/2026,\"Zelle payment to SAM RIVERA 90000000009\",-48.00,X\n\
        CREDIT,12/20/2026,PAYROLL,900.00,X\n";

    #[test]
    fn email_and_bank_become_one_payment_in_either_order() {
        for (number, bank_first) in [("90000000001", true), ("90000000001", false), ("other", true), ("other", false)] {
            let mut l = Ledger::default();
            let row = mail(number, "Bank <no.reply@alerts.chase.com>", "2026-12-02");
            if bank_first {
                bank(&mut l, CHASE, None).unwrap();
            }
            take(&mut l, std::slice::from_ref(&row));
            if !bank_first {
                bank(&mut l, CHASE, None).unwrap();
            }
            take(&mut l, &[row]);
            bank(&mut l, CHASE, None).unwrap();
            assert_eq!(l.payments.len(), 1, "{number} {bank_first}");
            let v = l.page(d("2026-12-24"));
            assert_eq!(
                (&v["payments"][0]["seen"], &v["payments"][0]["sort"]),
                (&json!("bank"), &json!("payback"))
            );
            assert_eq!(v["payments"][0]["memo"], "REIMBURSE MARKET");
            assert_eq!(v["payments"][0]["from"], "Sam Rivera");
        }
    }

    #[test]
    fn an_email_the_bank_never_had_is_called_missing() {
        let mut l = Ledger::default();
        take(
            &mut l,
            &[mail("5", "a@chase.com", "2026-12-10"), mail("6", "a@chase.com", "2026-12-18")],
        );
        bank(&mut l, CHASE, None).unwrap();
        let seen = |l: &Ledger, n: &str| {
            let i = l.payments.iter().find(|p| p.number.as_deref() == Some(n)).unwrap().id;
            let v = l.page(d("2026-12-24"));
            v["payments"].as_array().unwrap().iter().find(|p| p["id"] == i).unwrap()["seen"].clone()
        };
        assert_eq!(
            (seen(&l, "5"), seen(&l, "6")),
            (json!("missing"), json!("email")),
            "the second is too recent to tell"
        );
        assert_eq!(l.payments.len(), 3, "the deposit from 12/03 has no email");
    }

    #[test]
    fn purchases_are_money_out_from_the_last_sixty_days() {
        let text = "date,description,amount\n2026-12-03,CORNER MARKET,-41.20\n2026-12-20,DINER,-30\n2026-12-21,PAYROLL,900\n2026-09-01,OLD SHOP,-5\nsoon,X,-1\n";
        let (got, refused) = purchases(text, d("2026-12-24")).unwrap();
        let got: Vec<_> = got.iter().map(|p| (p.name.as_str(), p.cents)).collect();
        assert_eq!((got, refused.len()), (vec![("Diner", 3_000), ("Corner Market", 4_120)], 1));
    }

    #[test]
    fn fake_or_broken_rows_are_refused_and_the_rest_go_in() {
        let mut l = Ledger::default();
        let with = |k: &str, v: Value| {
            let mut r = mail("7", "a@chase.com", "2026-12-02");
            r[k] = v;
            r
        };
        let r = take(
            &mut l,
            &[
                mail("1", "alerts@chase.com.example.net", "2026-12-02"),
                mail("2", "alerts@notchase.com", "2026-12-02"),
                with("service", json!("Venmo")),
                with("amount", json!("-5")),
                with("date", json!("2027-01-01")),
                with("link", json!("https://example.net/")),
                with("body", json!("extra")),
                mail("3", "alerts@chase.com", "2026-12-02"),
            ],
        );
        assert_eq!((r.added, r.refused.len()), (1, 7), "{:?}", r.refused);
    }
}
