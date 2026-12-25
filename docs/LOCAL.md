# Hosting it on your own computer

No account, no server and no internet connection are needed. `peek ui` is the whole server: it runs on your computer and
answers only that computer, at <http://127.0.0.1:8793>.

## 1. Install

Install [Rust](https://rustup.rs), then run:

```
cargo install --locked --git https://github.com/mbustos27/budget-peek
```

That puts `peek` where every terminal finds it. The first build downloads the libraries it uses. The same command
updates it later.

## 2. Open the page

```
peek ui
```

It opens with made-up numbers, which are not saved. `peek ui` keeps running; **Close the budget** in the page's Settings or Ctrl+C stops it. If the
port is taken, use another: `peek ui --port 8800`.

## 3. Put your own numbers in

```
peek pay set 700
peek line set rent --amount 1200 --due 2027-01-01
peek balance set checking 640
peek spend import checking.csv card.csv
```

The first of these replaces the made-up numbers. The page shows a change within 20 seconds. [Getting purchases in](BANKS.md) lists the banks.

## 4. Start it when you sign in (optional)

```
peek autostart on
```

`peek autostart off` undoes it. It adds a shortcut to the Startup folder on Windows, a launch agent on a Mac, or a systemd
user service on Linux. Only Windows was tried by hand; the program itself is built and tested on all three for every change.

## From another computer

The page has no password, so it refuses every other device on your network. A computer that can already sign in to
yours over SSH can open it through that connection:

```
ssh -L 8793:127.0.0.1:8793 you@your-computer
```

While that is running, <http://127.0.0.1:8793> on the other computer shows the page. Do not put it behind a port forward
or a public tunnel: anyone with the address could read the budget. For a phone, see the
[private web copy](WEB-COPY.md), which is encrypted and asks for a sign-in.

## Backups

Copy the data folder. `peek undo` takes back the last change to the budget by itself, and `peek spend undo` the last
change to the purchases and rules.
