// node --test tests/page.test.mjs
// Runs the page's own scripts against a small stand-in for the browser, and reads what a person would see.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";

class Node_ {
  constructor() { this.kids = []; this.dataset = {}; this.hidden = false; this.classList = { toggle() {}, add() {}, remove() {} }; this.style = { setProperty() {} }; }
  set textContent(t) { this.kids = [t]; }
  get textContent() { return this.kids.map((k) => (typeof k === "string" ? k : k.textContent)).join(""); }
  append(...k) { this.kids.push(...k); }
  replaceChildren(...k) { this.kids = k; }
  get children() { return this.kids.filter((k) => typeof k !== "string"); }
  setAttribute(k, v) { if (k === "hidden") this.hidden = true; } addEventListener() {} querySelector(q) { return q === "button.quiet" ? null : new Node_(); } querySelectorAll() { return []; }
}
function page(now = "2026-12-24T18:00:00", store = {}) {
  const at = {}, root = new Node_(), byId = (id) => (at[id] ??= new Node_());
  class Clock extends Date { constructor(...a) { super(...(a.length ? a : [now])); } }
  const c = vm.createContext({ Intl, Date: Clock, document: { getElementById: byId, createElement: () => new Node_(), documentElement: root, querySelector: byId, addEventListener() {} }, cancelAnimationFrame() {}, setTimeout() {}, requestAnimationFrame() {}, matchMedia: () => ({ matches: true }), localStorage: { getItem: (k) => store[k] ?? null, setItem: (k, v) => { store[k] = v; } } });
  for (const f of ["base", "top", "spend", "app"]) vm.runInContext(readFileSync(join(import.meta.dirname, `../assets/${f}.js`), "utf8"), c);
  return { run: (code, v) => { c.v = v; return vm.runInContext(code, c); }, see: byId, root };
}

test("the pig is happy, worried under a fifth of the week, and sleepy once it is over", () => {
  const { run } = page();
  const mood = (start, left) => run("mood(...v)", [start, left]);
  assert.deepEqual([mood(500, 500), mood(500, 100), mood(500, 99), mood(500, 0), mood(500, -1), mood(-20, -20)], ["happy", "happy", "worried", "worried", "sleepy", "sleepy"]);
});

test("the sky follows the clock and the month", () => {
  const { run, root } = page();
  const at = (t) => { run("scene(new Date(v))", t); return root.dataset.time; };
  assert.deepEqual(["04:59", "05:00", "10:00", "17:00", "19:59", "20:00"].map((t) => at(`2026-12-24T${t}:00`)), ["night", "morning", "day", "evening", "evening", "night"]);
  const seasons = [1, 3, 6, 9, 12].map((m) => { at(`2026-${String(m).padStart(2, "0")}-15T12:00:00`); return root.dataset.season; });
  const south = new Date(2026, 0, 1).getTimezoneOffset() < new Date(2026, 6, 1).getTimezoneOffset();
  assert.deepEqual(seasons, south ? ["summer", "autumn", "winter", "spring", "summer"] : ["winter", "spring", "summer", "autumn", "winter"]);
});

const PAY = { date: "2026-12-31", read: "2026-12-24", balance_name: "Checking", balance_cents: 10000, bills: [{ line: "Rent", cents: 25050 }], left_cents: -15050, undated: [] };
test("the notice shows only while the bills before payday are more than the balance", () => {
  const { run, see } = page();
  run("payday(v)", { payday: PAY });
  assert.equal(see("short").hidden, false);
  assert.equal(see("short").textContent, "Checking is $150.50 short of the bills due before the Dec 31 paycheck.");
  run("payday(v)", { payday: { ...PAY, left_cents: 0 } });
  assert.equal(see("short").hidden, true, "exactly enough");
  run("payday(v)", { payday: null });
  assert.equal(see("short").hidden, true, "no payday");
  const late = page("2026-12-31T09:00:00");
  late.run("payday(v)", { payday: PAY });
  assert.equal(late.see("short").hidden, true, "the paycheck is due today");
});

test("what is owed shows as one total, and not at all when it is nothing", () => {
  const { run, see } = page(), b = { balances: [{ name: "Checking", cents: 64000, kind: "cash", as_of: "2026-12-24" }] };
  run("balances(v)", { ...b, owed_cents: 4050 });
  assert.match(see("balances").textContent, /Owed to you\$40\.50$/);
  run("balances(v)", { ...b, owed_cents: 0 });
  assert.doesNotMatch(see("balances").textContent, /Owed/);
});

test("each subscription shows once with its last charge, and says what changed", () => {
  const { run, see } = page(), buy = (date, name, cents, category = "Subscriptions") => ({ date, name, cents, category });
  const show = (now, old) => { run("subscriptions(v)", { spending: { periods: [null, null, { purchases: now }, { from: "2026-11-01", to: "2026-11-30", purchases: old }] } }); return [see("subs-h").textContent, see("subs").textContent]; };
  const cafe = buy("2026-11-02", "Cafe", 400, "Coffee");
  assert.deepEqual(show([buy("2026-12-20", "FILM CLUB", 1849), buy("2026-12-21", "FILM CLUB", -500)], [cafe, buy("2026-11-20", "FILM CLUB", 1599), buy("2026-11-05", "Music Box", 2100)]),
    ["Subscriptions: 2, $39, 1 new or higher", "Music Box last charge Nov 5$21Film Club last charge Dec 20$2.50 more than in November$18.49"]);
  assert.match(show([buy("2026-12-20", "FILM CLUB", 1500)], [cafe, buy("2026-11-20", "FILM CLUB", 1599)]).join(" "), /^Subscriptions: 1, last charges \$15 Film Club.*\$0\.99 less than in November/, "a lower price is not counted");
  assert.match(show([buy("2026-12-20", "News", 500)], [cafe])[1], /no charge in November/);
  assert.doesNotMatch(show([buy("2026-12-02", "News", 500)], [cafe])[1], /no charge/, "too early in the month to tell");
  assert.doesNotMatch(show([buy("2026-12-20", "News", 500)], [buy("2026-11-20", "Cafe", 400, "Coffee")])[1], /no charge/, "November is not all there");
  assert.doesNotMatch(show([buy("2026-12-20", "Store", 500), buy("2026-12-22", "Store", 900)], [cafe, buy("2026-11-20", "Store", 300)])[1], /more/, "several charges are different things");
  run("subscriptions(v)", { spending: null });
  assert.equal(see("subs-box").hidden, true);
});

test("the amount per day shares what is left over the days that remain, today included", () => {
  const b = (spent) => ({ week: { left_cents: 58200, pay_cents: 85000, share_cents: 0, topup_cents: 0, paycheck: null }, season: null, spending: { through: "2026-12-20", periods: [{ from: "2026-12-18", to: "2026-12-24", everyday_cents: spent }] } });
  const on = (now, spent, price = 0) => { const p = page(now); p.see("price").value = ""; p.run("S.price = v", price); p.run("hero(v)", b(spent)); return p.see("per-day").hidden ? null : p.see("per-day").textContent; };
  assert.equal(on("2026-12-20T09:00:00", 8200), "$100 a day through Thursday");
  assert.equal(on("2026-12-20T09:00:00", 8200, 10100), "$79 a day through Thursday", "with a typed price, never rounded up");
  assert.equal(on("2026-12-24T09:00:00", 8200), null, "the last day");
  assert.equal(on("2026-12-20T09:00:00", 58200), null, "nothing left");
  assert.equal(on("2026-12-20T09:00:00", 60000), null, "over");
});

test("an over week names the day the next one starts", () => {
  const { run, see } = page();
  const week = { left_cents: 58200, pay_cents: 85000, share_cents: 0, topup_cents: 0, paycheck: { date: "2026-12-18", cents: 85000 } };
  const b = (spent) => ({ week, season: null, spending: { through: "2026-12-23", periods: [{ from: "2026-12-18", to: "2026-12-24", everyday_cents: spent }] } });
  see("price").value = "";
  run("hero(v)", b(66600));
  assert.match(see("left-sub").textContent, /The next week starts Friday\.$/);
  run("hero(v)", b(100));
  assert.doesNotMatch(see("left-sub").textContent, /next week/);
});

test("a new week without purchases says so, until its first one is loaded", () => {
  const { run, see } = page("2026-12-25T07:20:00");
  const week = { left_cents: 58200, pay_cents: 85000, share_cents: 0, topup_cents: 0, paycheck: null };
  const at = (through, cents) => {
    see("price").value = "";
    run("hero(v)", { week, season: null, weekly_pay_cents: 85000, left_week_cents: 58200, spending: { through, periods: [{ from: "2026-12-25", to: "2026-12-31", everyday_cents: cents }] } });
    return [see("hero-h").textContent, see("left-sub").textContent];
  };
  let [head, sub] = at("2026-12-24", 0);
  assert.equal(head, "Left each week");
  assert.match(sub, /No purchases from this week are loaded yet, only through Dec 24\.$/);
  [head, sub] = at("2026-12-25", 500);
  assert.equal(head, "Left this week");
  assert.doesNotMatch(sub, /loaded yet/);
});

test("the spending card lists the newest purchases, one day at a time when a day is picked, and the plan only by month", () => {
  const { run, see } = page("2026-12-20T09:00:00"), buy = (date, name, cents, category = "Dining out") => ({ date, name, cents, category, covered: false });
  const p = { label: "This week", from: "2026-12-18", to: "2026-12-24", cents: 6000, covered_cents: 0, everyday_cents: 6000, days: [1000, 2000, 3000, 0, 0, 0, 0], categories: [], before: null,
    purchases: [buy("2026-12-18", "Cafe", 1000), buy("2026-12-19", "Diner", 2000), buy("2026-12-20", "GRAND THEATER", 2500, "Entertainment"), buy("2026-12-20", "Kiosk", 500)] };
  const lines = () => see("day-list").children.filter((x) => !x.hidden).map((x) => x.textContent), s = { through: "2026-12-20" };
  run("period(v[0], v[1])", [p, s]);
  assert.equal(see("day-pick").textContent, "Latest purchases");
  assert.deepEqual(lines(), ["Grand Theater Sun, Dec 20, Entertainment$25", "Kiosk Sun, Dec 20, Dining out$5", "Diner Sat, Dec 19, Dining out$20", "Show 1 more"]);
  assert.equal(see("plan-box").hidden, true);
  const box = see("days"), key = (k) => box.onkeydown({ key: k, preventDefault() {} });
  key("ArrowRight");
  assert.deepEqual([see("day-pick").textContent, lines()], ["Fri, Dec 18: $10", ["Cafe Dining out$10"]]);
  key("End");
  assert.match(see("day-pick").textContent, /^Sun, Dec 20: \$30$/, "days that have not come cannot be picked");
  key("Escape");
  assert.equal(see("day-pick").textContent, "Latest purchases");
  box.getBoundingClientRect = () => ({ left: 0, width: 700 });
  box.onpointerdown({ clientX: 150 });
  assert.match(see("day-pick").textContent, /^Sat/);
  box.onpointerdown({ clientX: 150 });
  assert.equal(see("day-pick").textContent, "Latest purchases", "the same day again");
  run("period(v[0], v[1])", [{ ...p, label: "This month" }, s]);
  assert.equal(see("plan-box").hidden, false);
});

test("purchases that arrived since the last visit are marked, first in the list, for that whole day", () => {
  const store = {};
  const b = { week: null };
  const since = (now) => { const p = page(now, store); p.run("sky = paint = () => {}"); p.run("draw(v)", { version: "1", budget: b }); return p.run("S.since"); };
  assert.equal(since("2026-12-20T09:00:00"), null, "the first visit marks nothing");
  assert.equal(since("2026-12-22T09:00:00"), "2026-12-20");
  assert.equal(since("2026-12-22T19:00:00"), "2026-12-20", "later the same day");
  assert.equal(since("2026-12-23T09:00:00"), "2026-12-22");
  const { run, see } = page("2026-12-22T09:00:00"), buy = (date, name, seen) => ({ date, name, cents: 1000, category: name, covered: false, seen });
  run("S.since = v", "2026-12-20");
  run("period(v[0], v[1])", [{ label: "This week", from: "2026-12-18", to: "2026-12-24", cents: 0, covered_cents: 0, everyday_cents: 0, days: [0, 0, 0, 0, 0, 0, 0], categories: [], before: null,
    purchases: [buy("2026-12-21", "Diner"), buy("2026-12-19", "Late", "2026-12-21"), buy("2026-12-20", "Old", "2026-12-20")] }, { through: "2026-12-21" }]);
  assert.equal(see("day-pick").textContent, "Latest purchases, 1 new since Dec 20");
  assert.deepEqual(see("day-list").children.map((x) => x.textContent), ["Late New Sat, Dec 19$10", "Diner Mon, Dec 21$10", "Old Sun, Dec 20$10"]);
});

test("a purchase is found by store or category, with its total, and Escape goes back", () => {
  const { run, see } = page("2026-12-20T09:00:00"), buy = (date, name, cents, category, covered = false) => ({ date, name, cents, category, covered });
  const month = { label: "This month", from: "2026-12-01", to: "2026-12-31", cents: 0, covered_cents: 0, everyday_cents: 0, days: Array(31).fill(0), categories: [], before: null, purchases: [buy("2026-12-19", "RIDE EATS", 2000, "Dining out"), buy("2026-12-18", "Cafe", 500, "Coffee")] };
  const s = { through: "2026-12-20", periods: [null, null, month, { from: "2026-11-01", purchases: [buy("2026-11-05", "Ride Eats", 1550, "Dining out")] }] };
  run("period(v[0], v[1])", [month, s]);
  const type = (t) => { see("find").value = t; see("find").oninput(); return [see("day-pick").textContent, see("day-list").children.map((x) => x.textContent)]; };
  assert.deepEqual(type(" ride "), ["2 purchases, $35.50", ["Ride Eats Sat, Dec 19, Dining out$20", "Ride Eats Thu, Nov 5, Dining out$15.50"]]);
  assert.equal(type("coffee")[0], "1 purchase, $5");
  assert.deepEqual(type("zzz"), ["0 purchases, $0", ["None with that name."]]);
  assert.equal(type("")[0], "Latest purchases");
  type("ride");
  see("find").onkeydown({ key: "Escape" });
  assert.deepEqual([see("day-pick").textContent, see("find").value], ["Latest purchases", ""]);
  type("ride");
  see("days").onkeydown({ key: "End", preventDefault() {} });
  assert.match(see("day-pick").textContent, /^Sun, Dec 20/);
  assert.equal(see("find-box").hidden, true, "a picked day closes the search");
});

test("the notice says short of the bills, or below zero, and nothing when the money reaches", () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const said = (balance, bills) => { run("payday(v)", { payday: { date: "2026-12-31", read: "2026-12-20", balance_name: "Checking", balance_cents: balance, left_cents: balance - bills, bills: bills ? [{ line: "Rent", cents: bills }] : [], undated: [] } }); return see("short").hidden ? "" : see("short").textContent; };
  assert.equal(said(50000, 40000), "");
  assert.equal(said(40000, 40000), "");
  assert.equal(said(30000, 40000), "Checking is $100 short of the bills due before the Dec 31 paycheck.");
  assert.equal(said(-4510, 0), "Checking is $45.10 below zero.");
  assert.equal(said(-4510, 40000), "Checking is $45.10 below zero, and $400 of bills come out before the Dec 31 paycheck.");
});

test("a week's bar shows whole dollars, and a short form once they no longer fit", () => {
  const { run } = page();
  assert.deepEqual([0, 63638, 176000, 999949, 1000000, 1234500, 12345678].map((c) => run("brief(v)", c)), ["$0", "$636", "$1,760", "$9,999", "$10K", "$12.3K", "$123K"]);
});

test("the kept copy opens when the server fails, and never hides a new page or a sign-in", async () => {
  let answer, on = {}, kept = "old";
  const cache = { match: async () => ({ kept }), put: async (_, r) => { kept = r.body; }, addAll: async () => {} };
  const c = vm.createContext({ URL, Date, Promise, setTimeout, clearTimeout, location: { origin: "https://peek.example" }, caches: { open: async () => cache }, fetch: async () => answer(), self: { addEventListener: (n, f) => { on[n] = f; } } });
  vm.runInContext(readFileSync(join(import.meta.dirname, "../assets/sw.js"), "utf8"), c);
  const open = async (r) => { answer = r; let got; on.fetch({ request: { url: "https://peek.example/", method: "GET" }, respondWith: (p) => { got = p; } }); return got; };
  const real = (status, type = "basic") => ({ status, ok: status === 200, type, body: "new", clone() { return this; } });
  assert.deepEqual(await open(() => real(503)), { kept: "old" }, "a server error");
  assert.deepEqual(await open(() => { throw new Error("no connection"); }), { kept: "old" });
  assert.equal((await open(() => real(0, "opaqueredirect"))).type, "opaqueredirect", "the sign-in");
  assert.equal(kept, "old");
  assert.equal((await open(() => real(200))).body, "new");
  assert.equal(kept, "new");
});
