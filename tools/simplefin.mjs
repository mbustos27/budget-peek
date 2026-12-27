// Reads purchases and balances from SimpleFIN Bridge, a paid service that this project is not affiliated with.
//   node tools/simplefin.mjs setup      asks for a SimpleFIN setup token once, and lists your accounts
//   node tools/simplefin.mjs            loads last month and this month into peek
// The settings, with your private SimpleFIN address, are in simplefin.json in the data folder (`peek path`).
// It runs the peek beside this script's folder, or else target/release/peek. PEEK names another one.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync, mkdirSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline/promises";
import { fileURLToPath, pathToFileURL } from "node:url";

const DAY = 86400;
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const isoAt = (seconds) => iso(new Date(seconds * 1000));
const cell = (s) => `"${String(s).replace(/[\r\n]+/g, " ").replaceAll('"', '""')}"`;
/** "-1,234.5" to cents, without going through a fraction. */
export function cents(text) {
  const m = /^([+-]?)(\d*)(?:\.(\d*))?$/.exec(String(text).replaceAll(",", "").trim());
  if (!m || !(m[2] || m[3])) throw new Error(`"${text}" is not an amount.`);
  const n = Number(m[2] || 0) * 100 + Number(((m[3] || "") + "00").slice(0, 2));
  return m[1] === "-" ? -n : n;
}
const money = (c) => `${c < 0 ? "-" : ""}${Math.floor(Math.abs(c) / 100)}.${String(Math.abs(c) % 100).padStart(2, "0")}`;

/** The address holds a user name and password. They go in a header, and never into a message. */
function parts(address) {
  let u;
  try { u = new URL(address); } catch { throw new Error("The SimpleFIN address could not be read. Run setup again with a new token."); }
  if (u.protocol !== "https:") throw new Error("SimpleFIN gave an address that is not https. Nothing was sent to it.");
  const auth = "Basic " + Buffer.from(`${decodeURIComponent(u.username)}:${decodeURIComponent(u.password)}`).toString("base64");
  u.username = u.password = "";
  return { base: u.href.replace(/\/$/, ""), auth };
}

/** A setup token works once. It turns into the address that is kept. */
export async function claim(token) {
  let url;
  try { url = new URL(Buffer.from(token.trim(), "base64").toString("utf8")); } catch { throw new Error("That is not a SimpleFIN setup token."); }
  if (url.protocol !== "https:") throw new Error("That token does not lead to an https address. Nothing was sent.");
  const r = await fetch(url, { method: "POST", headers: { "Content-Length": "0" } });
  if (!r.ok) throw new Error(`SimpleFIN answered ${r.status}. A setup token works once; make a new one on their site.`);
  const address = (await r.text()).trim();
  parts(address);
  return address;
}

export async function accounts(address, query) {
  const { base, auth } = parts(address);
  const r = await fetch(`${base}/accounts?${new URLSearchParams(query)}`, { headers: { Authorization: auth } });
  if (r.status === 403) throw new Error("SimpleFIN refused the saved address. Run setup again with a new token.");
  if (r.status === 402) throw new Error("SimpleFIN says a payment is due. Its site has the details.");
  if (!r.ok) throw new Error(`SimpleFIN answered ${r.status}.`);
  const v = await r.json();
  return { list: v.accounts || [], notes: (v.errors || []).map((e) => (typeof e === "string" ? e : e.msg || e.message || "")).filter(Boolean) };
}

/** Money in on a card is a refund, unless it is a payment to the card. */
const PAYMENT = /payment|autopay|thank you|transfer|\bpmt\b|\bpymt\b/i;

/** What to hand to peek: a CSV of money spent and card refunds, the paychecks and the balances. Days outside `from` and `to`
 *  are left out: peek replaces everything from the first day it is given. */
export function sort(list, settings, from = "", to = "9999") {
  const used = list.filter((a) => settings.accounts[a.id]?.use), want = (settings.paycheck || "").toLowerCase();
  const rows = [], checks = new Map(), balances = [];
  for (const a of used) {
    const s = settings.accounts[a.id];
    for (const t of a.transactions || []) {
      if (t.pending || !t.posted) continue;
      const c = cents(t.amount), name = t.payee || t.description || "", date = isoAt(t.transacted_at || t.posted);
      if (date < from || date > to) continue;
      if (c < 0 || (c > 0 && s.card && !PAYMENT.test(`${name} ${t.description}`))) rows.push([date, cell(name), money(-c)].join(","));
      else if (!s.card && want && `${name} ${t.description}`.toLowerCase().includes(want)) checks.set(date, (checks.get(date) || 0) + c);
    }
    const c = cents(a.balance);
    if (s.balance) balances.push({ id: s.balance, name: a.name, card: !!s.card, cents: s.card ? Math.max(0, -c) : c, asOf: isoAt(a["balance-date"]) });
  }
  return { csv: rows.length ? `date,merchant,amount\n${rows.join("\n")}\n` : "", checks: [...checks].sort(), balances };
}

/** The later answer's balances, with both answers' transactions. An account missing from either is left out. */
export function join2(before, latest) {
  return latest.flatMap((a) => {
    const b = before.find((x) => x.id === a.id);
    return b ? [{ ...a, transactions: [...new Map([...(b.transactions || []), ...(a.transactions || [])].map((t) => [t.id, t])).values()] }] : [];
  });
}

const home = () => process.env.BUDGET_PEEK_HOME || join(homedir(), ".budget-peek");
const file = () => join(home(), "simplefin.json");
const program = () => {
  if (process.env.PEEK) return process.env.PEEK;
  const up = join(dirname(fileURLToPath(import.meta.url)), ".."), name = process.platform === "win32" ? "peek.exe" : "peek";
  const beside = join(up, name);
  return existsSync(beside) ? beside : join(up, "target", "release", name);
};
const peek = (...args) => process.stdout.write(execFileSync(program(), args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }));

async function setup() {
  if (existsSync(file())) throw new Error(`There are settings already: ${file()}. Delete that file to start over.`);
  console.log("SimpleFIN Bridge is a paid service, and this project is not affiliated with it. Free ways to load purchases are in the README.\n");
  const ask = createInterface({ input: process.stdin, output: process.stdout });
  const token = await ask.question("SimpleFIN setup token: ");
  ask.close();
  const address = await claim(token);
  const save = (found) => writeFileSync(file(), JSON.stringify({ address, paycheck: "", accounts: found }, null, 2) + "\n", { mode: 0o600 });
  mkdirSync(home(), { recursive: true });
  // Kept before anything else can fail: the token is used up now.
  save({});
  const { list, notes } = await accounts(address, { "balances-only": "1" });
  save(Object.fromEntries(list.map((a) => [a.id, { name: a.name, use: true, card: cents(a.balance) < 0, balance: "" }])));
  notes.forEach((n) => console.log(`SimpleFIN says: ${n}`));
  list.forEach((a) => console.log(`  ${a.name}`));
  console.log(`\nSaved ${file()}. It opens your bank data, so keep it private. The README explains its settings.`);
}

async function load(now = new Date()) {
  if (!existsSync(file())) throw new Error("There are no SimpleFIN settings yet. `node tools/simplefin.mjs setup` makes them.");
  const settings = JSON.parse(readFileSync(file(), "utf8"));
  // Last month from its first day, so its total is whole. One request a month: SimpleFIN advises 45 days or less.
  const first = new Date(now.getFullYear(), now.getMonth() - 1, 1), month = new Date(now.getFullYear(), now.getMonth(), 1), s = (d) => Math.floor(d / 1000);
  const before = await accounts(settings.address, { "start-date": s(first), "end-date": s(month) });
  const latest = await accounts(settings.address, { "start-date": s(month), "end-date": s(now) + DAY });
  new Set([...before.notes, ...latest.notes]).forEach((n) => console.log(`SimpleFIN says: ${n}`));
  const list = join2(before.list, latest.list), found = sort(list, settings, iso(first), iso(now));
  // A bank that is not answering must not empty its purchases.
  const gone = Object.entries(settings.accounts).filter(([id, a]) => a.use && !list.some((x) => x.id === id));
  if (gone.length) throw new Error(`SimpleFIN sent nothing for ${gone.map(([, a]) => a.name).join(", ")}. Nothing was changed.`);
  if (found.csv) {
    const dir = mkdtempSync(join(tmpdir(), "peek-"));
    try {
      writeFileSync(join(dir, "purchases.csv"), found.csv, { mode: 0o600 });
      peek("spend", "import", join(dir, "purchases.csv"), "--through", iso(now));
    } finally { rmSync(dir, { recursive: true }); }
  } else console.log("SimpleFIN has no purchases for these days.");
  for (const [date, c] of found.checks) peek("pay", "add", date, money(c));
  for (const b of found.balances) {
    peek("balance", "set", b.id, money(b.cents), "--as-of", b.asOf, "--kind", b.card ? "card" : "cash");
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const what = process.argv[2];
  try {
    if (what === "setup") await setup();
    else if (!what) await load();
    else throw new Error("Use `node tools/simplefin.mjs setup`, or no word to load.");
  } catch (e) { console.error(e.status ? "peek stopped, so the rest was not loaded." : e.message); process.exitCode = 1; }
}
