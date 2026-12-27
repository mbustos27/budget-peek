# A private web copy (optional)

For opening the page on a phone or away from home. It needs a Cloudflare account of your own. Without it, everything works
[on your computer](LOCAL.md).

`peek seal` writes a `hosted/` folder: `worker.js`, a Cloudflare Worker that checks the sign-in, and `files/`,
the page and `budget.sealed.json`, the encrypted numbers. `peek key` prints the key that opens them in the
browser. The key is never uploaded; without it the sealed file cannot be read, by the host either.
The page can remember the key on a device: it then opens by itself, or with one tap after it closes. "Forget this
device" removes the key.

On a device that keeps the key, the page also opens without a connection, with the last encrypted copy and its date.

The Worker needs `files/` as static assets with the binding `ASSETS`, `run_worker_first` on and
`html_handling` set to `none`, and three variables:

| Variable | Example |
|---|---|
| `TEAM_DOMAIN` | `your-team.cloudflareaccess.com` |
| `POLICY_AUD` | the Access application's audience tag |
| `ALLOWED_EMAILS` | `you@example.com` (commas between several) |

Put a Cloudflare Access application on the Worker before turning its address on. The Worker checks the
sign-in again itself and answers nothing if a variable is missing. Seal and upload again to update the numbers.

`node tools/upload.mjs` does the later uploads: the page, the numbers and `worker.js`. It checks that the address asks for a sign-in before and after, and
reads its token and names from the environment (listed at the top of the file).

## Sorting from the phone

Off at first. When it is on, a tap on a purchase on the web copy can move it to another category. The page encrypts the
change with your key and leaves it in a Cloudflare KV namespace. Your computer collects it, makes the change and removes
it, so the numbers follow with the next update. Until then the page on the phone counts the change by itself.

1. In Cloudflare, make a KV namespace and add it to the Worker as a binding named `MOVES`.
2. Give the upload token **Account, Workers KV Storage, Edit** as well. That covers all KV storage in the account.
3. Run `peek sorting on --phone`, then seal and upload.
4. Before each later update, run `node tools/moves.mjs`. It needs the namespace's id in `BUDGET_MOVES`, and the same
   token and account as the upload.

Only a signed-in person can leave a change, and only through the page itself. A change that waits 30 days is dropped.
The shopping list uses the same way: with it on, items can be added, checked off and removed on the phone, and the phone
shows them at once. Checking something off is never counted as spending.

`peek sorting off --phone` and an upload take it off the page; removing the binding closes it at the Worker.

## Sign in with a passkey

Cloudflare Access can take a passkey, saved on a phone or in a password manager, in place of the emailed code.

1. In Zero Trust, open Integrations, Identity providers, and add **Passkeys**.
2. Open Access controls, Applications, the budget's application, Login methods. Add Passkeys beside One-time PIN, and turn instant authentication off, or the sign-in page is skipped.
3. On the phone, open the budget and press **Add a passkey** at the bottom. It signs out and opens the sign-in page.
4. Press **Sign in with a passkey**, then **Don't have a passkey? Set one up**.

A passkey replaces the emailed code only. The budget key is still needed once on each device.

## A phone alert

One notification the day before a dated bill, one when a subscription costs more than last month, and one when the balance will not cover the bills before the next paycheck,
once for each. It says which of the three it is and has no amounts. Your computer sends it straight to the phone maker's push service, encrypted so that only the phone can read it.

1. `peek alerts on`, then seal and upload again.
2. On an iPhone, add the page to the Home Screen and open it from there. "Remember on this device" has to be on.
3. Open **Settings** on the page, tap **Phone alert** and copy the address it shows.
4. On the computer: `peek alerts add "ADDRESS"`, then `peek alerts send --test`.

`peek alerts send`, after each daily update, sends it when it is due. The button on the phone turns it off there, and
`peek alerts off` forgets every phone.

The words need the phone's keys. With [sorting from the phone](SORTING.md) on, the page leaves them, encrypted, the first time it is opened after
the phone was added, and the next update picks them up. Until then the alert has one fixed text for all three.

### Alerts from other programs

`peek alerts tools on` lets other programs use the same phone. `peek alerts tell "Notes" "A note is due"` then shows those words, with "Notes" as the
title; two alerts with the same title replace each other. The words show on the lock screen, so leave private things out.
Only the phones on the list at that moment get them: a phone added later gets the budget's alerts until `tools on` is said again.
`peek alerts tools off` stops them. A tap on any of these alerts opens the budget page.
