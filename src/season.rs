//! Season mode, for pay that peaks for part of the year. Every week plans on the usual check. What a check
//! brings above it goes into the pot; smaller checks, and weeks that go over, come out of it. Outside the
//! peak, what the pot holds beyond a month of bills and the card is spread over the weeks that are left.
//! The pot is a sum on paper: nothing here moves money.

use crate::model::{week_check, week_from_month, Budget, Paycheck, View};
use crate::spend::Spending;
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Season {
    /// The check every week plans on.
    pub usual_cents: i64,
    /// Two checks in a row above this start the peak; two in a row that are not end it.
    pub line_cents: i64,
    /// The last day to spread the pot to. The end of the year when left out or past.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread_to: Option<NaiveDate>,
    /// The pot as it was counted on `since`. Only checks after `after` have been added since.
    pub start_cents: i64,
    pub since: NaiveDate,
    #[serde(default)]
    pub after: Option<NaiveDate>,
    /// The most the pot has held.
    #[serde(default)]
    pub high_cents: i64,
    /// What the pot gave each check's week. Kept, so a week's number stays the same all week.
    #[serde(default)]
    pub shares: BTreeMap<NaiveDate, i64>,
    /// The last check counted in `start_cents`, and what its week plans on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled: Option<Paycheck>,
}

#[derive(Debug, Serialize)]
pub struct SeasonView {
    pub usual_cents: i64,
    pub line_cents: i64,
    /// The first check of the peak, while it lasts.
    pub peak_since: Option<NaiveDate>,
    pub pot_cents: i64,
    pub high_cents: i64,
    /// The last check that put money in, and how much.
    pub added: Option<Paycheck>,
    /// What the pot is for, in order. They add up to the pot.
    pub bills_cents: i64,
    pub card_name: Option<String>,
    pub card_cents: i64,
    pub spread_cents: i64,
    /// The spread part, for each week through `spread_to`.
    pub weekly_cents: i64,
    pub spread_to: NaiveDate,
}

/// One counted check: what it did to the pot, and what its week plans on.
struct Entry {
    date: NaiveDate,
    added: i64,
    plan: i64,
}

struct Walk {
    pot: i64,
    high: i64,
    entries: Vec<Entry>,
    /// What the pot gave the running week for going over.
    over_now: i64,
}

/// What the week that runs on `check` plans on: (pay, the part from the pot to reach the usual check, the share).
pub fn plan(b: &Budget, s: &Spending, v: &View, check: Option<&Paycheck>) -> Option<(i64, i64, i64)> {
    let se = b.season.as_ref()?;
    let Some(c) = check else { return Some((se.usual_cents, 0, 0)) };
    let share = se.shares.get(&c.date).copied().unwrap_or(0);
    let w = walk(b, se, s, v);
    let settled = se.settled.as_ref().filter(|p| p.date == c.date).map(|p| p.cents);
    // A check from before season mode was set keeps its own amount: none of it is in the pot.
    let base = w
        .entries
        .iter()
        .find(|e| e.date == c.date)
        .map(|e| e.plan)
        .or(settled)
        .unwrap_or(c.cents);
    Some((base + share, (base - c.cents).max(0), share))
}

fn walk(b: &Budget, se: &Season, s: &Spending, v: &View) -> Walk {
    let week = v.today.week(s.week_start).first_day();
    let covered = b.covered();
    let mut entries: Vec<Entry> = vec![];
    let (mut pot, mut high, mut over_now) = (se.start_cents, se.high_cents.max(se.start_cents), 0);
    let mut checks = v
        .paychecks
        .iter()
        .filter(|p| se.after.is_none_or(|a| p.date > a) && p.date <= v.today)
        .peekable();
    let bills = week_from_month(v.monthly_total_cents);
    let mut from = se.since.week(s.week_start).first_day();
    while from <= week {
        let to = from + Duration::days(6);
        while let Some(c) = checks.next_if(|c| c.date <= to) {
            let extra = c.cents - se.usual_cents;
            let change = extra.max(-pot);
            pot += change;
            high = high.max(pot);
            pot -= se.shares.get(&c.date).copied().unwrap_or(0).min(pot);
            entries.push(Entry {
                date: c.date,
                added: change,
                plan: if extra > 0 { se.usual_cents } else { c.cents - change },
            });
        }
        // A week that goes over its number takes the rest from the pot.
        let pay = week_check(&v.paychecks, from).map_or(se.usual_cents, |c| {
            let e = entries.iter().find(|e| e.date == c.date).map(|e| e.plan);
            let settled = se.settled.as_ref().filter(|p| p.date == c.date).map(|p| p.cents);
            e.or(settled).unwrap_or(c.cents) + se.shares.get(&c.date).copied().unwrap_or(0)
        });
        over_now = (s.everyday(from, to, &covered) - (pay - bills)).clamp(0, pot);
        pot -= over_now;
        from += Duration::days(7);
    }
    Walk {
        pot,
        high,
        entries,
        over_now,
    }
}

/// The first check of the peak that is still running.
fn peak(checks: &[Paycheck], line: i64) -> Option<NaiveDate> {
    let mut since = None;
    for w in checks.windows(2) {
        match (w[0].cents > line, w[1].cents > line) {
            (true, true) if since.is_none() => since = Some(w[0].date),
            (false, false) => since = None,
            _ => {}
        }
    }
    since
}

fn spread_to(se: &Season, today: NaiveDate) -> NaiveDate {
    let end = NaiveDate::from_ymd_opt(today.year(), 12, 31).expect("a real date");
    se.spread_to.filter(|d| *d >= today).unwrap_or(end)
}

/// The pot split in order: a month of bills, the card, and the rest.
fn split(b: &Budget, v: &View, pot: i64) -> (i64, i64, i64) {
    let bills = pot.min(v.monthly_total_cents);
    let owed = v.payoff.as_ref().map_or(0, |p| p.balance_cents.max(0));
    let card = if b.payoff.is_some() { (pot - bills).min(owed) } else { 0 };
    (bills, card, pot - bills - card)
}

/// Whole dollars for each week from `day` through `to`.
fn weekly(spread: i64, day: NaiveDate, to: NaiveDate) -> i64 {
    let weeks = ((to - day).num_days() / 7 + 1).max(1);
    spread / weeks / 100 * 100
}

pub fn view(b: &Budget, s: &Spending, v: &View) -> Option<SeasonView> {
    let se = b.season.as_ref()?;
    let w = walk(b, se, s, v);
    let (bills_cents, card_cents, spread_cents) = split(b, v, w.pot);
    let to = spread_to(se, v.today);
    Some(SeasonView {
        usual_cents: se.usual_cents,
        line_cents: se.line_cents,
        peak_since: peak(&v.paychecks, se.line_cents),
        pot_cents: w.pot,
        high_cents: w.high,
        added: w.entries.iter().rfind(|e| e.added > 0).map(|e| Paycheck {
            date: e.date,
            cents: e.added,
        }),
        bills_cents,
        card_name: v.payoff.as_ref().map(|p| p.balance_name.clone()),
        card_cents,
        spread_cents,
        weekly_cents: weekly(spread_cents, v.today, to),
        spread_to: to,
    })
}

/// Counts the pot up to today and starts from there, so a later change to the usual check, the bills or the
/// pot leaves past weeks alone.
pub fn settle(b: &mut Budget, s: &Spending, v: &View) {
    let Some(se) = &b.season else { return };
    let w = walk(b, se, s, v);
    let last = v.paychecks.iter().rfind(|p| p.date <= v.today).cloned();
    let plan = last
        .as_ref()
        .and_then(|c| w.entries.iter().find(|e| e.date == c.date))
        .map(|e| Paycheck {
            date: e.date,
            cents: e.plan,
        });
    let se = b.season.as_mut().expect("checked above");
    // The running week is counted again from its first day, so what the pot gave it goes back in.
    se.start_cents = w.pot + w.over_now;
    se.high_cents = w.high;
    se.since = v.today;
    se.after = last.map(|c| c.date).max(se.after);
    se.settled = plan.or(se.settled.take());
}

/// Sets what the pot gives the week of a check that was just added. Nothing in the peak.
pub fn share(b: &mut Budget, s: &Spending, v: &View, date: NaiveDate) {
    let Some(se) = &mut b.season else { return };
    if v.paychecks.last().is_none_or(|p| p.date != date) || se.after.is_some_and(|a| date <= a) {
        return;
    }
    se.shares.remove(&date);
    let se = b.season.as_ref().expect("checked above");
    if peak(&v.paychecks, se.line_cents).is_some() {
        return;
    }
    let (_, _, spread) = split(b, v, walk(b, se, s, v).pot);
    let give = weekly(spread, date, spread_to(se, date));
    if give > 0 {
        b.season.as_mut().expect("checked above").shares.insert(date, give);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{page, view as budget_view, Balance, Kind, Line, Payoff, Status};
    use crate::spend::Purchase;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    /// $520 of bills a month is $120 a week; weeks start on Friday.
    fn start(pot: i64) -> (Budget, Spending) {
        let b = Budget {
            season: Some(Season {
                usual_cents: 80_000,
                line_cents: 115_000,
                spread_to: None,
                start_cents: pot,
                since: d("2027-02-05"),
                after: Some(d("2027-01-29")),
                high_cents: 0,
                shares: BTreeMap::new(),
                settled: None,
            }),
            pay: crate::model::Pay {
                weekly_cents: 78_000,
                history: vec![Paycheck {
                    date: d("2027-01-29"),
                    cents: 80_000,
                }],
            },
            lines: vec![Line {
                id: "rent".into(),
                name: "Rent".into(),
                icon: String::new(),
                cents: 52_000,
                every: 1,
                due: None,
                status: Status::Set,
                category: String::new(),
                note: String::new(),
            }],
            ..Budget::default()
        };
        let s = Spending {
            week_start: chrono::Weekday::Fri,
            through: Some(d("2027-12-31")),
            purchases: vec![buy("2027-01-01", 100)],
            ..Spending::default()
        };
        (b, s)
    }

    fn buy(date: &str, cents: i64) -> Purchase {
        Purchase {
            date: d(date),
            merchant: "SHOP".into(),
            category: String::new(),
            cents,
            seen: None,
        }
    }

    /// Adds a check the way `peek pay add` does, on its own day.
    fn check(b: &mut Budget, s: &Spending, date: &str, cents: i64) {
        b.pay.history.push(Paycheck { date: d(date), cents });
        let v = budget_view(b, d(date));
        share(b, s, &v, d(date));
    }

    /// (in the peak, pot, left this week) in whole dollars.
    fn at(b: &Budget, s: &Spending, date: &str) -> (bool, i64, i64) {
        let p = page(b, s, d(date));
        let (z, w) = (p.season.unwrap(), p.week.unwrap());
        assert_eq!(z.bills_cents + z.card_cents + z.spread_cents, z.pot_cents);
        (z.peak_since.is_some(), z.pot_cents / 100, w.left_cents / 100)
    }

    #[test]
    fn big_checks_fill_the_pot_and_two_in_a_row_start_the_peak() {
        let (mut b, s) = start(0);
        check(&mut b, &s, "2027-02-05", 125_000);
        assert_eq!(at(&b, &s, "2027-02-06"), (false, 450, 680), "one large check is not a peak");
        check(&mut b, &s, "2027-02-12", 80_000);
        assert_eq!(at(&b, &s, "2027-02-13"), (false, 450, 680));
        check(&mut b, &s, "2027-02-19", 125_000);
        // $380 beyond the bills gives $8 a week, until the next large check starts the peak.
        assert_eq!(at(&b, &s, "2027-02-20"), (false, 892, 688));
        check(&mut b, &s, "2027-02-26", 135_000);
        assert_eq!(at(&b, &s, "2027-02-27"), (true, 1_442, 680), "the week stays on the usual check");
        assert_eq!(page(&b, &s, d("2027-02-27")).season.unwrap().peak_since, Some(d("2027-02-19")));
        check(&mut b, &s, "2027-03-05", 75_000);
        assert_eq!(
            at(&b, &s, "2027-03-06"),
            (true, 1_392, 680),
            "a smaller check draws, and one does not end the peak"
        );
        check(&mut b, &s, "2027-03-12", 80_000);
        // Ended: $1,392 less $520 of bills is $872, over 43 weeks through December.
        assert_eq!(at(&b, &s, "2027-03-13"), (false, 1_372, 700));
        assert_eq!(at(&b, &s, "2027-03-18"), (false, 1_372, 700), "the same all week");
    }

    #[test]
    fn the_next_week_is_told_as_it_will_be() {
        let (mut b, s) = start(0);
        check(&mut b, &s, "2027-02-05", 80_000);
        b.pay.history.push(Paycheck {
            date: d("2027-02-12"),
            cents: 125_000,
        });
        let next = |b: &Budget, day: &str| {
            let w = page(b, &s, d(day)).week.unwrap();
            (w.next_left_cents / 100, w.next_known)
        };
        assert_eq!(next(&b, "2027-02-11"), (680, false), "the pot keeps the extra");
        assert_eq!(at(&b, &s, "2027-02-12").2, 680, "and the day after agrees");
        assert_eq!(next(&b, "2027-02-12"), (680, false), "no check for the week after");
        b.season = None;
        assert_eq!(next(&b, "2027-02-11"), (1_130, true));
        assert_eq!(page(&b, &s, d("2027-02-12")).week.unwrap().left_cents, 113_000);
    }

    #[test]
    fn pay_for_two_weeks_at_once_is_two_checks_and_not_a_peak() {
        let (mut b, s) = start(0);
        // $1,675 on the second Wednesday, for two weeks.
        check(&mut b, &s, "2027-02-05", 80_000);
        b.pay.history.push(Paycheck {
            date: d("2027-02-10"),
            cents: 83_750,
        });
        b.pay.history.push(Paycheck {
            date: d("2027-02-19"),
            cents: 83_750,
        });
        assert_eq!(at(&b, &s, "2027-02-10"), (false, 37, 680));
        assert_eq!(at(&b, &s, "2027-02-13"), (false, 37, 680));
        assert_eq!(at(&b, &s, "2027-02-20"), (false, 75, 680));
    }

    #[test]
    fn an_empty_pot_cannot_fill_a_small_check() {
        let (mut b, s) = start(2_000);
        check(&mut b, &s, "2027-02-05", 75_000);
        assert_eq!(at(&b, &s, "2027-02-06"), (false, 0, 650));
    }

    #[test]
    fn a_week_that_goes_over_takes_the_rest_from_the_pot() {
        let (mut b, mut s) = start(50_000);
        check(&mut b, &s, "2027-02-05", 80_000);
        s.purchases.push(buy("2027-02-06", 68_000));
        assert_eq!(at(&b, &s, "2027-02-06").1, 500);
        s.purchases.push(buy("2027-02-07", 10_000));
        assert_eq!(at(&b, &s, "2027-02-07").1, 400);
        check(&mut b, &s, "2027-02-12", 80_000);
        assert_eq!(at(&b, &s, "2027-02-13").1, 400, "taken once");
    }

    #[test]
    fn settling_changes_no_number_and_later_changes_leave_the_past_alone() {
        let (mut b, mut s) = start(50_000);
        check(&mut b, &s, "2027-02-05", 125_000);
        s.purchases.push(buy("2027-02-07", 73_000));
        let today = d("2027-02-08");
        let was = at(&b, &s, "2027-02-08");
        // $950, less $8 for the week, less the $42 that $730 of spending is over $688.
        assert_eq!(was, (false, 900, 688));
        for _ in 0..2 {
            let v = budget_view(&b, today);
            settle(&mut b, &s, &v);
            assert_eq!(at(&b, &s, "2027-02-08"), was);
        }
        // More spending in the same week still comes out.
        s.purchases.push(buy("2027-02-09", 10_000));
        assert_eq!(at(&b, &s, "2027-02-09").1, 800);
        check(&mut b, &s, "2027-02-12", 90_000);
        assert_eq!(at(&b, &s, "2027-02-12").1, 900 - at(&b, &s, "2027-02-12").2 + 680);
        // Next month's higher bills do not reach back into the settled week.
        let v = budget_view(&b, d("2027-02-20"));
        let pot = at(&b, &s, "2027-02-20").1;
        settle(&mut b, &s, &v);
        b.lines[0].cents += 26_000;
        assert_eq!(at(&b, &s, "2027-02-20").1, pot);
    }

    #[test]
    fn settling_puts_back_only_what_the_pot_gave() {
        let (mut b, mut s) = start(5_000);
        // The $800 check leaves $680; $780 spent is $100 over, and the pot had $50.
        check(&mut b, &s, "2027-02-05", 80_000);
        s.purchases.push(buy("2027-02-06", 78_000));
        assert_eq!(at(&b, &s, "2027-02-06").1, 0);
        let v = budget_view(&b, d("2027-02-06"));
        settle(&mut b, &s, &v);
        assert_eq!(at(&b, &s, "2027-02-06").1, 0);
        s.purchases.push(buy("2027-02-07", -10_000));
        assert_eq!(at(&b, &s, "2027-02-07").1, 50, "the return brings back the pot's $50, not $100");
    }

    /// A made-up year of checks, spending and returns: counting the pot again each day changes no day's numbers.
    #[test]
    fn a_whole_year_reads_the_same_however_often_it_is_settled() {
        for seed in 1..=15u64 {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut roll = |n: i64| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x % n as u64) as i64
            };
            let (mut once, mut s) = start(roll(60_000));
            let mut daily = once.clone();
            for i in 0..320 {
                let day = d("2027-02-05") + Duration::days(i);
                if day.weekday() == chrono::Weekday::Fri && roll(12) > 0 {
                    let cents = if day.month() < 5 {
                        90_000 + roll(130_000)
                    } else {
                        40_000 + roll(60_000)
                    };
                    check(&mut once, &s, &day.to_string(), cents);
                    check(&mut daily, &s, &day.to_string(), cents);
                }
                if roll(3) > 0 {
                    let cents = if roll(9) == 0 { -roll(20_000) } else { roll(26_000) };
                    s.purchases.push(buy(&day.to_string(), cents));
                }
                let v = budget_view(&daily, day);
                settle(&mut daily, &s, &v);
                let read = |b: &Budget| {
                    let p = page(b, &s, day);
                    let z = p.season.unwrap();
                    assert!(z.pot_cents >= 0 && z.pot_cents <= z.high_cents, "seed {seed}, {day}");
                    assert_eq!(z.bills_cents + z.card_cents + z.spread_cents, z.pot_cents);
                    (z.pot_cents, z.high_cents, z.weekly_cents, z.peak_since, p.week.unwrap().left_cents)
                };
                assert_eq!(read(&once), read(&daily), "seed {seed}, {day}");
            }
        }
    }

    #[test]
    fn the_pot_goes_to_bills_then_the_card_then_the_weeks() {
        let (mut b, s) = start(0);
        b.balances.push(Balance {
            id: "visa".into(),
            name: "Visa".into(),
            kind: Kind::Card,
            cents: 60_000,
            as_of: None,
        });
        b.payoff = Some(Payoff {
            line: "rent".into(),
            balance: "visa".into(),
            ends: d("2027-07-01"),
            ends_estimate: false,
        });
        let parts = |b: &Budget, pot: i64| {
            let mut b = b.clone();
            b.season.as_mut().unwrap().start_cents = pot;
            let z = page(&b, &s, d("2027-12-18")).season.unwrap();
            (z.bills_cents / 100, z.card_cents / 100, z.spread_cents / 100, z.weekly_cents / 100)
        };
        assert_eq!(parts(&b, 40_000), (400, 0, 0, 0));
        assert_eq!(parts(&b, 100_000), (520, 480, 0, 0));
        assert_eq!(parts(&b, 152_050), (520, 600, 400, 200), "two weeks are left in the year");
    }
}
