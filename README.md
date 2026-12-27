# budget-peek

[![checks](../../actions/workflows/checks.yml/badge.svg)](../../actions/workflows/checks.yml)

**What is left this week, on one page, on your own computer.** What was spent and on what, how that compares with the week
or month before, and which bills come out before the next paycheck.

![The page on a computer: 511 dollars left this week under a piggy bank in a winter hat, with balances and the bills coming up beside it](docs/desktop-dark.png)

<table><tr>
<td width="23%"><img src="docs/phone.png" alt="The same page at phone width"></td>
<td width="23%"><img src="docs/phone-try.png" alt="Typing 60 into If I buy this changes the number to 451"></td>
<td><img src="docs/desktop-light.png" alt="The page in its light theme"></td>
</tr></table>

*Every number in these pictures is made up.*

## What it does

- **What is left, for the week and for each day.** With **If I buy this**, type a price and see both before spending it.
- **A recap each week and month.** The total and the biggest change, on one card.
- **Uneven pay.** Weeks plan on the usual check, and the extra from busy months goes into [a pot](#pay-that-changes-with-the-season).
- **Spending by week, month, day and category.** Tap a day for its purchases or a store for all of its own, or swipe between
  weeks on a phone. New ones since the last visit are marked, and **Find** searches every store.
- **The month against its plan.** One bar for what is spent, with a line for how far the month has come.
- **What is coming up.** Each bill and the next paycheck, with its date and how many days away it is.
- **A pig with moods.** Happy with money left, worried when it runs low, half asleep once the week is over. Its sky
  and its outfit follow your clock and the season.
- **Subscriptions.** Each one with its price and last charge, and which are new or cost more than last month.
- **A notice before payday.** It shows when the balance will not cover the dated bills. The web copy can also send it to
  a phone, [with no amounts in it](docs/WEB-COPY.md#a-phone-alert).
- **Hide amounts.** One tap covers every amount when someone is nearby.

## Why this one

- **Private.** One small program, no account. The page is served only to the computer it runs on.
- **Free to fill.** It reads the files your bank lets you download: Chase, Bank of America, Wells Fargo, Capital One,
  Discover, and OFX, QFX or QBO from any bank.
- **Or automatic, with SimpleFIN (optional, paid).** Connect your banks at
  [SimpleFIN Bridge](https://beta-bridge.simplefin.org) and a script loads your purchases, plus balances and paychecks
  if you set them. It can only read.
  It listed $1.50 a month or $15 a year, plus tax, in December 2026. [Setup](docs/BANKS.md#paid-simplefin-bridge-for-automatic-updates).
- **Nothing changes by surprise.** The page only shows numbers unless you turn on [sorting](#sorting-purchases). The `peek`
  commands make the changes, and `peek undo` takes the last one back.
- **Easy to read.** Light and dark, three text sizes, keyboard and phone width, and no motion when your system asks for none.

## Start

1. Download the file for [Windows, Mac or Linux](https://github.com/mbustos27/budget-peek/releases/latest) and unpack it.
   To check that a file was built by this repository (releases after 0.4.0): `gh attestation verify <file> -R mbustos27/budget-peek`.
2. In a terminal in that folder, run `peek ui` (`./peek ui` on Mac and Linux).

Or with [Rust](https://rustup.rs), which is also the way on an Intel Mac:

```
cargo install --locked --git https://github.com/mbustos27/budget-peek
peek ui
```

That opens <http://127.0.0.1:8793> with made-up numbers to look around in. `peek pay set 700`, with your weekly pay, starts
your own budget, and `peek autostart on` has the page ready whenever you sign in. The
[local hosting guide](docs/LOCAL.md) has the rest.

| Guide | |
|---|---|
| [Host it on your computer](docs/LOCAL.md) | install, your own numbers, start at sign-in, another computer |
| [Get purchases in](docs/BANKS.md) | bank files for free, or SimpleFIN Bridge, a **paid** service, for automatic updates |
| [A private web copy](docs/WEB-COPY.md) | optional: encrypted, behind a sign-in on your own Cloudflare account |

## Commands

| Command | |
|---|---|
| `peek ui` | open the page |
| `peek autostart on` | start it when you sign in; `off` undoes it |
| `peek show` | the same numbers as text |
| `peek payback ui` | who owes you, who paid you back, and payments to sort, on a page of their own; `peek help payback` lists the rest, and [payments come from your emails](docs/PAYBACK-SCAN.md) |
| `peek today` | the bills due in the next 7 days and the payments to sort, without amounts; `--json` for a launcher |
| `peek spend import FILE FILE ...` | load bank files |
| `peek spend paid FILE --through DATE` | add up the pay of earlier months, to stand beside their spending |
| `peek spend months FILE ... --through DATE` | add up earlier months for "Month by month", without keeping their purchases |
| `peek pay add 2027-01-08 700` | add a paycheck; `--weeks 2` when it covers two |
| `peek line set phone --amount 45 --due 2027-03-08` | add or change a bill |
| `peek balance set checking 640` | set a balance |
| `peek owed 40` | what others owe you, as one total beside the balances; `0` takes it off |
| `peek try 60` | what a purchase would leave |
| `peek alerts on` | a phone notification, with no amounts, the day before a bill, when the money will not cover the bills before the next paycheck, and when a subscription costs more than last month. Adds a "Phone alert" button to the hosted page; `off` forgets every phone |
| `peek season set --usual 780 --line 1100` | plan on the usual check, keep the extra in a pot |
| `peek list add "Dish soap" --price 4.49` | put something on the shopping list; `check`, `price`, `remove` and `clear` change it, `peek list` prints it |
| `peek list prices FILE` | load what the items cost at different stores; the page puts the lowest per ounce first and shows what a set saves. A price seen in a store can be typed on the page instead, or with `peek list seen "Dish soap" "Corner Market" 4.49` ([the file](docs/PRICES.md)) |
| `peek list trip FILE` | the car, gas price and stores nearby; the page then shows the cheapest whole trip with its gas ([the file](docs/PRICES.md#the-cheapest-trip)) |
| `peek backup FOLDER` | copy the budget into a new dated folder, on another drive for example |
| `peek spend move 2027-03-08 "Corner Market" 62.40 Groceries` | put one purchase in another category, or with `--always` every one from that store; `unmove` takes it back, and `split` moves only a part |
| `peek undo`, `peek spend undo` | put the previous budget, or the previous purchases and rules, back |

`peek help COMMAND` lists every option.

## Pay that changes with the season

For work that pays much more in part of the year:

```
peek season set --usual 780 --line 1100
```

- Every week then plans on the usual check. Anything above it goes into **the pot**, and a smaller check or a week that
  goes over takes from it.
- Two checks in a row above the line start the peak. One large check does not.
- Outside the peak, what the pot holds beyond a month of bills and the card is spread over the weeks left in the year, or
  through `--spread-to DATE`.
- `peek pot` shows what it is for, and `peek pot set`, `add` and `take` change it. It is a sum on paper; no money moves.
- `peek season off` turns it off.

`peek try 60` prints what a purchase would leave, like "If I buy this" on the page.

## Sorting purchases

- `peek spend rule "TEXT" "CATEGORY" --as "Name"` sorts merchants. The longest matching text wins.
- `peek spend rule "TEXT" Gifts --private` counts the money and never shows the merchant. It stays private until
  the rule is set again with `--public`. With `--as "Other"` it shows that name instead of "Private".
- `--from 2026-01-05 --to 2026-01-09` limits a rule to those days, and it then beats a rule without dates.
- `peek line set phone --category Phone` marks a category as already paid for by a budget line.
- `peek spend guess` looks up stores without a category in a built-in list of US store names, offline. `--save` sorts the
  ones it is clear about into your own categories.
- `peek spend guess-with` adds [two optional helpers](docs/SORTING.md) for the stores that list does not have: a map file
  for local shops, and a free language model on your own computer. Both are off at first.
- `peek sorting on` lets a tap on a purchase move it to another category, in the window on this computer only, with an
  undo. `sort.log` in the data folder has a line for each move, and `peek sorting off` turns it off. The web copy can do it
  [from a phone](docs/WEB-COPY.md#sorting-from-the-phone) too.
- **Split in two**, under a tapped purchase, counts part of it in another category. The bank's purchase stays as it is, the
  parts are kept in `splits.json`, and **Put it back together** undoes it.
- `peek spend week-start fri` sets the first day of the week.

This week runs on its own paycheck when pay is weekly (`peek pay add`), and on the average otherwise. A running
week or month is compared with the same days of the one before. Categories that a budget line pays for count as
bills and stay out of everyday spending.

Words with four or more digits (card digits, phone numbers, references) are never shown.

## Your data

The data folder, `~/.budget-peek` unless `BUDGET_PEEK_HOME` says otherwise, holds everything personal: the budget, the
purchases, the web copy's key and `simplefin.json`. None of it belongs in this repository, and `.gitignore` leaves those
files out.

`peek backup FOLDER` copies the budget and the purchases into a new dated folder and reads them back. It adds a folder only
when something changed, and never removes one. The copy can be read by anyone who can open that drive; the web copy's key
and the bank connection stay out of it. To go back, close the window and copy the files into the data folder.

## Checks

Node 22 or newer is only for the optional tools and their tests.

```
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release && node --test tests/*.test.mjs
```

## Not affiliated

This project is not affiliated with, or endorsed by, SimpleFIN, Cloudflare, Plaid, Teller or any bank named here. It
shows numbers and gives no financial advice. [MIT license](LICENSE); the store list has [its own](THIRD-PARTY.md).
