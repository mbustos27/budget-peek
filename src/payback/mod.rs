//! Who owes you, who paid you back, and which payments still need sorting: `peek payback`, with its own page and
//! its own data folder, ~/.payback.

mod import;
mod model;
mod store;
pub mod ui;

use chrono::NaiveDate;
use clap::Subcommand;
use model::{dollars, Action, Ledger, Sort};
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum Cmd {
    /// Open the window
    Ui {
        #[arg(long, default_value_t = ui::PORT)]
        port: u16,
        /// Do not open the browser
        #[arg(long)]
        no_open: bool,
    },
    /// The same numbers as text
    Show,
    /// What needs doing, without amounts, for a launcher to show
    Today {
        #[arg(long)]
        json: bool,
    },
    /// Someone owes you: peek payback owe Sam 40 "concert ticket"
    Owe {
        who: String,
        amount: String,
        what: String,
        /// The day you paid for it (today when left out)
        #[arg(long)]
        date: Option<NaiveDate>,
    },
    /// Sort a payment as a payback, toward something owed or on its own
    Back {
        payment: u32,
        #[arg(long)]
        toward: Option<u32>,
    },
    /// Sort a payment as not a payback
    Not { payment: u32 },
    /// Something owed was paid in cash or another way (all of it when the amount is left out)
    Paid { owed: u32, amount: Option<String> },
    /// Stop counting something owed
    WriteOff { owed: u32 },
    /// Add payments read from emails (docs/PAYBACK-SCAN.md has the format)
    Ingest { file: PathBuf },
    /// Confirm payments with a bank CSV
    Bank {
        file: PathBuf,
        /// Skip rows before this day
        #[arg(long)]
        since: Option<NaiveDate>,
    },
    /// Load recent purchases from a bank CSV, to pick from in the window
    Purchases { file: PathBuf },
    /// Put the version before the last change back
    Undo,
}

/// Loads, changes and saves. Nothing is saved when the change fails.
fn change<T>(dir: &Path, f: impl FnOnce(&mut Ledger) -> Result<T, String>) -> Result<T, String> {
    let _held = store::lock(dir)?;
    let mut l = store::load(dir)?;
    let out = f(&mut l)?;
    store::save(dir, &l)?;
    Ok(out)
}

fn show(l: &Ledger, today: NaiveDate) {
    let v = l.page(today);
    println!("Owed to you: {}", dollars(v["open_cents"].as_i64().unwrap_or(0)));
    for o in l.owed.iter().filter(|o| l.open(o) > 0) {
        println!("  #{}  {}  {}  {}  since {}", o.id, o.who, dollars(l.open(o)), o.what, o.date);
    }
    let mut waiting = l.payments.iter().filter(|p| p.sort == Sort::Unsorted).peekable();
    if waiting.peek().is_some() {
        println!("Payments to sort:");
    }
    for p in waiting {
        println!("  #{}  {}  {}  {}  {}", p.id, p.date, p.from, dollars(p.cents), p.memo);
    }
    println!(
        "Paid back since {}: {}",
        v["since"].as_str().unwrap_or(""),
        dollars(v["back_cents"].as_i64().unwrap_or(0))
    );
}

/// "3 payments to sort", or None when there are none.
fn to_sort(l: &Ledger) -> Option<String> {
    match l.payments.iter().filter(|p| p.sort == Sort::Unsorted).count() {
        0 => None,
        1 => Some("1 payment to sort".into()),
        n => Some(format!("{n} payments to sort")),
    }
}

/// "3 payments to sort" for `peek today`. None when there is nothing, also before the first use.
pub fn waiting() -> Result<Option<String>, String> {
    Ok(to_sort(&store::load(&store::data_dir())?))
}

pub fn run(cmd: Cmd) -> Result<i32, String> {
    let (dir, today) = (store::data_dir(), chrono::Local::now().date_naive());
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{} could not be read: {e}", p.display()));
    let action = match cmd {
        Cmd::Ui { port, no_open } => return ui::serve(port, !no_open).map(|_| 0),
        Cmd::Show => {
            show(&store::load(&dir)?, today);
            return Ok(0);
        }
        Cmd::Today { json } => {
            let row = to_sort(&store::load(&dir)?);
            if json {
                let rows: Vec<_> = row.iter().map(|t| serde_json::json!({ "text": t })).collect();
                println!("{}", serde_json::Value::from(rows));
            } else {
                println!("{}", row.unwrap_or("Nothing to sort.".into()));
            }
            return Ok(0);
        }
        Cmd::Undo => {
            println!("{}", store::undo(&dir)?);
            return Ok(0);
        }
        Cmd::Ingest { file } => {
            let c = store::read(&dir.join("config.json"))?.unwrap_or_default();
            return report(change(&dir, |l| import::email(l, &read(&file)?, &c, today))?);
        }
        Cmd::Bank { file, since } => {
            let r = change(&dir, |l| import::bank(l, &read(&file)?, since))?;
            checked(&store::load(&dir)?);
            return report(r);
        }
        Cmd::Purchases { file } => {
            let (list, refused) = import::purchases(&read(&file)?, today)?;
            store::save_purchases(&dir, &list)?;
            println!("{} purchases to pick from.", list.len());
            refused.iter().for_each(|x| println!("  {x}"));
            return Ok(if refused.is_empty() { 0 } else { 3 });
        }
        Cmd::Owe { who, amount, what, date } => Action::Owe { who, amount, what, date },
        Cmd::Back { payment, toward } => Action::Payback { payment, owed: toward },
        Cmd::Not { payment } => Action::Other { payment },
        Cmd::Paid { owed, amount } => Action::Paid { owed, amount },
        Cmd::WriteOff { owed } => Action::WriteOff { owed },
    };
    println!("{}", change(&dir, |l| l.act(action, today))?);
    Ok(0)
}

/// Names every payment the bank should have by now and does not.
fn checked(l: &Ledger) {
    let missing: Vec<_> = l.missing().collect();
    if missing.is_empty() {
        println!("No payment is missing from the bank.");
    }
    for p in missing {
        println!("Not in the bank: #{}  {}  {}  {}", p.id, p.date, p.from, dollars(p.cents));
    }
}

/// Exit code 3 means some rows were refused.
fn report(r: import::Report) -> Result<i32, String> {
    println!(
        "{} added, {} already known or matched, {} refused.",
        r.added,
        r.known,
        r.refused.len()
    );
    r.refused.iter().for_each(|x| println!("  {x}"));
    Ok(if r.refused.is_empty() { 0 } else { 3 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_counts_only_payments_that_wait() {
        let pay = |sort: &str| serde_json::json!({ "id": 1, "from": "Sam", "cents": 4000, "date": "2026-12-01", "service": "Zelle", "sort": sort });
        let ledger = |sorts: &[&str]| -> Ledger {
            serde_json::from_value(
                serde_json::json!({ "last_id": 9, "owed": [], "payments": sorts.iter().map(|s| pay(s)).collect::<Vec<_>>() }),
            )
            .unwrap()
        };
        assert_eq!(to_sort(&ledger(&["payback", "other"])), None);
        assert_eq!(to_sort(&ledger(&["unsorted", "other"])).as_deref(), Some("1 payment to sort"));
        assert_eq!(to_sort(&ledger(&["unsorted", "unsorted"])).as_deref(), Some("2 payments to sort"));
    }
}
