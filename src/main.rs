//! peek: a budget window, and the commands that keep its numbers current.

mod autostart;
mod bank;
mod guess;
mod list;
mod model;
mod months;
mod moves;
mod payback;
mod prices;
mod push;
mod seal;
mod season;
mod sort;
mod spend;
mod store;
mod stores;
mod trip;
mod ui;

use chrono::NaiveDate;
use clap::{Args, Parser, Subcommand};
use model::{money, parse_money, Balance, Budget, Kind, Line, Paycheck, Payoff, Status};

#[derive(Parser)]
#[command(
    name = "peek",
    version,
    about = "A window on a monthly budget, and the commands that keep its numbers current.",
    after_help = "Data folder: BUDGET_PEEK_HOME, or .budget-peek in your home folder. Amounts look like 45, 612.40 or $1,040.00; dates like 2027-03-08."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

/// The page from the saved files.
fn shopping(dir: &std::path::Path, to: Option<ListCmd>) -> Result<String, String> {
    let all = list::load(dir)?;
    let change = |what: &str, f: &dyn Fn(&mut list::Item)| {
        let mut x = list::find(&all, what)?;
        f(&mut x);
        list::put(dir, vec![x], list::now())
    };
    match to {
        None => {}
        Some(ListCmd::Add { names, price }) => names.iter().try_for_each(|n| list::add(dir, n, price))?,
        Some(ListCmd::Check { item }) => change(&item, &|x| x.done = true)?,
        Some(ListCmd::Uncheck { item }) => change(&item, &|x| x.done = false)?,
        Some(ListCmd::Price { item, price }) => change(&item, &|x| x.cents = Some(price).filter(|c| *c != 0))?,
        Some(ListCmd::Remove { item }) => change(&item, &|x| x.gone = true)?,
        Some(ListCmd::Seen {
            item,
            store,
            price,
            size,
            unit,
        }) => {
            let today = chrono::Local::now().date_naive();
            let x = list::find(&all, &item)?;
            let said = match price {
                0 => format!("The price of {} at {store} is off.", x.name),
                _ => format!("{} is {} at {store}.", x.name, money(price)),
            };
            let t = prices::Typed {
                item: x.id,
                store,
                cents: Some(price).filter(|c| *c != 0),
                size,
                unit,
                on: today,
                at: list::now(),
            };
            return prices::put(dir, t, today).map(|()| said);
        }
        Some(ListCmd::Prices { file }) => {
            let n = prices::import(dir, &file, chrono::Local::now().date_naive())?;
            return Ok(format!("Prices loaded for {n} {}.", if n == 1 { "item" } else { "items" }));
        }
        Some(ListCmd::Trip { file, gas, from, mpg, off }) => {
            let today = chrono::Local::now().date_naive();
            if off {
                trip::off(dir)?;
            }
            let old = match &file {
                Some(f) => Some(store::read_json::<trip::Trip>(f)?.ok_or_else(|| format!("{} is not there.", f.display()))?),
                None => trip::load(dir)?,
            };
            let Some(mut t) = old else {
                return Ok("No trip is set. docs/PRICES.md shows the file it needs.".into());
            };
            if let Some(gas) = gas {
                (t.gas, t.gas_on, t.gas_from) = (gas, today, from.unwrap_or_default());
            }
            t.mpg = mpg.unwrap_or(t.mpg);
            trip::save(dir, &t, today)?;
            return Ok(format!(
                "{} places, {} miles per gallon, gas ${:.2} from {}.",
                t.places.len(),
                t.mpg,
                t.gas,
                t.gas_on
            ));
        }
        Some(ListCmd::Clear) => {
            let got = all.iter().filter(|x| x.done).cloned();
            list::put(dir, got.map(|x| list::Item { gone: true, ..x }).collect(), list::now())?
        }
    }
    let now = list::load(dir)?;
    if now.is_empty() {
        return Ok("The shopping list is empty.".into());
    }
    let rows = now.iter().enumerate().map(|(i, x)| {
        let price = x.cents.map(|c| format!("  {}", money(c))).unwrap_or_default();
        format!("{:>3}. [{}] {}{price}", i + 1, if x.done { "x" } else { " " }, x.name)
    });
    Ok(rows.collect::<Vec<_>>().join("\n"))
}

fn page(dir: &std::path::Path, b: &model::Budget, today: chrono::NaiveDate) -> Result<model::View, String> {
    Ok(model::View {
        owed_cents: store::owed(dir)?,
        ..model::page(b, &spend::load(dir)?, today)
    })
}

#[derive(Subcommand)]
enum Cmd {
    /// Open the window at http://127.0.0.1:8793/ (Ctrl+C or Close the budget in its Settings stops it).
    Ui {
        #[arg(long, default_value_t = ui::PORT)]
        port: u16,
        /// Start the window without opening the browser.
        #[arg(long)]
        no_open: bool,
    },
    /// Start the window when you sign in to this computer, or stop doing that.
    Autostart { when: Switch },
    /// Print the budget.
    Show {
        /// Print everything the window gets, as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print the bills due in the next 7 days and how many payments wait to be sorted, without amounts, for a launcher to show.
    Today {
        #[arg(long)]
        json: bool,
    },
    /// Write a made-up sample budget, if there is no budget yet.
    Init,
    /// Add, change or remove a monthly line.
    #[command(subcommand)]
    Line(LineCmd),
    /// Set the average weekly pay, or add and remove paychecks.
    #[command(subcommand)]
    Pay(PayCmd),
    /// Set or remove an account balance.
    #[command(subcommand)]
    Balance(BalanceCmd),
    /// Load purchases and sort merchants into categories.
    #[command(subcommand)]
    Spend(SpendCmd),
    /// Tie a line to a card balance and the date its promo rate ends.
    #[command(subcommand)]
    Payoff(PayoffCmd),
    /// For pay that peaks for part of the year: plan every week on the usual check, and keep the extra in a pot.
    #[command(subcommand)]
    Season(SeasonCmd),
    /// Print the pot, or change what is in it.
    Pot {
        #[command(subcommand)]
        cmd: Option<PotCmd>,
    },
    /// Print what a purchase would leave this week, and in the pot. Changes nothing.
    Try {
        #[arg(value_parser = parse_money)]
        price: i64,
    },
    /// Set the total other people owe you; the window shows it with the balances. 0 takes it off.
    Owed {
        #[arg(value_parser = parse_money)]
        amount: i64,
    },
    /// Who owes you, who paid you back, and which payments still need sorting. Has its own page: peek payback ui.
    #[command(subcommand)]
    Payback(payback::Cmd),
    /// Print the shopping list, or change it.
    List {
        #[command(subcommand)]
        to: Option<ListCmd>,
    },
    /// Let a tap on a purchase in the window move it to another category. Off until turned on.
    Sorting {
        #[arg(value_parser = ["on", "off"])]
        to: String,
        /// On the hosted page instead. Its changes wait there, encrypted, until this computer collects them.
        #[arg(long)]
        phone: bool,
    },
    /// Make the changes a phone sent. tools/moves.mjs runs this.
    #[command(hide = true)]
    Moves { file: std::path::PathBuf },
    /// A phone notification the day before a bill, when a subscription costs more, and when the money will not cover the bills before the next
    /// paycheck. Off until turned on.
    #[command(subcommand)]
    Alerts(AlertsCmd),
    /// Copy the budget into a new dated folder, on another drive for example. Older copies there stay.
    Backup {
        to: std::path::PathBuf,
        /// Another file to copy with it. Can be given more than once.
        #[arg(long = "with", value_name = "FILE")]
        with: Vec<std::path::PathBuf>,
    },
    /// Go back to the version before the last change. A second undo goes forward again.
    Undo,
    /// Print where the budget file is.
    Path,
    /// Write the files for the private hosted copy: the page, and the budget encrypted with your key.
    Seal {
        /// Folder for worker.js and files/.
        #[arg(long, default_value = "hosted")]
        out: std::path::PathBuf,
    },
    /// Print the key that opens the hosted copy. Anyone with this key can read the encrypted budget.
    Key {
        /// Make a new key first. The hosted copy opens with it after the next `peek seal` and upload.
        #[arg(long)]
        new: bool,
    },
}

#[derive(Subcommand)]
enum AlertsCmd {
    /// Turn alerts on. After the next `peek seal` and upload, the hosted page has a "Phone alert" button.
    On,
    /// Turn alerts off and forget every phone.
    Off,
    /// Add a phone, with the address its page shows.
    Add { address: String },
    /// Print whether alerts are on, and for how many phones.
    Show,
    /// Send the alert, if a bill is due by tomorrow or the money falls short, once for each.
    Send {
        /// Send it now, short or not. The phone shows the same words as a real one.
        #[arg(long)]
        test: bool,
    },
    /// Let other programs send alerts to the phones on the list now, or stop them.
    Tools { to: Switch },
    /// Send an alert with another program's words. The phone shows them on its lock screen.
    Tell { title: String, words: String },
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Switch {
    On,
    Off,
}

#[derive(Subcommand)]
enum LineCmd {
    /// Change a line, or add it if the id is new (a new line needs --amount).
    Set {
        id: String,
        #[command(flatten)]
        f: Box<LineFields>,
    },
    Remove {
        id: String,
    },
}

#[derive(Args)]
struct LineFields {
    #[arg(long)]
    name: Option<String>,
    /// One payment, not the monthly share.
    #[arg(long, value_parser = parse_money)]
    amount: Option<i64>,
    /// Months between payments.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=60))]
    every: Option<u32>,
    /// Any one due date, or "none".
    #[arg(long, value_parser = parse_due)]
    due: Option<DueArg>,
    #[arg(long)]
    status: Option<Status>,
    /// The spending category this line pays for, so it is not counted twice. "" clears it.
    #[arg(long)]
    category: Option<String>,
    /// An emoji shown beside the name.
    #[arg(long)]
    icon: Option<String>,
    #[arg(long)]
    note: Option<String>,
}

#[derive(Clone, Copy)]
struct DueArg(Option<NaiveDate>);

fn parse_due(s: &str) -> Result<DueArg, String> {
    if s.eq_ignore_ascii_case("none") {
        return Ok(DueArg(None));
    }
    s.parse()
        .map(|d| DueArg(Some(d)))
        .map_err(|_| "use a date like 2027-03-08, or none".to_string())
}

#[derive(Subcommand)]
enum ListCmd {
    /// Put things on the list. A price goes on each of them.
    Add {
        #[arg(required = true)]
        names: Vec<String>,
        #[arg(long, value_parser = parse_money)]
        price: Option<i64>,
    },
    /// Check an item off, by its number or name. It does not count as spending.
    Check {
        item: String,
    },
    Uncheck {
        item: String,
    },
    /// Set what an item costs. 0 takes the price off.
    Price {
        item: String,
        #[arg(value_parser = parse_money)]
        price: i64,
    },
    Remove {
        item: String,
    },
    /// Remove every checked item.
    Clear,
    /// Keep a price seen in a store today, for the store comparison. 0 takes it off.
    Seen {
        item: String,
        store: String,
        #[arg(value_parser = parse_money)]
        price: i64,
        /// What the price is for, with --unit: 20 for 20 oz.
        #[arg(long, requires = "unit")]
        size: Option<f64>,
        #[arg(long, default_value = "")]
        unit: String,
    },
    /// Load what the items cost at different stores, from a JSON file. docs/PRICES.md shows its shape. No store is asked.
    Prices {
        file: std::path::PathBuf,
    },
    /// Set what a drive to the stores costs, so the page can compare whole trips. docs/PRICES.md shows the file.
    Trip {
        file: Option<std::path::PathBuf>,
        /// A new gas price in dollars per gallon, seen today.
        #[arg(long)]
        gas: Option<f64>,
        /// Where that price is from, such as "average of 12 stations nearby".
        #[arg(long, requires = "gas")]
        from: Option<String>,
        #[arg(long)]
        mpg: Option<f64>,
        /// Take the trip and its start off this computer.
        #[arg(long, conflicts_with_all = ["file", "gas", "mpg"])]
        off: bool,
    },
}

#[derive(Subcommand)]
enum SpendCmd {
    /// Load the files a bank lets you download: CSV from Chase, Bank of America, Wells Fargo, Capital One and
    /// Discover, or OFX, QFX and QBO. Also a CSV with date, merchant, amount and (optional) category columns,
    /// where spent is positive. Give the files of every account together: they replace every purchase from
    /// their first day on.
    Import {
        #[arg(required = true)]
        files: Vec<std::path::PathBuf>,
        /// The last day the files cover. Today if left out.
        #[arg(long)]
        through: Option<NaiveDate>,
    },
    /// Add up whole months from before the purchases that are kept, for "Month by month". Takes the same files as
    /// import, and keeps only what each category came to in each month.
    Months {
        #[arg(required = true)]
        files: Vec<std::path::PathBuf>,
        /// The last day the files cover.
        #[arg(long)]
        through: NaiveDate,
    },
    /// Add up the pay of earlier months, for "Month by month". FILE is a CSV with date, merchant and amount, a line
    /// for each check.
    Paid {
        file: std::path::PathBuf,
        /// The last day the file covers.
        #[arg(long)]
        through: NaiveDate,
    },
    /// Put merchants whose name contains TEXT in CATEGORY. The longest matching text wins.
    Rule {
        text: String,
        category: String,
        /// The name to show.
        #[arg(long = "as")]
        name: Option<String>,
        /// Count the money and never show the merchant.
        #[arg(long)]
        private: bool,
        /// Show the merchant again. Without this, a private rule stays private when it is changed.
        #[arg(long, conflicts_with = "private")]
        public: bool,
        /// Only purchases from this day on.
        #[arg(long)]
        from: Option<NaiveDate>,
        /// Only purchases up to and including this day.
        #[arg(long)]
        to: Option<NaiveDate>,
    },
    /// Never count purchases whose name contains TEXT, such as a card payment or a move to savings.
    Ignore { text: String },
    /// Count them again.
    Unignore { text: String },
    /// Remove a rule.
    Unrule { text: String },
    /// List the rules.
    Rules,
    /// Print the stores without a category, and what the built-in list of store names says about each. Works offline.
    /// `guess-with` adds helpers for the ones the list does not have.
    Guess {
        /// Make a rule for each one the list is clear about. `peek spend undo` takes them back.
        #[arg(long)]
        save: bool,
        /// Print them as JSON, for a program that sorts the rest.
        #[arg(long, conflicts_with = "save")]
        json: bool,
    },
    /// Add helpers to `guess`: a map file for local stores, and a language model that Ollama runs on this computer.
    /// Both are off at first. With nothing after it, prints which ones are on.
    GuessWith {
        /// A file of places from Overture Maps, one JSON object to a line.
        #[arg(long)]
        map: Option<std::path::PathBuf>,
        #[arg(long, conflicts_with = "map")]
        no_map: bool,
        /// The name of a model Ollama already has. It is asked only about stores the list and the map leave open.
        #[arg(long)]
        model: Option<String>,
        #[arg(long, conflicts_with = "model")]
        no_model: bool,
    },
    /// Set the first day of the spending week, such as fri.
    WeekStart { day: chrono::Weekday },
    /// Put one purchase in another category, as a tap in the window does. The store's name as the window shows it.
    Move {
        date: NaiveDate,
        store: String,
        #[arg(value_parser = parse_money)]
        price: i64,
        category: String,
        /// Every purchase from this store, not only this one.
        #[arg(long)]
        always: bool,
    },
    /// Take the last move back.
    Unmove,
    /// Put PART of one purchase in another category. A part of 0 puts it back together.
    Split {
        date: NaiveDate,
        store: String,
        #[arg(value_parser = parse_money)]
        price: i64,
        #[arg(value_parser = parse_money)]
        part: i64,
        #[arg(default_value = "")]
        category: String,
    },
    /// Go back to the purchases and rules before the last change. A second undo goes forward again.
    Undo,
}

#[derive(Subcommand)]
enum SeasonCmd {
    /// Turn season mode on, or change it. The first time needs --usual and --line.
    Set {
        /// The check every week plans on. Anything above it goes into the pot.
        #[arg(long, value_parser = parse_money)]
        usual: Option<i64>,
        /// Two checks in a row above this start the peak, and two in a row that are not end it.
        #[arg(long, value_parser = parse_money)]
        line: Option<i64>,
        /// The last day to spread the pot to, or "none" for the end of the year.
        #[arg(long, value_parser = parse_due)]
        spread_to: Option<DueArg>,
    },
    /// Print whether the peak is on, and what the pot is for.
    Show,
    /// Turn season mode off. Weeks go back to their own paychecks.
    Off,
}

#[derive(Subcommand)]
enum PotCmd {
    /// Set what is in the pot now.
    Set {
        #[arg(value_parser = parse_money)]
        amount: i64,
    },
    Add {
        #[arg(value_parser = parse_money)]
        amount: i64,
    },
    /// Take money out, such as a payment to the card.
    Take {
        #[arg(value_parser = parse_money)]
        amount: i64,
    },
}

const NO_SEASON: &str = "Season mode is off. `peek season set --usual AMOUNT --line AMOUNT` turns it on.";

fn season_change(b: &mut Budget, s: &spend::Spending, cmd: Cmd, today: NaiveDate) -> Result<String, String> {
    let v = model::view(b, today);
    season::settle(b, s, &v);
    let said = match cmd {
        Cmd::Season(SeasonCmd::Set { usual, line, spread_to }) => {
            let old = b.season.take();
            let first = old.is_none();
            let need = "The first time needs --usual and --line.";
            let mut x = match old {
                Some(x) => x,
                None => season::Season {
                    usual_cents: usual.ok_or(need)?,
                    line_cents: line.ok_or(need)?,
                    spread_to: None,
                    start_cents: 0,
                    since: today,
                    after: v.paychecks.last().map(|p| p.date),
                    high_cents: 0,
                    shares: Default::default(),
                    settled: None,
                },
            };
            x.usual_cents = usual.unwrap_or(x.usual_cents);
            x.line_cents = line.unwrap_or(x.line_cents);
            x.spread_to = spread_to.map_or(x.spread_to, |d| d.0);
            if x.usual_cents <= 0 || x.line_cents <= x.usual_cents {
                return Err("The line has to be above the usual check.".into());
            }
            if x.spread_to.is_some_and(|d| d < today) {
                return Err("The day to spread to is in the past.".into());
            }
            b.season = Some(x);
            if first {
                "Season mode is on. The pot starts empty and counts the checks from here; `peek pot set AMOUNT` starts it with more."
            } else {
                "Changed."
            }
            .to_string()
        }
        Cmd::Season(SeasonCmd::Off) => {
            b.season.take().ok_or(NO_SEASON)?;
            "Season mode is off, and the pot is gone from the page. `peek undo` brings both back.".into()
        }
        Cmd::Pot { cmd: Some(cmd) } => {
            let now = season::view(b, s, &v).ok_or(NO_SEASON)?.pot_cents;
            let new = match cmd {
                PotCmd::Set { amount } => amount,
                PotCmd::Add { amount } => now + amount,
                PotCmd::Take { amount } if amount > now => return Err(format!("The pot holds {}.", money(now))),
                PotCmd::Take { amount } => now - amount,
            };
            let x = b.season.as_mut().ok_or(NO_SEASON)?;
            x.start_cents += new - now;
            x.high_cents = if new > now { new } else { x.high_cents };
            "Changed.".into()
        }
        _ => unreachable!("handled in run"),
    };
    Ok(match season::view(b, s, &model::view(b, today)) {
        Some(z) => format!("{said}\n{}", render_season(&z)),
        None => said,
    })
}

fn render_season(z: &season::SeasonView) -> String {
    let mut o = format!(
        "{}\nEvery week plans on {}. Two checks in a row above {} start the peak.\nThe pot: {}\n",
        z.peak_since
            .map_or("Outside the peak.".into(), |d| format!("In the peak, since the {d} paycheck.")),
        money(z.usual_cents),
        money(z.line_cents),
        money(z.pot_cents)
    );
    o += &format!("  {:<28} {:>10}\n", "A month of bills", money(z.bills_cents));
    if let Some(n) = &z.card_name {
        o += &format!("  {n:<28} {:>10}\n", money(z.card_cents));
    }
    o + &format!(
        "  {:<28} {:>10}, {} a week through {}\n",
        "The weeks",
        money(z.spread_cents),
        money(z.weekly_cents),
        z.spread_to
    )
}

fn render_try(v: &model::View, price: i64) -> Result<String, String> {
    let (Some(s), Some(w)) = (&v.spending, &v.week) else {
        return Err("There are no purchases yet, so this week's number is not known.".into());
    };
    let left = w.left_cents - s.periods[0].everyday_cents;
    let whole = |c: i64| money(c.div_euclid(100) * 100);
    let mut o = format!("Left this week: {} now, {} after\n", whole(left), whole(left - price));
    if let Some(z) = &v.season {
        let more = (price - left).max(0) - (-left).max(0);
        o += &format!(
            "The pot: {} now, {} after\n",
            whole(z.pot_cents),
            whole((z.pot_cents - more).max(0))
        );
    }
    Ok(o)
}

#[derive(Subcommand)]
enum PayCmd {
    /// Set the average weekly pay the budget uses.
    Set {
        #[arg(value_parser = parse_money)]
        amount: i64,
    },
    /// Add a paycheck, or change the one on that date.
    Add {
        date: NaiveDate,
        /// One amount. For pay that came at once for several weeks: one for each week, in order.
        #[arg(value_parser = parse_money, required = true)]
        amounts: Vec<i64>,
        /// Weeks that one amount covers. It is split evenly, a check for each week.
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=12), default_value_t = 1)]
        weeks: u8,
    },
    Remove {
        date: NaiveDate,
    },
}

fn parse_signed(s: &str) -> Result<i64, String> {
    s.trim()
        .strip_prefix('-')
        .map_or_else(|| parse_money(s), |x| parse_money(x).map(|c| -c))
}

#[derive(Subcommand)]
enum BalanceCmd {
    /// Change a balance, or add it if the id is new. For a card, the amount is what is owed. An overdrawn
    /// account is below zero, like -12.50.
    Set {
        id: String,
        #[arg(value_parser = parse_signed, allow_hyphen_values = true)]
        amount: i64,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        kind: Option<Kind>,
        /// The day the balances were read. Today if left out.
        #[arg(long)]
        as_of: Option<NaiveDate>,
    },
    Remove {
        id: String,
    },
}

#[derive(Subcommand)]
enum PayoffCmd {
    Set {
        /// Id of the line that pays the card.
        #[arg(long)]
        line: String,
        /// Id of the card balance.
        #[arg(long)]
        balance: String,
        /// The day the promo rate ends.
        #[arg(long)]
        ends: NaiveDate,
        /// The end date was not read off a statement.
        #[arg(long)]
        estimate: bool,
    },
    Remove,
}

fn title(id: &str) -> String {
    let mut c = id.replace(['-', '_'], " ").chars().collect::<Vec<_>>();
    if let Some(f) = c.first_mut() {
        f.make_ascii_uppercase();
    }
    c.into_iter().collect()
}

/// Makes the change and returns the line to print.
fn change(b: &mut Budget, cmd: Cmd, today: NaiveDate) -> Result<String, String> {
    let missing = |what: &str, id: &str| format!("There is no {what} \"{id}\". `peek show` lists the ids.");
    match cmd {
        Cmd::Line(LineCmd::Set { id, f }) => {
            let i = match b.lines.iter().position(|l| l.id == id) {
                Some(i) => i,
                None => {
                    let cents = f.amount.ok_or_else(|| format!("\"{id}\" is a new line, so it needs --amount."))?;
                    b.lines.push(Line {
                        name: title(&id),
                        id,
                        icon: String::new(),
                        cents,
                        every: 1,
                        due: None,
                        status: Status::Set,
                        category: String::new(),
                        note: String::new(),
                    });
                    b.lines.len() - 1
                }
            };
            let l = &mut b.lines[i];
            l.name = f.name.unwrap_or(std::mem::take(&mut l.name));
            l.cents = f.amount.unwrap_or(l.cents);
            l.every = f.every.unwrap_or(l.every);
            l.due = f.due.map_or(l.due, |d| d.0);
            l.status = f.status.unwrap_or(l.status);
            l.icon = f.icon.unwrap_or(std::mem::take(&mut l.icon));
            l.category = f.category.unwrap_or(std::mem::take(&mut l.category));
            l.note = f.note.unwrap_or(std::mem::take(&mut l.note));
            Ok(format!("{}: {} {}", l.name, money(l.cents), every(l.every)))
        }
        Cmd::Line(LineCmd::Remove { id }) => {
            if b.payoff.as_ref().is_some_and(|p| p.line == id) {
                return Err(format!("The payoff uses \"{id}\". Run `peek payoff remove` first."));
            }
            let i = b.lines.iter().position(|l| l.id == id).ok_or_else(|| missing("line", &id))?;
            Ok(format!("Removed {}. `peek undo` brings it back.", b.lines.remove(i).name))
        }
        Cmd::Pay(PayCmd::Set { amount }) => {
            b.pay.weekly_cents = amount;
            Ok(format!("Average weekly pay: {}", money(amount)))
        }
        Cmd::Pay(PayCmd::Add { date, amounts, weeks }) => {
            let said: Vec<_> = checks(b, date, &amounts, weeks)?
                .into_iter()
                .map(|p| {
                    b.pay.history.retain(|x| x.date != p.date);
                    let line = format!("Paycheck {}: {}", p.date, money(p.cents));
                    b.pay.history.push(p);
                    line
                })
                .collect();
            b.pay.history.sort_by_key(|p| p.date);
            Ok(said.join("\n"))
        }
        Cmd::Pay(PayCmd::Remove { date }) => {
            let n = b.pay.history.len();
            b.pay.history.retain(|p| p.date != date);
            if b.pay.history.len() == n {
                return Err(format!("There is no paycheck on {date}."));
            }
            Ok(format!("Removed the {date} paycheck. `peek undo` brings it back."))
        }
        Cmd::Balance(BalanceCmd::Set {
            id,
            amount,
            name,
            kind,
            as_of,
        }) => {
            let i = b.balances.iter().position(|x| x.id == id).unwrap_or_else(|| {
                b.balances.push(Balance {
                    name: title(&id),
                    id,
                    kind: Kind::Cash,
                    cents: 0,
                    as_of: None,
                });
                b.balances.len() - 1
            });
            let x = &mut b.balances[i];
            if amount < 0 && kind.unwrap_or(x.kind) == Kind::Card {
                return Err("What is owed on a card cannot be below zero.".into());
            }
            x.cents = amount;
            x.name = name.unwrap_or(std::mem::take(&mut x.name));
            x.kind = kind.unwrap_or(x.kind);
            let day = as_of.unwrap_or(today);
            x.as_of = Some(day);
            b.balances_as_of = Some(day);
            Ok(format!(
                "{}: {}{} as of {day}",
                x.name,
                money(amount),
                if x.kind == Kind::Card { " owed" } else { "" }
            ))
        }
        Cmd::Balance(BalanceCmd::Remove { id }) => {
            if b.payoff.as_ref().is_some_and(|p| p.balance == id) {
                return Err(format!("The payoff uses \"{id}\". Run `peek payoff remove` first."));
            }
            let i = b.balances.iter().position(|x| x.id == id).ok_or_else(|| missing("balance", &id))?;
            Ok(format!("Removed {}. `peek undo` brings it back.", b.balances.remove(i).name))
        }
        Cmd::Payoff(PayoffCmd::Set {
            line,
            balance,
            ends,
            estimate,
        }) => {
            let l = b.lines.iter().find(|l| l.id == line).ok_or_else(|| missing("line", &line))?;
            if l.due.is_none() {
                return Err(format!(
                    "\"{line}\" has no due date, so its payments have no dates. Add one with `peek line set {line} --due DATE`."
                ));
            }
            b.balances
                .iter()
                .find(|x| x.id == balance)
                .ok_or_else(|| missing("balance", &balance))?;
            b.payoff = Some(Payoff {
                line,
                balance,
                ends,
                ends_estimate: estimate,
            });
            Ok(format!("Promo rate ends {ends}."))
        }
        Cmd::Payoff(PayoffCmd::Remove) => {
            b.payoff.take().ok_or("There is no payoff.")?;
            Ok("Removed the payoff. `peek undo` brings it back.".into())
        }
        _ => unreachable!("handled in run"),
    }
}

/// The checks that one `pay add` stands for.
fn checks(b: &Budget, date: NaiveDate, amounts: &[i64], weeks: u8) -> Result<Vec<Paycheck>, String> {
    let n = i64::from(weeks);
    let each = match amounts {
        [one] => (0..n).map(|i| one / n + i64::from(i < one % n)).collect(),
        _ if weeks > 1 => return Err("--weeks splits one amount. Leave it out when each week has its own.".into()),
        many => many.to_vec(),
    };
    let dates = model::pay_dates(&b.pay.history, date, each.len());
    Ok(dates.into_iter().zip(each).map(|(date, cents)| Paycheck { date, cents }).collect())
}

/// `change`, with the pot kept in step.
fn edit_budget(b: &mut Budget, s: &spend::Spending, cmd: Cmd, today: NaiveDate) -> Result<String, String> {
    if matches!(cmd, Cmd::Line(_)) {
        let v = model::view(b, today);
        season::settle(b, s, &v);
    }
    let added = match cmd {
        // Loading the same check again leaves its week alone.
        Cmd::Pay(PayCmd::Add { date, ref amounts, weeks }) => checks(b, date, amounts, weeks)?
            .into_iter()
            .filter(|p| !b.pay.history.contains(p))
            .map(|p| p.date)
            .collect(),
        _ => vec![],
    };
    let said = change(b, cmd, today)?;
    for date in added {
        let v = model::view(b, today);
        season::share(b, s, &v, date);
    }
    Ok(said)
}

fn every(n: u32) -> String {
    if n == 1 {
        "a month".into()
    } else {
        format!("every {n} months")
    }
}

fn render(b: &Budget, today: NaiveDate) -> String {
    let v = model::view(b, today);
    let whole = |c: i64| money(c.div_euclid(100) * 100);
    let mut o = format!("Left each week: about {}\n", whole(v.left_week_cents));
    if let Some(c) = v.left_week_without_pending_cents {
        o += &format!("Without {}: about {}\n", v.pending.join(", "), whole(c));
    }
    o += &format!(
        "Weekly pay {}, lines {} a month\n\nLines\n",
        money(v.weekly_pay_cents),
        money(v.monthly_total_cents)
    );
    for l in &v.lines {
        let due = l.next.map(|d| format!(", next {d}")).unwrap_or_default();
        let status = format!("{:?}", l.line.status).to_lowercase();
        o += &format!(
            "  {:<12} {:<20} {:>10} {}{due} ({status})\n",
            l.line.id,
            l.line.name,
            money(l.line.cents),
            every(l.line.every)
        );
    }
    o += "\nBalances\n";
    for x in &v.balances {
        o += &format!(
            "  {:<12} {:<20} {:>10}{}{}\n",
            x.id,
            x.name,
            money(x.cents),
            if x.kind == Kind::Card { " owed" } else { "" },
            x.as_of.or(v.balances_as_of).map(|d| format!(", {d}")).unwrap_or_default()
        );
    }
    if let Some(p) = &v.payoff {
        o += &format!("\nPayoff of {}\n", p.balance_name);
        for x in &p.payments {
            o += &format!("  {} {:>10}\n", x.date, money(x.cents));
        }
        o += &format!(
            "  Promo rate ends {}{}. Owed on that day: {}\n",
            p.ends,
            if p.ends_estimate { " (estimate)" } else { "" },
            money(p.left_at_end_cents)
        );
    }
    o
}

fn render_spending(v: &model::View) -> String {
    let mut o = v.season.as_ref().map(|z| format!("\n{}", render_season(z))).unwrap_or_default();
    let Some(s) = &v.spending else { return o };
    if let Some(w) = &v.week {
        let left = w.left_cents - s.periods[0].everyday_cents;
        let from = w
            .paycheck
            .as_ref()
            .map_or("expected pay".into(), |p| format!("the {} paycheck", p.date));
        o += &format!(
            "\nLeft this week: {}, from {from} of {}\n",
            money(left.div_euclid(100) * 100),
            money(w.pay_cents)
        );
    }
    for p in &s.periods {
        o += &format!(
            "\n{} ({} to {}): {}, everyday {}\n",
            p.label,
            p.from,
            p.to,
            money(p.cents),
            money(p.everyday_cents)
        );
        if let Some(b) = &p.before {
            o += &format!("  {} to {}: everyday {}\n", b.from, b.to, money(b.everyday_cents));
        }
        for c in &p.categories {
            o += &format!(
                "  {:<22} {:>10}{}\n",
                c.name,
                money(c.cents),
                if c.covered { "  (bill)" } else { "" }
            );
        }
    }
    o
}

fn count(n: usize) -> String {
    format!("{n} purchase{}", if n == 1 { "" } else { "s" })
}

fn spend_change(dir: &std::path::Path, cmd: SpendCmd, today: NaiveDate) -> Result<String, String> {
    let mut s = spend::load(dir)?;
    let same = |r: &spend::Rule, t: &str| r.text.eq_ignore_ascii_case(t);
    let own = || store::load(dir).map(Option::unwrap_or_default);
    let said = match cmd {
        SpendCmd::Import { files, through } => {
            let (mut all, mut said) = (vec![], String::new());
            for file in &files {
                let bytes = std::fs::read(file).map_err(|e| format!("{} could not be read: {e}", file.display()))?;
                let f = spend::read(&bank::decode(&bytes)).map_err(|e| format!("{}: {e}", file.display()))?;
                if f.format != "date, merchant and amount" {
                    said += &format!(
                        "{}: read as {}. {}, {} deposits or card payments left out.\n",
                        file.display(),
                        f.format,
                        count(f.purchases.len()),
                        f.left_out
                    );
                }
                all.extend(f.purchases);
            }
            let mut moved: Vec<String> = all
                .iter()
                .filter(|p| bank::looks_like_transfer(&p.merchant) && !s.ignored(&p.merchant))
                .map(|p| spend::clean(&p.merchant))
                .collect();
            moved.sort();
            moved.dedup();
            let first = all.iter().map(|p| p.date).min();
            let (n, gone) = s.import(all, through.unwrap_or(today), today)?;
            said += &format!("Loaded {}.", count(n));
            if let (Some(first), 1..) = (first, gone) {
                said += &format!(
                    "\n{} from {first} on {} not in the files and {} removed. `peek spend undo` brings the version before back. \
                     Load the files of all accounts together, and give --through DATE when they end before today.",
                    count(gone),
                    if gone == 1 { "was" } else { "were" },
                    if gone == 1 { "was" } else { "were" }
                );
            }
            if !moved.is_empty() {
                said += "\nThese look like card payments or transfers, and they are counted as spending. `peek spend ignore \"TEXT\"` leaves them out:";
                moved.iter().take(10).for_each(|m| said += &format!("\n  {m}"));
                if moved.len() > 10 {
                    said += &format!("\n  and {} more", moved.len() - 10);
                }
            }
            said
        }
        SpendCmd::Months { files, through } => {
            let mut all = vec![];
            for file in &files {
                let bytes = std::fs::read(file).map_err(|e| format!("{} could not be read: {e}", file.display()))?;
                let f = spend::read(&bank::decode(&bytes)).map_err(|e| format!("{}: {e}", file.display()))?;
                all.extend(f.purchases);
            }
            let taken = months::add(&mut s, all, through);
            months::save(dir, &s.months)?;
            return Ok(match (taken.first(), taken.last()) {
                (Some(a), Some(b)) => format!(
                    "{} added up, {} to {}.",
                    if taken.len() == 1 {
                        "1 month".into()
                    } else {
                        format!("{} months", taken.len())
                    },
                    a.format("%Y-%m"),
                    b.format("%Y-%m")
                ),
                _ => "No whole month in the files that is not here already.".into(),
            });
        }
        SpendCmd::Paid { file, through } => {
            let bytes = std::fs::read(&file).map_err(|e| format!("{} could not be read: {e}", file.display()))?;
            let f = spend::read(&bank::decode(&bytes)).map_err(|e| format!("{}: {e}", file.display()))?;
            let checks: Vec<_> = f.purchases.iter().map(|p| (p.date, p.cents)).collect();
            let n = months::add_paid(&mut s.paid, &checks, through);
            months::save_paid(dir, &s.paid)?;
            return Ok(format!("Pay added up for {n} month{}.", if n == 1 { "" } else { "s" }));
        }
        SpendCmd::Ignore { text } => {
            if text.trim().is_empty() {
                return Err("Ignoring needs a merchant text.".into());
            }
            s.ignore.retain(|t| !t.eq_ignore_ascii_case(&text));
            let n = s
                .purchases
                .iter()
                .filter(|p| p.merchant.to_lowercase().contains(&text.to_lowercase()))
                .count();
            s.ignore.push(text.clone());
            format!("\"{text}\" is not counted: {n} purchases now, and any later ones.")
        }
        SpendCmd::Unignore { text } => {
            let n = s.ignore.len();
            s.ignore.retain(|t| !t.eq_ignore_ascii_case(&text));
            if s.ignore.len() == n {
                return Err(format!("\"{text}\" was not ignored. `peek spend rules` lists what is."));
            }
            format!("\"{text}\" is counted again.")
        }
        SpendCmd::Rule {
            text,
            category,
            name,
            private,
            public,
            from,
            to,
        } => {
            let this = |r: &spend::Rule| same(r, &text) && r.from == from && r.to == to;
            let kept = !private && !public && s.rules.iter().any(|r| this(r) && r.private);
            // A rule that only stays private keeps the name it shows, so a change never brings the merchant back.
            let name = if kept {
                s.rules.iter().find(|r| this(r)).and_then(|r| r.name.clone())
            } else {
                name
            };
            let private = private || kept;
            if text.trim().is_empty() || category.trim().is_empty() {
                return Err("A rule needs a merchant text and a category.".into());
            }
            s.rules.retain(|r| !this(r));
            let said = format!(
                "\"{text}\" goes in {category}{}.",
                if private {
                    format!(", shown as {}", name.as_deref().unwrap_or("Private"))
                } else {
                    String::new()
                }
            );
            s.rules.push(spend::Rule {
                text,
                category,
                name,
                private,
                from,
                to,
            });
            said
        }
        SpendCmd::Unrule { text } => {
            let n = s.rules.len();
            s.rules.retain(|r| !same(r, &text));
            if s.rules.len() == n {
                return Err(format!("There is no rule for \"{text}\". `peek spend rules` lists them."));
            }
            format!("Removed the rule for \"{text}\".")
        }
        SpendCmd::Rules => {
            let line = |r: &spend::Rule| {
                let name = r.name.as_ref().map(|n| format!(" as {n}")).unwrap_or_default();
                let days = [("from", r.from), ("to", r.to)]
                    .iter()
                    .filter_map(|(w, d)| d.map(|d| format!(" {w} {d}")))
                    .collect::<String>();
                format!(
                    "{} -> {}{name}{days}{}",
                    r.text,
                    r.category,
                    if r.private { " (private)" } else { "" }
                )
            };
            let ignored = s.ignore.iter().map(|t| format!("{t} -> not counted"));
            return Ok(s.rules.iter().map(line).chain(ignored).collect::<Vec<_>>().join("\n"));
        }
        SpendCmd::WeekStart { day } => {
            s.week_start = day;
            format!("The spending week starts on {day}.")
        }
        SpendCmd::Guess { save, json } => {
            let budget = store::load(dir)?;
            let lines = budget.as_ref().map(|b| b.covered()).unwrap_or_default();
            let mut new = stores::new(&s, &lines);
            let missing = guess::Helpers::load(dir)?.help(&s, &lines, &mut new);
            if json {
                missing.iter().for_each(|m| eprintln!("{m}"));
                return serde_json::to_string_pretty(&new).map_err(|e| e.to_string());
            }
            if new.is_empty() {
                return Ok("Every store has a category.".into());
            }
            let clear = new.iter().filter(|x| x.category.is_some()).count();
            let rows = new.iter().map(|x| match (&x.category, &x.store) {
                (Some(c), Some(st)) => format!("{}: {} ({c}, from the {})", x.text, st.name, x.by.unwrap_or("list")),
                (_, Some(st)) => format!("{}: {}, which can be {}", x.text, st.name, st.kinds.join(" or ")),
                _ => format!("{}: not known", x.text),
            });
            let said = rows.chain(missing).collect::<Vec<_>>().join("\n");
            if !save || clear == 0 {
                return Ok(said);
            }
            let n = stores::save(&mut s, &new);
            format!("{said}\nSorted {n} of {}. `peek spend undo` takes it back.", new.len())
        }
        SpendCmd::GuessWith {
            map,
            no_map,
            model,
            no_model,
        } => {
            let mut h = guess::Helpers::load(dir)?;
            let was = h.clone();
            if let Some(p) = map {
                let said = |e| format!("{} cannot be read: {e}", p.display());
                std::fs::File::open(&p).map_err(said)?;
                h.map = Some(std::path::absolute(&p).map_err(said)?);
            }
            if model.is_some() {
                h.model = model;
            }
            h.map = h.map.filter(|_| !no_map);
            h.model = h.model.filter(|_| !no_model);
            if h != was {
                h.save(dir)?;
            }
            return Ok(h.say());
        }
        SpendCmd::Move {
            date,
            store,
            price,
            category,
            always,
        } => {
            let said = format!("{store} on {date} is in {category}.");
            let m = sort::Move {
                date,
                name: store,
                cents: price,
                category,
                always,
            };
            return sort::sort(dir, &m, &own()?.covered()).map(|()| said);
        }
        SpendCmd::Unmove => return sort::undo(dir).map(|()| "Took the last move back.".into()),
        SpendCmd::Split {
            date,
            store,
            price,
            part,
            category,
        } => {
            let said = match part {
                0 => format!("{store} on {date} is in one piece."),
                _ => format!("{} of {store} on {date} is in {category}.", money(part)),
            };
            let c = sort::Cut {
                date,
                name: store,
                cents: price,
                part,
                category,
            };
            return sort::split(dir, &c, &own()?.covered()).map(|()| said);
        }
        SpendCmd::Undo => {
            let old = spend::previous(dir)?;
            let private = |s: &spend::Spending| s.rules.iter().filter(|r| r.private).count();
            let has = |s: &spend::Spending| {
                format!(
                    "{}, {} rule{}, {} of them private",
                    count(s.purchases.len()),
                    s.rules.len(),
                    if s.rules.len() == 1 { "" } else { "s" },
                    private(s)
                )
            };
            let said = format!(
                "Went back to the purchases and rules before the last change.\nNow: {}\nWas: {}",
                has(&old),
                has(&s)
            );
            s = old;
            said
        }
    };
    spend::save(dir, &s)?;
    Ok(said)
}

/// The next three bills within a week.
fn due_soon(upcoming: &[model::Due], today: NaiveDate) -> Vec<&model::Due> {
    let soon = |d: &&model::Due| (0..=7).contains(&(d.date - today).num_days());
    upcoming.iter().filter(soon).take(3).collect()
}

fn run(cmd: Cmd) -> Result<(), String> {
    let dir = store::data_dir();
    let today = chrono::Local::now().date_naive();
    let none = "There is no budget yet. `peek pay set 700`, with your weekly pay, starts one. `peek init` writes a made-up one.";
    // Commands that only print, copy or wait for something outside do not hold up the window.
    let reads = matches!(
        cmd,
        Cmd::Ui { .. }
            | Cmd::Autostart { .. }
            | Cmd::Path
            | Cmd::Show { .. }
            | Cmd::Today { .. }
            | Cmd::Try { .. }
            | Cmd::Seal { .. }
            | Cmd::Backup { .. }
            | Cmd::Alerts(_)
            | Cmd::List { to: None }
            | Cmd::Pot { cmd: None }
            | Cmd::Season(SeasonCmd::Show)
            | Cmd::Spend(SpendCmd::Rules | SpendCmd::Guess { save: false, .. })
    );
    let _held = if reads { None } else { Some(store::lock(&dir)?) };
    match cmd {
        Cmd::Ui { port, no_open } => return ui::serve(port, !no_open),
        Cmd::Payback(_) => return Err("payback runs before this".into()),
        Cmd::Autostart { when } => println!("{}", autostart::set(when == Switch::On)?),
        Cmd::Path => println!("{}", store::file(&dir).display()),
        Cmd::Show { json } => {
            let b = store::load(&dir)?.ok_or(none)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&page(&dir, &b, today)?).map_err(|e| e.to_string())?
                );
            } else {
                print!("{}{}", render(&b, today), render_spending(&page(&dir, &b, today)?));
            }
        }
        Cmd::Today { json } => {
            let b = store::load(&dir)?.ok_or(none)?;
            let upcoming = model::view(&b, today).upcoming;
            let bills = due_soon(&upcoming, today);
            // A damaged payback file must not hide the bills.
            let waiting = payback::waiting().unwrap_or_else(|e| Some(format!("Payback: {e}")));
            if json {
                let rows: Vec<_> = bills
                    .iter()
                    .map(|d| serde_json::json!({ "text": format!("Bill: {}", d.line), "due": d.date }))
                    .chain(waiting.map(|w| serde_json::json!({ "text": w })))
                    .collect();
                println!("{}", serde_json::Value::from(rows));
            } else {
                if bills.is_empty() {
                    println!("No bill is due in the next 7 days.");
                }
                bills.iter().for_each(|d| println!("{}  {}", d.date, d.line));
                waiting.iter().for_each(|w| println!("{w}"));
            }
        }
        Cmd::Init => {
            if store::load(&dir)?.is_some() {
                return Err(format!("There is a budget already: {}", store::file(&dir).display()));
            }
            store::save(&dir, &model::sample(today))?;
            if spend::load(&dir)? == spend::Spending::default() {
                spend::save(&dir, &spend::sample(today))?;
            }
            println!("Wrote a sample budget: {}", store::file(&dir).display());
        }
        Cmd::Backup { to, with } => match store::backup(&dir, &to, &with, &chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string())? {
            Some(p) => println!("Copied to {}.", p.display()),
            None => println!("Nothing changed since the newest copy in {}.", to.display()),
        },
        Cmd::Undo => {
            store::undo(&dir)?;
            println!("Went back to the version before the last change.");
        }
        Cmd::Seal { out } => {
            let b = store::load(&dir)?.ok_or(none)?;
            let key = seal::key(&dir, false)?;
            let fail = |e: std::io::Error| format!("{} could not be written: {e}", out.display());
            std::fs::create_dir_all(out.join("files")).map_err(fail)?;
            let s = spend::load(&dir)?;
            let sorts = (moves::enabled(&dir) && s.through.is_some()).then(|| sort::categories(&s, &b.covered()));
            let list = list::load(&dir)?;
            let prices = prices::load(&dir, &list)?;
            let sets = prices::sets(&dir, &list)?;
            let v = serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "sealed_at": chrono::Utc::now().to_rfc3339(), "alert_key": push::public_key(&dir)?, "alert_phones": push::known(&dir)?, "sorts": sorts, "phone": moves::enabled(&dir), "list": list, "prices": prices, "sets": sets, "trip": trip::load(&dir)?.as_ref().map(trip::view), "budget": page(&dir, &b, today)? });
            std::fs::write(out.join("files/budget.sealed.json"), seal::seal(&key, v.to_string().as_bytes())?).map_err(fail)?;
            for (name, body) in seal::files() {
                std::fs::write(out.join(name), body).map_err(fail)?;
            }
            println!(
                "Wrote worker.js and files/ to {}. `peek key` prints the key that opens it.",
                out.display()
            );
        }
        Cmd::Spend(cmd) => println!("{}", spend_change(&dir, cmd, today)?),
        Cmd::Owed { amount } => {
            store::set_owed(&dir, amount)?;
            println!("Owed to you: {}", money(amount));
        }
        Cmd::List { to } => println!("{}", shopping(&dir, to)?),
        Cmd::Sorting { to, phone: false } => {
            sort::enable(&dir, to == "on")?;
            println!("Sorting from the window is {to}.");
        }
        Cmd::Sorting { to, phone: true } => {
            moves::enable(&dir, to == "on")?;
            println!("Sorting from the phone is {to}. The hosted page follows with the next `peek seal` and upload.");
        }
        Cmd::Moves { file } => {
            let ready = push::tools_ready(&dir);
            let mut said = moves::apply(&dir, &file)?;
            // The first one tells the person holding the phone that it works.
            if !ready && push::tools_ready(&dir) {
                said.push(push::tell(&dir, "Alerts", "This phone now gets alerts from your tools.").unwrap_or_else(|e| e));
            }
            println!(
                "{}",
                if said.is_empty() {
                    "No changes from the phone.".into()
                } else {
                    said.join("\n")
                }
            );
        }
        Cmd::Alerts(cmd) => println!(
            "{}",
            match cmd {
                AlertsCmd::On if push::on(&dir)? =>
                    "Alerts are on. After the next `peek seal` and upload, the hosted page has a \"Phone alert\" button.".into(),
                AlertsCmd::On => "Alerts were on already.".into(),
                AlertsCmd::Off if push::off(&dir)? => "Alerts are off, and no phone is on the list.".to_string(),
                AlertsCmd::Off => "Alerts were off already.".into(),
                AlertsCmd::Add { address } if push::add(&dir, &address)? =>
                    "Phone added. `peek alerts send --test` sends it one now.".into(),
                AlertsCmd::Add { .. } => "That phone was added already.".into(),
                AlertsCmd::Tools { to } => push::tools(&dir, to == Switch::On)?,
                AlertsCmd::Tell { title, words } => push::tell(&dir, &title, &words)?,
                AlertsCmd::Show => push::load(&dir)?.map_or(push::OFF.into(), |a| format!("Alerts are on. Phones: {}.", a.phones.len())),
                AlertsCmd::Send { test } => {
                    let b = store::load(&dir)?.ok_or(none)?;
                    let v = page(&dir, &b, today)?;
                    // The last of them, so a second bill on the next day is still news.
                    let due = v
                        .upcoming
                        .iter()
                        .map(|x| x.date)
                        .filter(|d| (0..=1).contains(&(*d - today).num_days()))
                        .max();
                    // An old one is no news: the page has shown it for days.
                    let raise = v
                        .spending
                        .as_ref()
                        .and_then(|s| s.raised())
                        .filter(|d| (today - *d).num_days() <= 7);
                    let short = v.payday.filter(|p| today < p.date && p.left_cents < 0).map(|p| p.date);
                    push::send(&dir, push::News { short, due, raise }, test)?
                }
            }
        ),
        Cmd::Key { new } => println!("{}", seal::key(&dir, new)?),
        Cmd::Season(SeasonCmd::Show) | Cmd::Pot { cmd: None } => {
            let b = store::load(&dir)?.ok_or(none)?;
            let z = page(&dir, &b, today)?.season.ok_or(NO_SEASON)?;
            print!("{}", render_season(&z));
        }
        Cmd::Try { price } => {
            let b = store::load(&dir)?.ok_or(none)?;
            print!("{}", render_try(&page(&dir, &b, today)?, price)?);
        }
        cmd @ (Cmd::Season(_) | Cmd::Pot { .. }) => {
            let mut b = store::load(&dir)?.unwrap_or_default();
            let said = season_change(&mut b, &spend::load(&dir)?, cmd, today)?;
            store::save(&dir, &b)?;
            println!("{}", said.trim_end());
        }
        edit => {
            let mut b = store::load(&dir)?.unwrap_or_default();
            let said = edit_budget(&mut b, &spend::load(&dir)?, edit, today)?;
            store::save(&dir, &b)?;
            println!("{said}");
        }
    }
    Ok(())
}

fn main() {
    let cmd = match Cli::parse().cmd {
        // Its own files, lock and exit codes.
        Cmd::Payback(cmd) => match payback::run(cmd) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        },
        cmd => cmd,
    };
    if let Err(e) = run(cmd) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(b: &mut Budget, line: &str) -> Result<String, String> {
        let args = std::iter::once("peek").chain(line.split(' '));
        change(
            b,
            Cli::try_parse_from(args).map_err(|e| e.to_string())?.cmd,
            "2026-12-23".parse().unwrap(),
        )
    }

    #[test]
    fn a_private_rule_stays_private_until_it_is_made_public() {
        let dir = std::env::temp_dir().join(format!("peek-rule-{}", std::process::id()));
        let rule = |private, public| {
            let cmd = SpendCmd::Rule {
                text: "shop".into(),
                category: "Gifts".into(),
                name: None,
                private,
                public,
                from: None,
                to: None,
            };
            spend_change(&dir, cmd, "2026-12-23".parse().unwrap()).unwrap();
            spend::load(&dir).unwrap().rules[0].private
        };
        assert_eq!([rule(true, false), rule(false, false), rule(false, true)], [true, true, false]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_budget_can_be_built_and_changed_from_the_command_line() {
        let mut b = Budget::default();
        for c in [
            "pay set 1000",
            "pay add 2026-12-18 700",
            "pay add 2026-12-18 950.50",
            "line set car-care --amount 180 --status planned",
            "line set visa-pay --amount 350 --due 2027-01-10",
            "balance set visa 700 --kind card --as-of 2026-12-22",
            "payoff set --line visa-pay --balance visa --ends 2027-07-15 --estimate",
            "line set car-care --name Car --every 2",
        ] {
            go(&mut b, c).unwrap_or_else(|e| panic!("{c}: {e}"));
        }
        assert_eq!(b.pay.history.len(), 1, "the same date is changed, not added twice");
        let car = &b.lines[0];
        assert_eq!(
            (car.name.as_str(), car.cents, car.every, car.status),
            ("Car", 18_000, 2, Status::Planned)
        );
        let text = render(&b, "2026-12-23".parse().unwrap());
        assert!(text.contains("2027-02-10") && text.contains("Owed on that day: $0\n"), "{text}");
        go(&mut b, "line set visa-pay --due none").unwrap();
        assert_eq!(b.lines[1].due, None);
        // Two weeks of pay at once, as one amount and as two.
        let last = |b: &Budget| b.pay.history[1..].iter().map(|p| (p.date.to_string(), p.cents)).collect::<Vec<_>>();
        go(&mut b, "pay add 2026-12-24 1600.01 --weeks 2").unwrap();
        assert_eq!(last(&b), [("2026-12-24".into(), 80_001), ("2027-01-01".into(), 80_000)]);
        go(&mut b, "pay add 2026-12-24 990 790.25").unwrap();
        assert_eq!(last(&b), [("2026-12-24".into(), 99_000), ("2027-01-01".into(), 79_025)]);
    }

    #[test]
    fn today_names_the_next_three_bills_of_the_week() {
        let mut b = Budget::default();
        for (id, due) in [
            ("late", "2027-01-08"),
            ("d", "2027-01-05"),
            ("c", "2027-01-04"),
            ("b", "2027-01-03"),
            ("a", "2026-12-31"),
        ] {
            go(&mut b, &format!("line set {id} --amount 10 --due {due}")).unwrap();
        }
        let names = |day: &str| {
            let day = day.parse().unwrap();
            let v = model::view(&b, day);
            due_soon(&v.upcoming, day)
                .iter()
                .map(|d| d.date.to_string()[8..].to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("2026-12-31"), ["31", "03", "04"], "today counts, and three is the most");
        assert_eq!(names("2027-01-05"), ["05", "08"]);
        assert!(names("2027-01-10").is_empty());
    }

    #[test]
    fn mistakes_are_refused_with_the_reason() {
        let mut b = model::sample("2026-12-23".parse().unwrap());
        let before = b.clone();
        for (c, why) in [
            ("line set new-one", "needs --amount"),
            ("line remove nope", "no line"),
            ("line remove card", "payoff uses"),
            ("balance remove card", "payoff uses"),
            ("payoff set --line loan --balance card --ends 2027-07-15", "no due date"),
            ("pay remove 2020-01-01", "no paycheck"),
            ("line set phone --amount=-5", "not an amount"),
            ("line set phone --every 0", "0"),
            ("pay add 2026-12-23 900 800 --weeks 2", "splits one amount"),
        ] {
            let e = go(&mut b, c).unwrap_err();
            assert!(e.contains(why), "{c}: {e}");
        }
        assert_eq!(b, before);
    }

    #[test]
    fn spend_undo_goes_back_and_forward_and_saving_the_same_keeps_the_version_before() {
        let dir = std::env::temp_dir().join(format!("budget-peek-spend-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let day = "2026-12-23".parse().unwrap();
        let undo = || spend_change(&dir, SpendCmd::Undo, day);
        let ignores = || spend::load(&dir).unwrap().ignore;
        assert!(undo().unwrap_err().contains("no earlier version"));
        for text in ["one", "two", "two"] {
            spend_change(&dir, SpendCmd::Ignore { text: text.into() }, day).unwrap();
        }
        assert_eq!(ignores(), ["one", "two"]);
        undo().unwrap();
        assert_eq!(ignores(), ["one"]);
        undo().unwrap();
        assert_eq!(ignores(), ["one", "two"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
