# Getting purchases in

## Free: the files your bank lets you download

`peek spend import FILE FILE ...` reads these. It finds the bank from the file and says what it read it as.

| Bank | Checking or savings CSV | Card CSV |
|---|---|---|
| Chase | yes, checked against a real export | yes, checked against a real export |
| Bank of America | yes | yes |
| Wells Fargo | yes | yes |
| Capital One | yes | yes |
| Discover | yes, column names are a best guess | yes |
| Any bank | OFX, QFX or QBO | OFX, QFX or QBO |

Rows not marked as checked follow layouts that other open-source importers read, tested here with made-up files.
Banks change their files, so compare the first import with your statement. Discover cards are moving to Capital One
through 2027, and a moved card's file should be read as Capital One's. An unknown CSV is read when it has a date, a
description and an amount column, with money out taken as negative.

- Give the files of all your accounts **together, for the same dates**. An import replaces every purchase from the
  first day in the files on, so the same files can be loaded twice. It says how many purchases that were there are not
  in the files.
- Deposits and card payments are left out. Refunds are counted on cards, except in Wells Fargo's CSV, which does not
  say whether it is a card.
- With both a checking account and its card loaded, the payment to the card would count twice. The import lists names
  that look like card payments and transfers; `peek spend ignore "TEXT"` stops counting one, and `unignore` undoes it.
- `--through DATE` is the last day the files cover, if that is not today. Purchases after it stay as they are, so an
  older month can be added later.

A CSV of your own also works, with `date`, `merchant`, `amount` and an optional `category`. In that one, spent is
positive and refunds are negative.

## Paid: SimpleFIN Bridge, for automatic updates

**SimpleFIN Bridge is a paid service. Its site listed $1.50 a month or $15 a year, plus tax, in December 2026.** Check
[their site](https://beta-bridge.simplefin.org) for the current price. This project is not affiliated with SimpleFIN
and gets nothing from it.

The connection is read-only. You sign in to your bank on SimpleFIN's side, and `peek` never sees that sign-in. Everything else works without it.

You need a SimpleFIN account, [Node.js](https://nodejs.org) 18 or later, and `simplefin.mjs` from this project's `tools` folder.
The script looks for `peek` in the folder above its own, then in `target/release`; set `PEEK` to the program's path for anywhere
else. It was last tried with SimpleFIN's demo account in December 2026.

1. Make an account there, connect your banks, and create a setup token.
2. `node tools/simplefin.mjs setup` asks for the token. It works once.
3. Open `simplefin.json` in the data folder and set what you need:
   - `use`: false leaves an account out.
   - `card`: true for a credit card.
   - `balance`: the id of the `peek balance` to keep current, such as `checking`.
   - `paycheck`: a text found in your paycheck deposits, to add them by themselves.
4. `node tools/simplefin.mjs` loads last month and this month. Run it by hand, or once a day with Task Scheduler or
   cron. SimpleFIN expects 24 requests a day or fewer, and each load makes 2.

`simplefin.json` holds the address that opens your bank data. Keep it private, and never put it in a repository.

## Not built in

Plaid and Teller have free plans with limits for developers. Nothing here connects to them. A script that writes the
`date, merchant, amount` CSV is all it would take.
