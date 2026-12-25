//! Reads the files banks let people download: CSV from the banks in the README, and OFX, QFX and QBO
//! from any bank. The layout is found from the column names, and each one's plus and minus is known.

use crate::model::parse_money;
use crate::spend::{cells, Purchase};
use chrono::NaiveDate;

#[derive(Debug, PartialEq)]
pub struct File {
    /// What the file was read as, to print.
    pub format: &'static str,
    /// Money spent, and refunds on a card. Deposits and card payments are left out.
    pub purchases: Vec<Purchase>,
    pub left_out: usize,
}

#[derive(Clone, Copy)]
enum Amount {
    /// One column; true when spending is written as a plain number and money in as a negative one.
    Signed(usize, bool),
    /// Money out and money in have a column each.
    Two(usize, usize),
    /// A plain number, and a column that says Debit or Credit.
    Typed(usize, usize),
}

struct Layout {
    format: &'static str,
    card: bool,
    date: usize,
    name: usize,
    amount: Amount,
    /// The bank's own category, where it has one.
    category: Option<usize>,
    /// The column that says "Payment" on a card.
    kind: Option<usize>,
}

fn layout(head: &[String]) -> Option<Layout> {
    let h: Vec<String> = head.iter().map(|x| x.trim().to_lowercase()).collect();
    let col = |names: &[&str]| names.iter().find_map(|n| h.iter().position(|x| x == n));
    let has = |n: &str| h.iter().any(|x| x == n);
    let date = col(&[
        "transaction date",
        "trans. date",
        "trans date",
        "date",
        "posting date",
        "posted date",
        "post date",
    ])?;
    let name = col(&["description", "transaction description", "payee", "merchant", "name"])?;
    let discover = has("trans. date");
    let amount = match (
        col(&["debit"]),
        col(&["credit"]),
        col(&["transaction type"]),
        col(&["amount", "transaction amount"]),
    ) {
        (Some(out), Some(into), ..) => Amount::Two(out, into),
        (_, _, Some(t), Some(a)) if has("transaction amount") => Amount::Typed(a, t),
        (.., Some(a)) => Amount::Signed(a, discover),
        _ => return None,
    };
    let (format, card) = if discover {
        ("Discover card", true)
    } else if has("card no.") {
        ("Capital One card", true)
    } else if has("transaction amount") {
        ("Capital One checking or savings", false)
    } else if has("reference number") && has("payee") {
        ("Bank of America card", true)
    } else if has("running bal.") {
        ("Bank of America checking or savings", false)
    } else if has("posting date") && has("details") {
        ("Chase checking or savings", false)
    } else if has("post date") && has("memo") {
        ("Chase card", true)
    } else if has("transaction description") {
        ("Discover checking or savings", false)
    } else {
        ("a bank file where money out is negative", false)
    };
    Some(Layout {
        format,
        card,
        date,
        name,
        amount,
        category: col(&["category"]),
        kind: col(&["type", "category"]),
    })
}

/// Wells Fargo writes no column names: date, amount, *, check number, description.
fn wells_fargo(row: &[String]) -> bool {
    row.len() >= 5 && date(&row[0]).is_some() && signed(&row[1]).is_ok() && row[2].trim() == "*"
}

fn date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    let short = s.rsplit('/').next().is_some_and(|y| y.len() == 2);
    s.parse()
        .ok()
        .or_else(|| NaiveDate::parse_from_str(s, if short { "%m/%d/%y" } else { "%m/%d/%Y" }).ok())
}

/// "-1,234.50", "-$5", "+5" and "(5.00)" to cents.
fn signed(s: &str) -> Result<i64, String> {
    let s = s.trim();
    let (neg, rest) = match s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        Some(x) => (true, x),
        None => match s.strip_prefix('-') {
            Some(x) => (true, x),
            None => (false, s.strip_prefix('+').unwrap_or(s)),
        },
    };
    // Some banks write "12.5000".
    let rest = rest.trim();
    let end = rest
        .split_once('.')
        .filter(|(_, f)| f.len() > 2 && f.is_ascii() && f[2..].chars().all(|c| c == '0'));
    let cents = parse_money(&end.map_or(rest.to_string(), |(w, f)| format!("{w}.{}", &f[..2])))?;
    Ok(if neg { -cents } else { cents })
}

/// A payment to the card, which is not a refund.
fn payment(text: &str) -> bool {
    let t = text.to_lowercase();
    ["payment", "autopay", "thank you"].iter().any(|w| t.contains(w))
}

/// Words some banks put before every merchant.
fn merchant(s: &str) -> String {
    let s = s.trim();
    [
        "PURCHASE AUTHORIZED ON ",
        "RECURRING PAYMENT AUTHORIZED ON ",
        "Debit Card Purchase - ",
    ]
    .iter()
    .find_map(|p| s.strip_prefix(p))
    .unwrap_or(s)
    .to_string()
}

/// UTF-8, or what older bank files use instead: UTF-16 with its mark, or one byte for each letter.
pub fn decode(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let wide = |b: fn([u8; 2]) -> u16| String::from_utf16_lossy(&bytes[2..].as_chunks().0.iter().map(|x| b(*x)).collect::<Vec<_>>());
    match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        // Windows-1252 has curly quotes and dashes where Latin-1 has nothing.
        _ => bytes
            .iter()
            .map(|b| match b {
                0x91 | 0x92 => '\u{2019}',
                0x93 | 0x94 => '\u{201d}',
                0x96 | 0x97 => '\u{2013}',
                b => *b as char,
            })
            .collect(),
    }
}

pub fn read(text: &str) -> Result<File, String> {
    let text = text.trim_start_matches('\u{feff}');
    if text.contains("<STMTTRN>") || text.contains("<OFX>") {
        return ofx(text);
    }
    if text.trim().is_empty() {
        return Err("The file is empty.".into());
    }
    let rows = cells(text)?;
    // Some banks put a summary above the column names.
    let found = rows.iter().take(12).enumerate().find_map(|(i, r)| layout(r).map(|l| (i + 1, l)));
    let (skip, l) = match found {
        Some(x) => x,
        None if rows.first().is_some_and(|r| wells_fargo(r)) => (
            0,
            Layout {
                format: "Wells Fargo",
                card: false,
                date: 0,
                name: 4,
                amount: Amount::Signed(1, false),
                category: None,
                kind: None,
            },
        ),
        None => {
            return Err(
                "The file's columns were not recognized. It needs column names for the date, the description and the amount, or use the bank's QFX or OFX download."
                    .into(),
            )
        }
    };
    let mut f = File {
        format: l.format,
        purchases: vec![],
        left_out: 0,
    };
    for (i, r) in rows.iter().enumerate().skip(skip) {
        let at = |k: usize| r.get(k).map(|s| s.trim()).unwrap_or("");
        let line = |e: String| format!("Row {}: {e}", i + 1);
        let out = match l.amount {
            Amount::Signed(a, spent_is_plus) => (!at(a).is_empty()).then(|| signed(at(a)).map(|c| if spent_is_plus { c } else { -c })),
            Amount::Two(o, _) if !at(o).is_empty() => Some(signed(at(o)).map(i64::abs)),
            Amount::Two(_, c) => (!at(c).is_empty()).then(|| signed(at(c)).map(|c| -c.abs())),
            Amount::Typed(a, t) => (!at(a).is_empty()).then(|| {
                let c = signed(at(a))?.abs();
                match at(t).to_lowercase().as_str() {
                    "debit" => Ok(c),
                    "credit" => Ok(-c),
                    x => Err(format!("\"{x}\" is not Debit or Credit.")),
                }
            }),
        };
        // A row such as "Beginning balance" has no amount.
        let Some(out) = out else { continue };
        let cents = out.map_err(line)?;
        let paid = payment(at(l.name)) || l.kind.is_some_and(|k| payment(at(k)));
        f.add(
            Purchase {
                date: date(at(l.date)).ok_or_else(|| line(format!("\"{}\" is not a date.", at(l.date))))?,
                merchant: merchant(at(l.name)),
                category: l.category.map(at).unwrap_or("").to_string(),
                cents,
                seen: None,
            },
            l.card && !paid,
        );
    }
    Ok(f)
}

impl File {
    fn add(&mut self, p: Purchase, refunds: bool) {
        if p.cents > 0 || (p.cents < 0 && refunds) {
            self.purchases.push(p);
        } else {
            self.left_out += 1;
        }
    }
}

/// OFX, QFX and QBO: older files leave out the closing tags, so a value ends at the next tag or line.
fn ofx(text: &str) -> Result<File, String> {
    let card = text.contains("<CREDITCARDMSGSRSV1>");
    let mut f = File {
        format: if card { "a card's OFX file" } else { "a bank's OFX file" },
        purchases: vec![],
        left_out: 0,
    };
    for (i, block) in text.split("<STMTTRN>").skip(1).enumerate() {
        let block = block.split("</STMTTRN>").next().unwrap_or(block);
        let tag = |n: &str| {
            let v = block.split_once(&format!("<{n}>"))?.1;
            let v = v.split(['<', '\r', '\n']).next()?.trim();
            let v = v.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
            (!v.is_empty()).then_some(v)
        };
        let bad = |what: &str| format!("Transaction {}: the {what} is missing or not readable.", i + 1);
        let day = tag("DTPOSTED")
            .and_then(|d| NaiveDate::parse_from_str(d.get(..8)?, "%Y%m%d").ok())
            .ok_or_else(|| bad("date"))?;
        let cents = -tag("TRNAMT").and_then(|a| signed(&a).ok()).ok_or_else(|| bad("amount"))?;
        let name = tag("NAME").or_else(|| tag("MEMO")).unwrap_or_default();
        let paid = payment(&name) || tag("TRNTYPE").is_some_and(|t| payment(&t));
        f.add(
            Purchase {
                date: day,
                merchant: merchant(&name),
                category: String::new(),
                cents,
                seen: None,
            },
            card && !paid,
        );
    }
    Ok(f)
}

/// A name that is probably money moved between a person's own accounts, not money spent.
pub fn looks_like_transfer(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "transfer to",
        "transfer from",
        "online transfer",
        "payment to",
        "e-payment",
        "epay",
        "autopay",
        "crd pmt",
        "card pmt",
        "mobile pmt",
        "credit card",
        "card payment",
        "card bill",
    ]
    .iter()
    .any(|w| n.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up rows in each bank's layout: one 12.50 purchase at SHOP, money in, and on cards a 3.00 refund.
    #[test]
    fn every_bank_layout_gives_the_same_purchase() {
        let bank = [
            ("Chase checking or savings", "Details,Posting Date,Description,Amount,Type,Balance,Check or Slip #\nDEBIT,10/02/2026,SHOP,-12.50,DEBIT_CARD,87.50,,\nCREDIT,10/03/2026,PAY,100.00,ACH_CREDIT,187.50,,\n"),
            ("Bank of America checking or savings", "Description,,Summary Amt.\nBeginning balance as of 10/01/2026,,\"1,000.00\"\n\nDate,Description,Amount,Running Bal.\n10/01/2026,Beginning balance as of 10/01/2026,,\"1,000.00\"\n10/02/2026,\"SHOP\",\"-12.50\",\"987.50\"\n10/03/2026,\"PAY\",\"1,000.00\",\"1,987.50\"\n"),
            ("Wells Fargo", "\"10/02/2026\",\"-12.50\",\"*\",\"\",\"PURCHASE AUTHORIZED ON SHOP\"\n\"10/03/2026\",\"100.00\",\"*\",\"\",\"PAY\"\n"),
            ("Capital One checking or savings", "Account Number,Transaction Description,Transaction Date,Transaction Type,Transaction Amount,Balance\n1234,Debit Card Purchase - SHOP,10/02/26,Debit,12.50,987.50\n1234,PAY,10/03/26,Credit,100.00,1087.50\n"),
            ("Discover checking or savings", "Transaction Date,Transaction Description,Transaction Type,Debit,Credit,Balance\n10/02/2026,SHOP,Debit,$12.50,,$87.50\n10/03/2026,PAY,Credit,,$100.00,$187.50\n"),
        ];
        let card = [
            ("Chase card", "Transaction Date,Post Date,Description,Category,Type,Amount,Memo\n10/02/2026,10/03/2026,SHOP,,Sale,-12.50,\n10/04/2026,10/05/2026,SHOP,,Return,3.00,\n10/05/2026,10/05/2026,Payment Thank You-Mobile,,Payment,50.00,\n"),
            ("Bank of America card", "Posted Date,Reference Number,Payee,Address,Amount\n10/02/2026,123,\"SHOP\",\"TOWN\",-12.50\n10/04/2026,124,\"SHOP\",\"TOWN\",3.00\n10/05/2026,125,\"PAYMENT - THANK YOU\",\"\",50.00\n"),
            ("Capital One card", "Transaction Date,Posted Date,Card No.,Description,Category,Debit,Credit\n2026-10-02,2026-10-03,1234,SHOP,,12.50,\n2026-10-04,2026-10-05,1234,SHOP,,,3.00\n2026-10-05,2026-10-05,1234,CAPITAL ONE MOBILE PYMT,Payment/Credit,,50.00\n"),
            ("Discover card", "Trans. Date,Post Date,Description,Amount,Category\n10/02/2026,10/03/2026,SHOP,12.50,\n10/04/2026,10/04/2026,SHOP,-3.00,\n10/05/2026,10/05/2026,INTERNET PAYMENT,-50.00,Payments and Credits\n"),
            ("a card's OFX file", "<OFX><CREDITCARDMSGSRSV1><BANKTRANLIST>\n<STMTTRN><TRNTYPE>DEBIT\n<DTPOSTED>20261002120000[0:GMT]\n<TRNAMT>-12.50\n<NAME>SHOP\n</STMTTRN>\n<STMTTRN><TRNTYPE>CREDIT<DTPOSTED>20261004<TRNAMT>3.00<NAME>SHOP</NAME></STMTTRN><STMTTRN><TRNTYPE>PAYMENT<DTPOSTED>20261005<TRNAMT>50<NAME>X</STMTTRN></OFX>"),
        ];
        let got = |t: &str| {
            let f = read(t).unwrap_or_else(|e| panic!("{e}: {t}"));
            let rows: Vec<_> = f
                .purchases
                .iter()
                .map(|p| (p.date.to_string(), p.merchant.clone(), p.cents))
                .collect();
            (f.format, rows, f.left_out)
        };
        let buy = ("2026-10-02".to_string(), "SHOP".to_string(), 1_250);
        let refund = ("2026-10-04".to_string(), "SHOP".to_string(), -300);
        for (name, text) in bank {
            assert_eq!(got(text), (name, vec![buy.clone()], 1));
            assert_eq!(got(&text.replace('\n', "\r\n")), (name, vec![buy.clone()], 1), "Windows line ends");
        }
        for (name, text) in card {
            assert_eq!(got(text), (name, vec![buy.clone(), refund.clone()], 1));
        }
    }

    #[test]
    fn amounts_under_a_dollar_and_with_long_decimals_are_read() {
        for (text, cents) in [
            ("-.50", -50),
            (".5", 50),
            ("$.05", 5),
            ("-12.5000", -1250),
            ("(1,234.500)", -123_450),
        ] {
            assert_eq!(signed(text), Ok(cents), "{text}");
        }
        for text in [".", "-", "", "1.005", "1.2.3", "12.50\u{e9}0"] {
            assert!(signed(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_shop_with_an_accent_keeps_its_name_in_every_encoding() {
        let text = "Date,Description,Amount\n10/02/2026,Caf\u{e9} \u{201d}Luna\u{201d},-4.25\n";
        let one: Vec<u8> = text.chars().map(|c| if c == '\u{201d}' { 0x94 } else { c as u8 }).collect();
        let two = |b: fn(u16) -> [u8; 2]| {
            "\u{feff}"
                .encode_utf16()
                .chain(text.encode_utf16())
                .flat_map(b)
                .collect::<Vec<u8>>()
        };
        for bytes in [text.as_bytes().to_vec(), one, two(u16::to_le_bytes), two(u16::to_be_bytes)] {
            assert_eq!(
                read(&decode(&bytes)).unwrap().purchases[0].merchant,
                "Caf\u{e9} \u{201d}Luna\u{201d}"
            );
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_says_where() {
        for (text, why) in [
            ("a,b\n1,2", "not recognized"),
            ("Date,Description,Amount\nsoon,SHOP,-1", "Row 2"),
            ("Date,Description,Amount\n10/02/2026,SHOP,abc", "Row 2"),
            (
                "Transaction Description,Transaction Date,Transaction Type,Transaction Amount\nSHOP,10/02/26,Sideways,1",
                "sideways",
            ),
            ("<OFX><STMTTRN><DTPOSTED>2026<TRNAMT>-1<NAME>X</STMTTRN>", "Transaction 1: the date"),
        ] {
            assert!(read(text).unwrap_err().contains(why), "{text}");
        }
    }
}
