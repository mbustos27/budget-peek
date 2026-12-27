//! The budget file and the sums made from it. Money is integer cents everywhere.

use crate::season::{self, Season, SeasonView};
use crate::spend::{SpendView, Spending};
use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Budget {
    pub pay: Pay,
    pub balances_as_of: Option<NaiveDate>,
    pub balances: Vec<Balance>,
    pub lines: Vec<Line>,
    pub payoff: Option<Payoff>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<Season>,
}

impl Budget {
    /// The spending categories that a line already pays for.
    pub fn covered(&self) -> Vec<&str> {
        self.lines.iter().map(|l| l.category.as_str()).filter(|c| !c.is_empty()).collect()
    }

    /// What a week plans on before its check is known: the usual check in season mode, or the average.
    fn weekly(&self) -> i64 {
        self.season.as_ref().map_or(self.pay.weekly_cents, |s| s.usual_cents)
    }
}

/// Average weekly pay, and the paychecks it was read from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pay {
    pub weekly_cents: i64,
    pub history: Vec<Paycheck>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paycheck {
    pub date: NaiveDate,
    pub cents: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Cash,
    /// A credit card: the balance is what is owed.
    Card,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub cents: i64,
    /// The day it was read. `balances_as_of` when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// The amount is known.
    Set,
    /// Set aside with no bill behind it.
    Planned,
    Estimate,
    /// May not be charged; the window also shows the week without it.
    Pending,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    /// The amount of one payment.
    pub cents: i64,
    /// Months between payments (1 = monthly).
    #[serde(default = "one")]
    pub every: u32,
    /// Any one due date; later ones are counted from it.
    #[serde(default)]
    pub due: Option<NaiveDate>,
    pub status: Status,
    /// The spending category this line already pays for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default)]
    pub note: String,
}

fn one() -> u32 {
    1
}

/// Ties a line's payments to a card balance and the date its promo rate ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Payoff {
    pub line: String,
    pub balance: String,
    pub ends: NaiveDate,
    /// True until the end date is read off a statement.
    #[serde(default)]
    pub ends_estimate: bool,
}

#[derive(Debug, Serialize)]
pub struct View {
    pub today: NaiveDate,
    pub weekly_pay_cents: i64,
    pub monthly_pay_cents: i64,
    pub monthly_total_cents: i64,
    pub left_month_cents: i64,
    pub left_week_cents: i64,
    /// The same week with every pending line at zero; None when no line is pending.
    pub left_week_without_pending_cents: Option<i64>,
    pub pending: Vec<String>,
    pub lines: Vec<LineView>,
    pub upcoming: Vec<Due>,
    pub payoff: Option<PayoffView>,
    pub balances: Vec<Balance>,
    pub balances_as_of: Option<NaiveDate>,
    pub paychecks: Vec<Paycheck>,
    pub spending: Option<SpendView>,
    pub week: Option<Week>,
    pub payday: Option<Payday>,
    pub season: Option<SeasonView>,
    /// What other people owe, in one total.
    pub owed_cents: i64,
}

/// What the first cash balance holds against the dated bills before the next paycheck.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Payday {
    /// Day the next paycheck is expected. On or before today when it is not in the data yet.
    pub date: NaiveDate,
    pub balance_name: String,
    pub balance_cents: i64,
    /// The day that balance was read.
    pub read: NaiveDate,
    pub bills: Vec<Due>,
    pub left_cents: i64,
    /// Bills that are charged on a day the budget does not know. Not part of `left_cents`.
    pub undated: Vec<Undated>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Undated {
    pub line: String,
    pub cents: i64,
}

/// The spending week that holds today.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Week {
    /// The paycheck this week runs on, or None when the average stands in for it.
    pub paycheck: Option<Paycheck>,
    pub pay_cents: i64,
    /// The parts of the pay that come from the pot: up to the usual check, and the week's share.
    pub topup_cents: i64,
    pub share_cents: i64,
    /// Pay minus the week's share of the bills, before any spending.
    pub left_cents: i64,
    /// The same for the week after, and whether its paycheck is known yet.
    pub next_left_cents: i64,
    pub next_known: bool,
}

#[derive(Debug, Serialize)]
pub struct LineView {
    #[serde(flatten)]
    pub line: Line,
    pub monthly_cents: i64,
    pub next: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Due {
    pub line: String,
    pub date: NaiveDate,
    pub cents: i64,
}

#[derive(Debug, Serialize)]
pub struct PayoffView {
    pub line: String,
    pub balance_name: String,
    pub balance_cents: i64,
    pub ends: NaiveDate,
    pub ends_estimate: bool,
    pub payments: Vec<Paycheck>,
    /// What the listed payments leave owed on the end date.
    pub left_at_end_cents: i64,
}

/// Rounded integer division for amounts of either sign.
fn div(n: i64, d: i64) -> i64 {
    (2 * n + d * n.signum()) / (2 * d)
}

pub(crate) fn week_from_month(cents: i64) -> i64 {
    div(cents * 12, 52)
}

/// The nth date after `start`, counted from `start` so the 31st never drifts to the 28th.
fn step(start: NaiveDate, every: u32, n: u32) -> Option<NaiveDate> {
    start.checked_add_months(Months::new(every.checked_mul(n)?))
}

/// Due dates from `today` on, earliest first.
fn dates(line: &Line, today: NaiveDate) -> impl Iterator<Item = NaiveDate> + '_ {
    let every = line.every.max(1);
    line.due
        .into_iter()
        .flat_map(move |d| (0..2400).map_while(move |n| step(d, every, n)))
        .skip_while(move |d| *d < today)
}

pub const UPCOMING_DAYS: i64 = 90;
const MAX_PAYMENTS: usize = 60;

/// The whole page: the budget, and what was spent.
pub fn page(b: &Budget, s: &Spending, today: NaiveDate) -> View {
    let v = view(b, today);
    let mut spending = s.view(today, &b.covered());
    if let Some(x) = &mut spending {
        let checks: Vec<_> = b.pay.history.iter().map(|p| (p.date, p.cents)).collect();
        x.paid = crate::months::paid(&s.paid, &checks, today);
    }
    let sp = s;
    let week = spending.as_ref().map(|s| {
        let plan = |from: NaiveDate| {
            let check = week_check(&v.paychecks, from);
            let plain = check.as_ref().map_or(b.weekly(), |p| p.cents);
            let parts = season::plan(b, sp, &v, check.as_ref()).unwrap_or((plain, 0, 0));
            (check, parts)
        };
        let bills = week_from_month(v.monthly_total_cents);
        let (paycheck, (pay, topup_cents, share_cents)) = plan(s.periods[0].from);
        let (mut next, (mut next_pay, ..)) = plan(s.periods[0].from + chrono::Duration::days(7));
        // The pot takes its part of a check on the day it is dated. Until then the week is the usual one.
        if b.season.is_some() && next.as_ref().is_some_and(|c| c.date > today) {
            (next, next_pay) = (None, b.weekly());
        }
        Week {
            paycheck,
            pay_cents: pay,
            topup_cents,
            share_cents,
            left_cents: pay - bills,
            next_left_cents: next_pay - bills,
            next_known: next.is_some(),
        }
    });
    let payday = spending.as_ref().and_then(|_| payday(b, &v));
    let season = season::view(b, s, &v);
    View {
        season,
        spending,
        week,
        payday,
        ..v
    }
}

/// The day most of the last five checks came on.
fn usual_day<'a>(checks: impl DoubleEndedIterator<Item = &'a Paycheck>) -> Option<chrono::Weekday> {
    let days: Vec<_> = checks.rev().take(5).map(|p| p.date.weekday()).collect();
    days.iter().rev().max_by_key(|d| days.iter().filter(|x| x == d).count()).copied()
}

/// The payday after a check. Counted from 4 days after it, so one that came a few days early or late does
/// not move the next.
fn payday_after(date: NaiveDate, usual: chrono::Weekday) -> Option<NaiveDate> {
    date.iter_days().skip(4).find(|d| d.weekday() == usual)
}

/// The days for pay that came at once for several weeks: the day it came, then one payday for each week after.
pub(crate) fn pay_dates(history: &[Paycheck], date: NaiveDate, weeks: usize) -> Vec<NaiveDate> {
    let usual = usual_day(history.iter().filter(|p| p.date < date)).unwrap_or(date.weekday());
    std::iter::successors(Some(date), |d| payday_after(*d, usual)).take(weeks).collect()
}

/// None unless pay is weekly and still arriving.
fn payday(b: &Budget, v: &View) -> Option<Payday> {
    let checks = &v.paychecks;
    let [.., before, last] = checks.as_slice() else { return None };
    if (last.date - before.date).num_days() > 10 || (v.today - last.date).num_days() > 14 {
        return None;
    }
    let date = payday_after(last.date, usual_day(checks.iter())?)?;
    let cash = b.balances.iter().find(|x| x.kind == Kind::Cash)?;
    // Bills dated after the balance was read, so one that already came out is not taken off twice.
    let read = cash.as_of.or(b.balances_as_of)?;
    let from = read.succ_opt()?;
    let since = view(b, from);
    let bills: Vec<Due> = since.upcoming.into_iter().filter(|d| d.date < date).collect();
    Some(Payday {
        date,
        balance_name: cash.name.clone(),
        balance_cents: cash.cents,
        read,
        left_cents: cash.cents - bills.iter().map(|d| d.cents).sum::<i64>(),
        bills,
        undated: b
            .lines
            .iter()
            .filter(|l| l.due.is_none() && l.cents > 0 && matches!(l.status, Status::Set | Status::Estimate))
            .map(|l| Undated {
                line: l.name.clone(),
                cents: l.cents,
            })
            .collect(),
    })
}

/// The check for the week starting on `from`: the first one in it. When a holiday brings a check early,
/// so the week before holds two, the second one is this week's. Only for weekly pay: a check that
/// comes more than 10 days after the last one covers more than a week.
pub(crate) fn week_check(checks: &[Paycheck], from: NaiveDate) -> Option<Paycheck> {
    let week = chrono::Duration::days(7);
    let within = |a: NaiveDate| move |p: &&Paycheck| p.date >= a && p.date < a + week;
    let early = checks.iter().filter(within(from - week)).skip(1);
    let found = early.last().or_else(|| checks.iter().find(within(from)))?;
    let last = checks.iter().rfind(|p| p.date < found.date)?;
    ((found.date - last.date).num_days() <= 10).then(|| found.clone())
}

pub fn view(b: &Budget, today: NaiveDate) -> View {
    let lines: Vec<LineView> = b
        .lines
        .iter()
        .map(|l| LineView {
            monthly_cents: div(l.cents, l.every.max(1) as i64),
            next: dates(l, today).next(),
            line: l.clone(),
        })
        .collect();
    let total: i64 = lines.iter().map(|l| l.monthly_cents).sum();
    let pending: Vec<&LineView> = lines.iter().filter(|l| l.line.status == Status::Pending).collect();
    let pending_total: i64 = pending.iter().map(|l| l.monthly_cents).sum();
    let monthly_pay = div(b.weekly() * 52, 12);
    let payoff = b.payoff.as_ref().and_then(|p| payoff_view(b, p, today));

    let mut upcoming: Vec<Due> = b
        .lines
        .iter()
        .filter(|l| !payoff.as_ref().is_some_and(|p| p.line == l.name))
        .flat_map(|l| {
            dates(l, today)
                .take_while(|d| (*d - today).num_days() <= UPCOMING_DAYS)
                .map(|date| Due {
                    line: l.name.clone(),
                    date,
                    cents: l.cents,
                })
        })
        .collect();
    if let Some(p) = &payoff {
        upcoming.extend(
            p.payments
                .iter()
                .filter(|x| (x.date - today).num_days() <= UPCOMING_DAYS)
                .map(|x| Due {
                    line: p.line.clone(),
                    date: x.date,
                    cents: x.cents,
                }),
        );
    }
    upcoming.sort_by_key(|d| d.date);

    let mut paychecks = b.pay.history.clone();
    paychecks.sort_by_key(|p| p.date);

    View {
        today,
        weekly_pay_cents: b.weekly(),
        monthly_pay_cents: monthly_pay,
        monthly_total_cents: total,
        left_month_cents: monthly_pay - total,
        left_week_cents: b.weekly() - week_from_month(total),
        left_week_without_pending_cents: (!pending.is_empty()).then(|| b.weekly() - week_from_month(total - pending_total)),
        pending: pending.iter().map(|l| l.line.name.clone()).collect(),
        upcoming,
        payoff,
        balances: b.balances.clone(),
        balances_as_of: b.balances_as_of,
        paychecks,
        spending: None,
        week: None,
        payday: None,
        season: None,
        owed_cents: 0,
        lines,
    }
}

fn payoff_view(b: &Budget, p: &Payoff, today: NaiveDate) -> Option<PayoffView> {
    let line = b.lines.iter().find(|l| l.id == p.line)?;
    let bal = b.balances.iter().find(|x| x.id == p.balance)?;
    let mut owed = bal.cents.max(0);
    let mut left_at_end = owed;
    let mut payments = Vec::new();
    if line.cents > 0 {
        for date in dates(line, today).take(MAX_PAYMENTS) {
            if owed == 0 {
                break;
            }
            let cents = line.cents.min(owed);
            owed -= cents;
            if date <= p.ends {
                left_at_end = owed;
            }
            payments.push(Paycheck { date, cents });
        }
    }
    Some(PayoffView {
        line: line.name.clone(),
        balance_name: bal.name.clone(),
        balance_cents: bal.cents,
        ends: p.ends,
        ends_estimate: p.ends_estimate,
        payments,
        left_at_end_cents: left_at_end,
    })
}

/// "$1,234.50", "1234.5", "1234" or ".50" to cents.
pub fn parse_money(s: &str) -> Result<i64, String> {
    let bad = || format!("\"{s}\" is not an amount. Examples: 45, 612.40, $1,040.00");
    let t: String = s.trim().chars().filter(|c| *c != '$' && *c != ',').collect();
    let (whole, frac) = t.split_once('.').unwrap_or((&t, ""));
    let digits = |x: &str| x.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && frac.is_empty()) || whole.len() > 10 || !digits(whole) || frac.len() > 2 || !digits(frac) {
        return Err(bad());
    }
    let cents: i64 = format!("{frac:0<2}").parse().map_err(|_| bad())?;
    Ok(format!("0{whole}").parse::<i64>().map_err(|_| bad())? * 100 + cents)
}

/// Cents to "$1,234.50"; whole dollars drop the ".00".
pub fn money(cents: i64) -> String {
    let (d, c) = (cents.unsigned_abs() / 100, cents.unsigned_abs() % 100);
    let raw = d.to_string();
    let mut s = String::new();
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && (raw.len() - i) % 3 == 0 {
            s.push(',');
        }
        s.push(ch);
    }
    let sign = if cents < 0 { "-" } else { "" };
    if c == 0 {
        format!("{sign}${s}")
    } else {
        format!("{sign}${s}.{c:02}")
    }
}

/// A made-up budget for `peek init`.
pub fn sample(today: NaiveDate) -> Budget {
    let ago = |w: i64| today - chrono::Duration::weeks(w);
    let ahead = |d: i64| Some(today + chrono::Duration::days(d));
    let line = |id: &str, name: &str, icon: &str, cents, every, due, status| Line {
        id: id.into(),
        name: name.into(),
        icon: icon.into(),
        cents,
        every,
        due,
        status,
        category: if id == "phone" { "Phone".into() } else { String::new() },
        note: String::new(),
    };
    Budget {
        pay: Pay {
            weekly_cents: 80_000,
            history: (0..5)
                .rev()
                .map(|w| Paycheck {
                    date: ago(w),
                    cents: 76_000 + w * 2_000,
                })
                .collect(),
        },
        balances_as_of: Some(today),
        balances: vec![
            Balance {
                id: "checking".into(),
                name: "Checking".into(),
                kind: Kind::Cash,
                cents: 64_000,
                as_of: None,
            },
            Balance {
                id: "card".into(),
                name: "Card".into(),
                kind: Kind::Card,
                cents: 90_000,
                as_of: None,
            },
        ],
        lines: vec![
            line("phone", "Phone", "\u{1F4F1}", 5_000, 1, ahead(12), Status::Set),
            line("insurance", "Insurance", "\u{2602}\u{FE0F}", 30_000, 3, ahead(40), Status::Set),
            line("card", "Card payoff", "\u{1F4B3}", 20_000, 1, ahead(7), Status::Planned),
            line("loan", "Student loan", "\u{1F393}", 15_000, 1, None, Status::Pending),
        ],
        season: None,
        payoff: Some(Payoff {
            line: "card".into(),
            balance: "card".into(),
            ends: today + chrono::Duration::days(200),
            ends_estimate: true,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn line(id: &str, cents: i64, every: u32, due: Option<&str>, status: Status) -> Line {
        Line {
            id: id.into(),
            name: id.into(),
            icon: String::new(),
            cents,
            every,
            due: due.map(d),
            status,
            category: String::new(),
            note: String::new(),
        }
    }

    fn budget() -> Budget {
        Budget {
            pay: Pay {
                weekly_cents: 100_000,
                history: vec![],
            },
            balances: vec![Balance {
                id: "visa".into(),
                name: "Visa".into(),
                kind: Kind::Card,
                cents: 100_001,
                as_of: None,
            }],
            lines: vec![
                line("ins", 30_000, 3, Some("2026-11-08"), Status::Set),
                line("payoff", 40_000, 1, Some("2027-01-10"), Status::Planned),
                line("loan", 26_000, 1, None, Status::Pending),
            ],
            payoff: Some(Payoff {
                line: "payoff".into(),
                balance: "visa".into(),
                ends: d("2027-02-15"),
                ends_estimate: true,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn weekly_left_over_with_and_without_pending() {
        let v = view(&budget(), d("2026-12-23"));
        assert_eq!(v.monthly_total_cents, 10_000 + 40_000 + 26_000);
        assert_eq!(v.left_week_cents, 100_000 - 17_538);
        assert_eq!(v.left_week_without_pending_cents, Some(100_000 - 11_538));
        assert_eq!(v.pending, ["loan"]);
    }

    #[test]
    fn a_week_runs_on_its_own_paycheck() {
        let checks = |v: &[(&str, i64)]| -> Vec<Paycheck> { v.iter().map(|(a, c)| Paycheck { date: d(a), cents: *c }).collect() };
        let got = |v: &[(&str, i64)], from: &str| week_check(&checks(v), d(from)).map(|p| p.cents);
        let usual = [("2026-12-04", 1), ("2026-12-11", 2), ("2026-12-18", 3)];
        assert_eq!(got(&usual, "2026-12-18"), Some(3));
        assert_eq!(got(&usual, "2026-12-25"), None, "not paid yet: the average is used");
        // Paid on the Thursday before a holiday Friday.
        let early = [("2026-12-11", 2), ("2026-12-18", 3), ("2026-12-24", 4)];
        assert_eq!(got(&early, "2026-12-18"), Some(3));
        assert_eq!(got(&early, "2026-12-25"), Some(4));
        assert_eq!(got(&[("2026-12-04", 1), ("2026-12-18", 3)], "2026-12-18"), None, "every two weeks");
        assert_eq!(
            got(&[("2026-12-18", 3)], "2026-12-18"),
            None,
            "one check says nothing about how often"
        );
    }

    #[test]
    fn payday_takes_off_only_the_bills_between_the_balance_and_the_next_check() {
        let mut b = budget();
        b.balances.push(Balance {
            id: "chk".into(),
            name: "Checking".into(),
            kind: Kind::Cash,
            cents: 50_000,
            as_of: None,
        });
        b.lines.push(line("subs", 5_000, 1, None, Status::Estimate));
        let got = |b: &Budget, checks: &[&str], as_of: &str, today: &str| {
            let mut b = b.clone();
            b.balances_as_of = Some(d(as_of));
            b.pay.history = checks.iter().map(|x| Paycheck { date: d(x), cents: 1 }).collect();
            payday(&b, &view(&b, d(today))).map(|p| (p.date.to_string(), p.bills.len(), p.left_cents))
        };
        let jan = ["2027-01-01", "2027-01-08"];
        let hit = |date: &str, n, left| Some((date.to_string(), n, left));
        assert_eq!(got(&b, &jan, "2027-01-08", "2027-01-09"), hit("2027-01-15", 1, 10_000));
        // Not refreshed since the bill's day: it is still taken off.
        assert_eq!(got(&b, &jan, "2027-01-09", "2027-01-12"), hit("2027-01-15", 1, 10_000));
        assert_eq!(got(&b, &jan, "2027-01-10", "2027-01-12"), hit("2027-01-15", 0, 50_000));
        // Payday, and the check is not in the data yet.
        assert_eq!(got(&b, &jan, "2027-01-14", "2027-01-15"), hit("2027-01-15", 0, 50_000));
        // The check came a day early: the next one is a week later.
        let early = ["2027-01-01", "2027-01-08", "2027-01-14"];
        assert_eq!(got(&b, &early, "2027-01-14", "2027-01-14"), hit("2027-01-22", 0, 50_000));
        assert_eq!(
            got(&b, &["2026-12-25", "2027-01-08"], "2027-01-08", "2027-01-09"),
            None,
            "every two weeks"
        );
        assert_eq!(got(&b, &jan, "2027-01-20", "2027-01-25"), None, "pay stopped");
        // A check that came on Monday instead of Friday.
        let late = ["2026-12-25", "2027-01-01", "2027-01-11"];
        assert_eq!(got(&b, &late, "2027-01-11", "2027-01-12"), hit("2027-01-15", 0, 50_000));
    }

    #[test]
    fn pay_for_two_weeks_at_once_moves_the_next_paycheck_a_week_on() {
        // Fridays, then two weeks of pay on a Wednesday.
        let mut b = budget();
        b.pay.history = ["2027-03-05", "2027-03-12", "2027-03-19"]
            .iter()
            .map(|x| Paycheck { date: d(x), cents: 80_000 })
            .collect();
        let days = pay_dates(&b.pay.history, d("2027-03-24"), 2);
        assert_eq!(days, [d("2027-03-24"), d("2027-04-02")]);
        b.pay
            .history
            .extend(days.iter().zip([99_000, 79_025]).map(|(x, cents)| Paycheck { date: *x, cents }));
        b.balances.push(Balance {
            id: "chk".into(),
            name: "Checking".into(),
            kind: Kind::Cash,
            cents: 50_000,
            as_of: Some(d("2027-03-25")),
        });
        b.balances_as_of = Some(d("2027-03-21"));
        let p = payday(&b, &view(&b, d("2027-03-25"))).unwrap();
        assert_eq!((p.date, p.read), (d("2027-04-09"), d("2027-03-25")));
        let week = |x: &str| week_check(&b.pay.history, d(x)).map(|p| p.cents);
        assert_eq!(
            [week("2027-03-19"), week("2027-03-26"), week("2027-04-02")],
            [Some(80_000), Some(99_000), Some(79_025)]
        );
    }

    #[test]
    fn payoff_ends_with_a_smaller_payment_and_says_what_is_left_at_the_end_date() {
        let p = view(&budget(), d("2026-12-23")).payoff.unwrap();
        let got: Vec<_> = p.payments.iter().map(|x| (x.date.to_string(), x.cents)).collect();
        assert_eq!(
            got,
            [
                ("2027-01-10".into(), 40_000),
                ("2027-02-10".into(), 40_000),
                ("2027-03-10".into(), 20_001)
            ]
        );
        assert_eq!(p.left_at_end_cents, 20_001);
    }

    #[test]
    fn upcoming_rolls_past_dates_forward_and_uses_the_payoff_amounts() {
        let v = view(&budget(), d("2026-12-23"));
        let got: Vec<_> = v.upcoming.iter().map(|x| (x.line.as_str(), x.date.to_string(), x.cents)).collect();
        assert_eq!(
            got,
            [
                ("payoff", "2027-01-10".to_string(), 40_000),
                ("ins", "2027-02-08".to_string(), 30_000),
                ("payoff", "2027-02-10".to_string(), 40_000),
                ("payoff", "2027-03-10".to_string(), 20_001),
            ]
        );
        assert_eq!(
            view(&budget(), d("2027-02-08")).lines[0].next,
            Some(d("2027-02-08")),
            "due today counts"
        );
    }

    #[test]
    fn month_ends_do_not_drift() {
        let l = line("x", 1, 1, Some("2027-01-31"), Status::Set);
        let got: Vec<_> = dates(&l, d("2027-01-01")).take(3).map(|x| x.to_string()).collect();
        assert_eq!(got, ["2027-01-31", "2027-02-28", "2027-03-31"]);
    }

    #[test]
    fn no_pay_and_no_lines_is_zero_not_a_crash() {
        let v = view(&Budget::default(), d("2026-12-23"));
        assert_eq!(
            (v.left_week_cents, v.left_month_cents, v.left_week_without_pending_cents),
            (0, 0, None)
        );
    }

    #[test]
    fn money_reads_and_prints() {
        for (s, c) in [("45", 4_500), ("612.40", 61_240), ("$1,040.00", 104_000), ("0.5", 50)] {
            assert_eq!(parse_money(s), Ok(c), "{s}");
        }
        for s in ["", "-5", "1.234", "abc", "1.-5", "."] {
            assert!(parse_money(s).is_err(), "{s}");
        }
        assert_eq!(
            (money(104_000), money(-1_234_567), money(5)),
            ("$1,040".into(), "-$12,345.67".into(), "$0.05".into())
        );
    }
}
