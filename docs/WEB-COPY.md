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
