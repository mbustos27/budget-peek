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
  setAttribute(k, v) { if (k === "hidden") this.hidden = true; } addEventListener(k, f) { this["on" + k] = f; } querySelector(q) { return q === "button.quiet" ? null : new Node_(); } querySelectorAll() { return []; }
}
function page(now = "2026-12-24T18:00:00", store = {}) {
  const at = {}, root = new Node_(), byId = (id) => (at[id] ??= new Node_());
  class Clock extends Date { constructor(...a) { super(...(a.length ? a : [now])); } }
  const c = vm.createContext({ Intl, Date: Clock, document: { getElementById: byId, createElement: () => new Node_(), createElementNS: () => new Node_(), documentElement: root, querySelector: byId, addEventListener() {} }, cancelAnimationFrame() {}, setTimeout() {}, requestAnimationFrame() {}, matchMedia: () => ({ matches: true }), innerWidth: 390, getComputedStyle: () => ({ fontSize: "16px" }), localStorage: { getItem: (k) => store[k] ?? null, setItem: (k, v) => { store[k] = v; } } });
  for (const f of ["base", "top", "spend", "list", "trip", "app"]) vm.runInContext(readFileSync(join(import.meta.dirname, `../assets/${f}.js`), "utf8"), c);
  return { run: (code, v) => { c.v = v; return vm.runInContext(code, c); }, see: byId, root };
}

test("the pig is happy, worried under a fifth of the week, and sleepy once it is over", () => {
  const { run } = page();
  const mood = (start, left) => run("mood(...v)", [start, left]);
  assert.deepEqual([mood(500, 500), mood(500, 100), mood(500, 99), mood(500, 0), mood(500, -1), mood(-20, -20)], ["happy", "happy", "worried", "worried", "sleepy", "sleepy"]);
});

test("a price typed in \"If I buy this\" is also tried on the week that starts next", () => {
  const { run } = page("2026-12-20T09:00:00");
  const say = (cents, next, known = false) => run("S.price = v[0]; tryLater({ week: { next_left_cents: v[1], next_known: v[2] }, spending: { periods: [{ to: '2026-12-24' }] } })", [cents, next, known]);
  assert.equal(say(12000, 64000), "From Friday instead: about $520 left of $640.");
  assert.equal(say(64000, 64000, true), "From Friday instead: $0 left of $640.");
  assert.equal(say(70050, 64000), "From Friday instead: about $60.50 more than that week's $640.");
  assert.deepEqual([say(0, 64000), say(null, 64000), say(500, 0)], ["", "", ""]);
});

test("the New Year look is on from Dec 26 through Jan 1", () => {
  const { run, root } = page(), at = (d) => { run("scene(new Date(v))", d + "T12:00:00"); return root.dataset.party; };
  assert.deepEqual(["2026-12-25", "2026-12-26", "2026-12-31", "2027-01-01", "2027-01-02", "2026-11-28"].map(at), ["", "yes", "yes", "yes", "", ""]);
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

test("under a month, an open category shows its months, and a month that is not loaded is a question mark", () => {
  const { run } = page(), p = (label, from, to, cents) => ({ label, from, to, purchases: [{}], categories: [{ name: "Coffee", cents }] });
  const s = { through: "2026-12-23", weeks: [], periods: [p("This month", "2026-12-01", "2026-12-31", 700), p("Last month", "2026-11-01", "2026-11-30", 1000)], older: [{ from: "2026-08-01", categories: [["Fuel", 5]] }, { from: "2026-09-01", categories: [["Coffee", 2000]] }] };
  const text = (c, month) => { const e = run("trend(v[0], v[1], v[2])", [c, s, month]); return e && e.textContent; };
  assert.equal(text({ name: "Coffee" }, true), "$10 in an average month, over 3 full months.$0Aug$20Sep?Oct$10Nov$7Dec");
  assert.equal(text({ name: "Coffee" }, false), null, "a week still compares weeks");
  assert.equal(text({ name: "Coffee", covered: true }, true), null);
});

test("the running week has a line at an even share of what it started with", () => {
  const { run, see } = page("2026-12-20T09:00:00"), p = { label: "This week", from: "2026-12-18", to: "2026-12-24", everyday_cents: 6000, days: [1000, 2000, 3000, 0, 0, 0, 0], purchases: [] };
  const show = (start, on = p) => { run("S.view = { budget: { week: { left_cents: v[0] } } }; dayChart(v[2], v[1])", [start, { through: "2026-12-20", periods: [p] }, on]); return see("day-line").hidden ? "" : see("day-line").textContent; };
  assert.equal(show(70000), "The dashed line is $100 a day, an even share of this week's $700.");
  const key = (k) => { see("days").onkeydown({ key: k, preventDefault() {} }); return see("day-line").textContent; };
  assert.equal(key("Home"), "$90 below the dashed line, $100 a day.");
  assert.match(key("Escape"), /^The dashed line is/);
  show(14000);
  assert.equal(key("End"), "$10 above the dashed line, $20 a day.");
  assert.equal(key("ArrowLeft"), "On the dashed line, $20 a day.");
  assert.equal(show(-500), "", "a week that started with nothing has no share");
  assert.equal(show(70000, { ...p, from: "2026-12-11", to: "2026-12-17" }), "", "an older week");
});

test("a month that is over stands against the average month when the one before it is not loaded", () => {
  const { run, see } = page("2026-12-20T09:00:00"), cat = (name, cents) => ({ name, cents, merchants: [] });
  const month = (label, from, to, cats, before = null) => ({ label, from, to, cents: 0, covered_cents: 0, everyday_cents: cats.reduce((n, c) => n + c.cents, 0), days: [0], categories: cats, before, purchases: [{ date: from, name: "A", cents: 1, category: "Fuel" }] });
  const last = month("Last month", "2026-11-01", "2026-11-30", [cat("Fuel", 30000), cat("Pets", 1000)]), now = month("This month", "2026-12-01", "2026-12-31", [cat("Fuel", 100)]);
  const show = (p, older) => { run("S.usual = null; byMonth(v[1]); period(v[0], v[1])", [p, { through: "2026-12-20", weeks: [], periods: [null, null, now, last].filter(Boolean), older }]); return [see("spend-diff").textContent, see("cats-than").textContent, see("cats").textContent]; };
  const old = (from, cents) => ({ from, everyday_cents: cents, categories: [["Fuel", cents]] }), two = [old("2026-08-01", 10000), old("2026-09-01", 20000)];
  const [diff, than, cats] = show(last, two);
  assert.equal(diff, "$106.67 more than an average month");
  assert.equal(than, "Compared with an average month, over 3 full months.");
  assert.match(cats, /Fuel \$100 more.*Pets \$7 more/);
  assert.deepEqual(show(now, two).slice(0, 2), ["", ""], "a month still running is not compared with a whole one");
  assert.deepEqual(show(last, []).slice(0, 2), ["", ""], "two months are no average");
  assert.match(show({ ...last, before: { from: "2026-10-01", to: "2026-10-31", everyday_cents: 1000, categories: { Fuel: 1000 } } }, two)[0], /^\$300 more than Oct 1/, "the month before comes first when it is loaded");
});

test("the Who owes you page gets the look and the hidden amounts of this one", () => {
  const { run } = page(), at = () => run("(() => { globalThis.location = { port: '8793' }; globalThis.URLSearchParams = v; return paybackAt('http://127.0.0.1:8795/'); })()", URLSearchParams);
  assert.equal(at(), "http://127.0.0.1:8795/?back=8793&theme=system&size=normal&hide=");
  run("localStorage.setItem('budget-peek.theme', 'dark'); localStorage.setItem('budget-peek.size', 'large'); S.hide = true");
  assert.equal(at(), "http://127.0.0.1:8795/?back=8793&theme=dark&size=large&hide=1");
});

test("days still to come show the bills and the pay that fall on them", () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const b = { upcoming: [{ date: "2026-12-22", line: "Phone", cents: 5000 }, { date: "2026-12-24", line: "Water", cents: 3000 }, { date: "2026-12-18", line: "Old", cents: 100 }, { date: "2027-01-05", line: "Rent", cents: 90000 }], payday: { date: "2026-12-24" }, weekly_pay_cents: 70000, week: null };
  const show = (from, to, n) => {
    const p = { label: "This month", from, to, days: Array(n).fill(100), purchases: [], categories: [] };
    run("S.view = { budget: v[0] }; S.at = null; $('days').replaceChildren(...v[1].days.map(() => el('div', {}, el('b'), el('i'), el('span')))); dayChart(v[1], { through: '2026-12-20', periods: [v[1], null, v[1], v[1]] })", [b, p]);
    return see("days").children.map((x) => x.children[0].textContent);
  };
  assert.deepEqual(show("2026-12-18", "2026-12-24", 7), ["$1", "$1", "$1", "", "$50", "", "+$700"], "pay is what shows on a day with both");
  assert.equal(see("day-ahead").textContent, "Still to come: Phone Dec 22, $50; Paycheck Dec 24, +$700; Water Dec 24, $30.");
  assert.deepEqual(show("2026-12-01", "2026-12-31", 31).slice(20, 25), ["", "$50", "", "$700", ""]);
  const key = (k) => { see("days").onkeydown({ key: k, preventDefault() {} }); return [see("day-pick").textContent, see("day-list").children.map((x) => x.textContent)]; };
  key("End");
  assert.deepEqual(key("ArrowRight"), ["Tue, Dec 22, still to come", ["Phone bill$50"]], "a day with nothing due is passed over");
  assert.deepEqual(key("ArrowRight"), ["Thu, Dec 24, still to come", ["Paycheck the average amount+$700", "WWater bill$30"]], "a bill with no drawing shows its first letter");
  assert.equal(key("ArrowRight")[0], "Thu, Dec 24, still to come", "nothing further to go to");
  key("ArrowLeft");
  assert.equal(key("ArrowLeft")[0], "Sun, Dec 20: $1");
  show("2026-12-14", "2026-12-20", 7);
  assert.equal(see("day-ahead").hidden, true, "nothing is left to come in a week that is over");
});

test("the week's bar has a line at the last loaded day, except on the week's last day", () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const at = (through) => {
    run("hero(v)", { week: { left_cents: 60000, next_left_cents: 60000 }, spending: { through, periods: [{ from: "2026-12-14", to: "2026-12-20", everyday_cents: 10000, purchases: [], days: [] }] } });
    return [see("week-mark").hidden, see("left-sub").textContent];
  };
  assert.deepEqual(at("2026-12-17"), [false, "Purchases through Dec 17, day 4 of 7. The line on the bar marks it."]);
  assert.deepEqual(at("2026-12-20"), [true, "Purchases through Dec 20."]);
});

test("a name from the bank reads like a name", () => {
  const { run } = page();
  const calm = (n) => run("calm(v)", n);
  assert.deepEqual(["CORNER MARKET", "ZELLE PAYMENT TO SAM LEE", "Zelle payment from Sam Lee", "CORNER SHOP + CA", "Zelle payment to", "AMC", "Film Club+", "A + B Books"].map(calm),
    ["Corner Market", "Zelle to Sam Lee", "Zelle from Sam Lee", "Corner Shop", "Zelle payment to", "AMC", "Film Club+", "A + B Books"]);
});

test("a month says how many days had no spending and which had the most", () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const say = (from, to, days, through) => {
    const p = { label: "This month", from, to, days, purchases: [], categories: [] };
    run("S.at = null; $('days').replaceChildren(...v[0].days.map(() => el('div', {}, el('b'), el('i'), el('span')))); dayChart(v[0], { through: v[1], periods: [v[0], null, v[0], v[0]] })", [p, through]);
    return see("day-facts").hidden ? "" : see("day-facts").textContent;
  };
  const month = Array(31).fill(0);
  month[1] = 1800; month[3] = 12360; month[4] = -500;
  assert.equal(say("2026-12-01", "2026-12-31", month, "2026-12-06"), "3 of 6 days had no everyday spending. The most was $124 on Fri, Dec 4.", "days still to come do not count");
  assert.equal(say("2026-12-01", "2026-12-31", month, "2026-12-02"), "", "too early to sum up");
  assert.equal(say("2026-12-01", "2026-12-31", [900, 1800, 700, ...Array(28).fill(0)], "2026-12-03"), "All 3 days had everyday spending. The most was $18 on Wed, Dec 2.");
  assert.equal(say("2026-12-01", "2026-12-31", Array(31).fill(0), "2026-12-20"), "");
  assert.equal(say("2026-12-14", "2026-12-20", [100, 0, 0, 0, 0, 0, 0], "2026-12-20"), "", "a week has bars with amounts");
});

test("a month on a wide screen shows more purchases and categories", () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const shown = (px, n) => {
    const p = { label: "This month", from: "2026-12-01", to: "2026-12-31", cents: 0, covered_cents: 0, everyday_cents: 0, days: Array(n).fill(0), before: null,
      purchases: Array.from({ length: 12 }, (_, i) => ({ date: "2026-12-10", name: `Store ${i}`, cents: 100, category: "Fuel", covered: false })), categories: Array.from({ length: 12 }, (_, i) => ({ name: `C${i}`, cents: 100, merchants: [] })) };
    run("innerWidth = v[1]; period(v[0], v[2])", [p, px, { through: "2026-12-20", periods: [p, p, p, p], weeks: [] }]);
    return ["day-list", "cats"].map((id) => see(id).children.filter((x) => !x.hidden && x.className !== "more").length);
  };
  assert.deepEqual([shown(390, 31), shown(1200, 31), shown(1200, 7)], [[3, 5], [6, 8], [3, 5]], "a week is short, so its lists stay short");
});

test("a year of months opens to categories, and says which month is not loaded", () => {
  const { run, see } = page("2026-12-20T09:00:00"), p = (label, from, to, cents, categories = []) => ({ label, from, to, everyday_cents: cents, categories, purchases: [{}] });
  const cat = (name, cents, covered = false) => ({ name, cents, covered }), old = (from, cents) => ({ from, everyday_cents: cents, categories: [["Fuel", cents]] });
  const periods = [p("Last month", "2026-11-01", "2026-11-30", 30000), p("This month", "2026-12-01", "2026-12-31", 9000, [cat("Coffee", 9000), cat("Rent", 80000, true)])];
  const all = () => see("months").children.map((x) => x.textContent), months = () => all().filter((x) => !/^20/.test(x)), year = () => all().find((x) => /^20/.test(x));
  const show = (older) => { run("byMonth(v)", { through: "2026-12-20", periods, older }); return months(); };
  assert.deepEqual(show([old("2026-08-01", 10000), old("2026-09-01", 20000)]), ["Average$200Over 3 full months.Fuel$100", "Dec 2026$90$110 below the average month so far.Coffee$90", "Nov 2026$300$100 above the average month.No everyday purchases.", "Oct 2026: no purchases loaded", "Sep 2026$200The same as the average month.Fuel$100 above$200", "Aug 2026$100$100 below the average month.Fuelaverage$100"]);
  assert.equal(year(), "2026 so far$690Aug 1 to Dec 20. 1 month is not loaded.Fuel$300Coffee$90");
  const mix = (from, a, b) => ({ from, everyday_cents: a + b, categories: [["Fuel", a], ["Pets", b]].filter((c) => c[1]) });
  const said = show([mix("2026-08-01", 10000, 0), mix("2026-09-01", 10000, 50000), mix("2026-10-01", 70000, 0)]);
  assert.match(said[3], /average month\. Largest difference: Fuel, \$475 above\./);
  assert.match(said[4], /average month\. Largest difference: Pets, \$375 above\./);
  assert.match(said[5], /below the average month\. Largest difference: Fuel, \$125 below\.Fuel/, "a category with nothing that month counts, the largest one is named");
  assert.doesNotMatch(said[1], /Largest/, "the running month is not over");
  assert.equal(see("months-box").hidden, false);
  const many = { ...old("2026-09-01", 100), categories: ["A", "B", "C", "D", "E", "F", "G"].map((c, i) => [c, 700 - i * 100]).concat([["Car", -5000]]) };
  assert.match(show([many])[4], /G\$1 above\$1Carmoney back\$50Show 3 more$/, "every category is there, and the button counts the rest");
  run("byMonth(v)", { through: "2026-12-20", periods, older: [old("2026-10-01", 10000)], paid: { "2026-12-01": 45000 } });
  assert.match(months()[1], /^Dec 2026\$90[^P]*month so far\.Pay\$450Coffee/);
  assert.doesNotMatch(months()[2], /Pay/, "a month without known pay says nothing");
  assert.equal(see("months-pay").hidden, false);
  assert.doesNotMatch(months()[0], /Pay/, "one running month is no average");
  run("byMonth(v)", { through: "2026-12-20", periods, older: [old("2026-09-01", 10000), old("2026-10-01", 10000)], paid: { "2026-12-01": 90000, "2026-10-01": 40000, "2026-09-01": 20000 } });
  assert.match(months()[0], /^Average\$167Over 3 full months, pay over 2\.Pay\$300Fuel\$67$/, "without the running month");
  assert.match(year(), /^2026 so far\$590Sep 1 to Dec 20\. Pay is over 3 months\.Pay\$1,500Fuel\$200/, "with it");
  run("byMonth(v)", { through: "2027-01-20", periods: [p("Last month", "2026-12-01", "2026-12-31", 30000), p("This month", "2027-01-01", "2027-01-31", 9000)], older: [old("2026-10-01", 10000), old("2026-11-01", 10000)] });
  assert.match(year(), /^2026\$500Oct 1 to Dec 31\.Fuel/, "a new year of one month leaves the old one up");
  run("byMonth(v)", { through: "2026-12-20", periods, older: [old("2026-10-01", 10000)] });
  assert.equal(see("months-pay").hidden, true);
  show([]);
  assert.equal(see("months-box").hidden, true, "two months are on the buttons already");
});

test("purchases with no category are listed with the categories used most", () => {
  const { run, see } = page(), buy = (date, name, cents, category, x = {}) => ({ date, name, cents, category, ...x }), no = "Not sorted yet";
  const show = (now, old, sorts = ["Fuel", "Coffee", "Rent", "Pets", no]) => { run("S.view = { sorts: v.sorts }; toSort(v.s)", { sorts, s: { periods: [null, null, { purchases: now }, { purchases: old }] } }); return see("tosort-box").hidden ? "" : see("tosort-h").textContent + " " + see("tosort").textContent; };
  const old = [buy("2026-11-05", "Vet", 900, no), buy("2026-11-06", "Pump", 500, "Fuel"), buy("2026-11-07", "Pump", 500, "Fuel"), buy("2026-11-01", "Home", 90000, "Rent", { covered: true })];
  const text = show([buy("2026-12-20", "Quill", 1250, no), buy("2026-12-21", "Cafe", 400, "Coffee"), buy("2026-12-22", "Half", 100, no, { of: 300 })], old);
  assert.match(text, /^2 with no category \$21\.50 Quill.*\$12\.50FuelCoffeeAnother categoryRentPets.*Vet/, "newest first, most used first, bills and parts left out");
  assert.equal(show([buy("2026-12-20", "Cafe", 1250, "Coffee")], []), "");
  assert.equal(show([buy("2026-12-20", "Quill", 1250, no)], [], null), "", "sorting is off");
});

test("each subscription shows once with its last charge, and says what changed", () => {
  const { run, see } = page(), buy = (date, name, cents, category = "Subscriptions") => ({ date, name, cents, category });
  const show = (now, old) => { run("subscriptions(v)", { spending: { periods: [null, null, { purchases: now }, { from: "2026-11-01", to: "2026-11-30", purchases: old }] } }); return [see("subs-h").textContent, see("subs").textContent]; };
  const cafe = buy("2026-11-02", "Cafe", 400, "Coffee");
  assert.deepEqual(show([buy("2026-12-20", "FILM CLUB", 1849), buy("2026-12-21", "FILM CLUB", -500)], [cafe, buy("2026-11-20", "FILM CLUB", 1599), buy("2026-11-05", "Music Box", 2100)]),
    ["Subscriptions 2, $39, 1 new or higher", "MMusic Box last charge Nov 5$21FFilm Club last charge Dec 20$2.50 more than in November$18.49"]);
  assert.match(show([buy("2026-12-20", "FILM CLUB", 1500)], [cafe, buy("2026-11-20", "FILM CLUB", 1599)]).join(" "), /^Subscriptions 1, last charges \$15 FFilm Club.*\$0\.99 less than in November/, "a lower price is not counted");
  assert.match(show([buy("2026-12-20", "News", 500)], [cafe])[1], /no charge in November/);
  assert.doesNotMatch(show([buy("2026-12-02", "News", 500)], [cafe])[1], /no charge/, "too early in the month to tell");
  assert.doesNotMatch(show([buy("2026-12-20", "News", 500)], [buy("2026-11-20", "Cafe", 400, "Coffee")])[1], /no charge/, "November is not all there");
  assert.doesNotMatch(show([buy("2026-12-20", "Store", 500), buy("2026-12-22", "Store", 900)], [cafe, buy("2026-11-20", "Store", 300)])[1], /more/, "several charges are different things");
  assert.match(show([buy("2026-12-02", "Store", 500), buy("2026-12-22", "Store", 900)], [cafe])[1], /last charge Dec 22, 2 in December/);
  show([buy("2026-12-20", "Film Club", 1500)], [cafe, buy("2026-11-20", "Film Club", 1500), buy("2026-11-25", "News", 500)]);
  assert.equal(see("subs-sum").textContent, "$15 so far in December, $20 in November. 1 charged in November has no charge in December yet, $5.");
  show([buy("2026-12-20", "Film Club", 1500)], [cafe, buy("2026-11-20", "Film Club", 1500)]);
  assert.equal(see("subs-sum").textContent, "$15 so far in December, $15 in November.");
  show([buy("2026-12-20", "News", 500)], [buy("2026-11-20", "News", 500)]);
  assert.equal(see("subs-sum").hidden, true, "November is not all there");
  run("subscriptions(v)", { spending: null });
  assert.equal(see("subs-box").hidden, true);
});

test("the amount per day shares what is left over the days that remain, today included", () => {
  const b = (spent) => ({ week: { left_cents: 51700, pay_cents: 74000, share_cents: 0, topup_cents: 0, paycheck: null }, season: null, spending: { through: "2026-12-20", periods: [{ from: "2026-12-18", to: "2026-12-24", everyday_cents: spent }] } });
  const on = (now, spent, price = 0) => { const p = page(now); p.see("price").value = ""; p.run("S.price = v", price); p.run("hero(v)", b(spent)); return p.see("per-day").hidden ? null : p.see("per-day").textContent; };
  assert.equal(on("2026-12-20T09:00:00", 1700), "$100 a day through Thursday");
  assert.equal(on("2026-12-20T09:00:00", 1700, 10100), "$79 a day through Thursday", "with a typed price, never rounded up");
  assert.equal(on("2026-12-24T09:00:00", 8200), null, "the last day");
  assert.equal(on("2026-12-20T09:00:00", 51700), null, "nothing left");
  assert.equal(on("2026-12-20T09:00:00", 60000), null, "over");
});

test("how the week is worked out adds up to the number at the top, also with a price typed in", () => {
  const { run } = page(), b = { week: { pay_cents: 90000, topup_cents: 0, share_cents: 14000, left_cents: 64462, paycheck: { date: "2026-12-24", cents: 76000 } }, weekly_pay_cents: 80000, left_week_cents: 68462, season: null };
  const say = (w, more = 0) => JSON.parse(run("JSON.stringify(source(v[0], v[1], v[2]).map((x) => x.slice(0, 2)))", [b, w, more]));
  const adds = (r) => { const at = r.findIndex((x) => x[0] === "This week's amount"), parts = r.slice(0, -1).filter((x, i) => i !== at); return parts.reduce((n, x) => n + x[1], 0); };
  const on = say({ start: 64462, spent: 21611 });
  assert.deepEqual(on.map((x) => x[0]), ["Paycheck, Dec 24", "From the pot", "Bills, one week's part", "This week's amount", "Spent so far", "Left this week"]);
  assert.deepEqual([on.at(-1)[1], adds(on)], [42851, 42851]);
  const over = say({ start: 64462, spent: 21611 }, 50000);
  assert.deepEqual([over.at(-1), adds(over)], [["Over this week", 7149], -7149]);
  const none = say(null);
  assert.deepEqual([none, adds(none)], [[["Average pay in a week", 80000], ["Bills, one week's part", -11538], ["Left each week", 68462]], 68462]);
});

test("an over week names the day the next one starts", () => {
  const { run, see } = page();
  const week = { left_cents: 51700, next_left_cents: 53150, next_known: false, pay_cents: 74000, share_cents: 0, topup_cents: 0, paycheck: { date: "2026-12-18", cents: 74000 } };
  const b = (spent) => ({ week, season: null, spending: { through: "2026-12-23", periods: [{ from: "2026-12-18", to: "2026-12-24", everyday_cents: spent }] } });
  see("price").value = "";
  run("hero(v)", b(66600));
  assert.equal(see("next-week").textContent, "The next week starts Friday with about $531");
  run("hero(v)", b(100));
  assert.equal(see("next-week").hidden, false, "the last day, with money left");
  week.next_known = true;
  run("hero(v)", b(100));
  assert.equal(see("next-week").textContent, "The next week starts Friday with $531");
  const mid = page("2026-12-20T09:00:00");
  mid.see("price").value = "";
  mid.run("hero(v)", b(100));
  assert.equal(mid.see("next-week").hidden, true, "the middle of a good week");
  mid.run("hero(v)", b(66600));
  assert.equal(mid.see("next-week").hidden, false, "over in the middle of the week");
});

test("the next paycheck stands in date order among the bills", () => {
  const { run, see } = page();
  const b = { season: {}, weekly_pay_cents: 70000, payday: { date: "2026-12-31" }, upcoming: [{ date: "2027-01-05", line: "Phone", cents: 4500 }, { date: "2026-12-28", line: "Rent", cents: 90000 }] };
  run("globalThis.subscriptions = () => {}; soon(v)", b);
  const rows = () => see("soon").children.map((r) => r.textContent);
  assert.deepEqual(rows(), ["Dec 28Rent in 4 days$900", "Dec 31Paycheck in 7 days, the usual amount+$700", "Jan 5Phone in 12 days$45"]);
  run("soon(v)", { ...b, payday: { date: "2026-12-20" } });
  assert.equal(rows().length, 2, "a payday in the past is not coming up");
  run("soon(v)", { ...b, payday: null });
  assert.equal(rows().length, 2);
  run("soon(v)", { ...b, payday: null, upcoming: [{ date: "2026-12-25", line: "Rent", cents: 100 }, { date: "2026-12-24", line: "Phone", cents: 100 }] });
  assert.deepEqual(rows(), ["Dec 24Phone today$1", "Dec 25Rent tomorrow$1"]);
});

test("a new week without purchases says so, until its first one is loaded", () => {
  const { run, see } = page("2026-12-25T07:20:00");
  const week = { left_cents: 51700, pay_cents: 74000, share_cents: 0, topup_cents: 0, paycheck: null };
  const at = (through, cents) => {
    see("price").value = "";
    run("hero(v)", { week, season: null, weekly_pay_cents: 74000, left_week_cents: 51700, spending: { through, periods: [{ from: "2026-12-25", to: "2026-12-31", everyday_cents: cents }] } });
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
  assert.deepEqual(lines(), ["Sun, Dec 20$30Grand Theater Entertainment$25", "Kiosk Dining out$5", "Sat, Dec 19Diner Dining out$20", "Fri, Dec 18Cafe Dining out$10"], "a button for one more row would be as tall as the row");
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
  assert.deepEqual(see("day-list").children.map((x) => x.textContent), ["LLate New Sat, Dec 19$10", "Mon, Dec 21DDiner $10", "Sun, Dec 20OOld $10"]);
});

test("a purchase is found by store or category, with its total, and Escape goes back", () => {
  const { run, see } = page("2026-12-20T09:00:00"), buy = (date, name, cents, category, covered = false) => ({ date, name, cents, category, covered });
  const month = { label: "This month", from: "2026-12-01", to: "2026-12-31", cents: 0, covered_cents: 0, everyday_cents: 0, days: Array(31).fill(0), categories: [], before: null, purchases: [buy("2026-12-19", "RIDE EATS", 2000, "Dining out"), buy("2026-12-18", "Cafe", 500, "Coffee")] };
  const s = { through: "2026-12-20", periods: [null, null, month, { from: "2026-11-01", purchases: [buy("2026-11-05", "Ride Eats", 1550, "Dining out")] }] };
  run("period(v[0], v[1])", [month, s]);
  const type = (t) => { see("find").value = t; see("find").oninput(); return [see("day-pick").textContent, see("day-list").children.map((x) => x.textContent)]; };
  assert.deepEqual(type(" ride "), ["2 purchases, $35.50", ["Sat, Dec 19Ride Eats Dining out$20", "Thu, Nov 5Ride Eats Dining out$15.50"]]);
  assert.equal(type("coffee")[0], "1 purchase, $5");
  assert.deepEqual(type("zzz"), ["0 purchases, $0", ["None with that name."]]);
  assert.equal(type("")[0], "Latest purchases");
  type("ride");
  see("find").onkeydown({ key: "Escape" });
  assert.deepEqual([see("day-pick").textContent, see("find").value], ["Latest purchases", ""]);
  type("ride");
  see("big").onclick();
  assert.deepEqual([see("big").textContent, see("day-list").children.map((x) => x.textContent)], ["Newest first", ["Ride Eats Sat, Dec 19, Dining out$20", "Ride Eats Thu, Nov 5, Dining out$15.50"]]);
  assert.deepEqual([type("")[0], see("day-list").children[0].textContent], ["Largest purchases", "Ride Eats Sat, Dec 19, Dining out$20"], "the order stays when the search is emptied");
  see("big").onclick();
  assert.deepEqual([see("day-pick").textContent, see("big").textContent], ["Latest purchases", "Largest first"]);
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

test("the shopping list shows a change at once, takes back one that fails, and the newest change wins", async () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const item = (id, name, cents, done = false, at = 1) => ({ id, name, cents, done, at });
  const b = { week: { left_cents: 10000 }, spending: { through: "2026-12-20", periods: [{ from: "2026-12-18", to: "2026-12-24", everyday_cents: 4000 }] } };
  run("globalThis.budgetPeekHosted = () => {}; globalThis.crypto = { randomUUID: () => `id-${Math.random()}` }; S.view = v; keepFocus = () => () => {}; shopping(v.budget)", { budget: b, list: [item("a", "Soap", 500), item("b", "Rice", null)] });
  assert.equal(see("list-add").hidden, true, "the web copy without a way to send only shows it");
  run("globalThis.sent = []; globalThis.budgetPeekSend = { send: async (x) => { if (globalThis.fail) throw new Error('There is no connection. Nothing was changed.'); sent.push(x); } }; shopping(v)", b);
  assert.equal(see("list-add").hidden, false);
  assert.equal(see("list-count").textContent, "2 to buy");
  assert.equal(see("list-sum").textContent, "Total $5 For 1 of 2 items. It would leave $55 this week.");
  const going = run("change([{ ...listed()[0], done: true }], '')");
  assert.equal(see("list-count").textContent, "1 to buy", "before it was sent");
  assert.equal(await going, true);
  assert.deepEqual(JSON.parse(run("JSON.stringify(sent.map((x) => x.items))")), [[{ id: "a", name: "Soap", cents: 500, done: true, gone: false }]]);
  run("globalThis.fail = true");
  assert.equal(await run("change([{ ...listed()[1], gone: true }], '')"), false);
  assert.match(see("list").textContent, /Rice/);
  assert.match(see("list-said").textContent, /no connection/);
  // The computer has a newer one of the same item, and an older change does not cover it.
  run("S.view.list = v; shopping(S.view.budget)", [item("a", "Soap", 7000, false, Date.now() + 1e12), item("b", "Rice", null)]);
  assert.equal(see("list-sum").textContent, "Total $70 For 1 of 2 items. That is $10 more than what is left this week.");
  run("shopping(v)", { ...b, week: { left_cents: 3000 } });
  assert.equal(see("list-sum").textContent, "Total $70 For 1 of 2 items. Nothing is left this week.", "the week was over before the list");
});

test("a name that is on the list already is not added twice", () => {
  const { run } = page("2026-12-20T09:00:00");
  run("globalThis.crypto = { randomUUID: () => 'new' }; S.view = v", { list: [{ id: "a", name: "Soap", cents: 500, done: false, at: 1 }, { id: "b", name: "Rice", cents: null, done: true, at: 1 }] });
  const add = (name, cents = 0) => { const [x, words] = JSON.parse(run("JSON.stringify(adding(...v))", [name, cents])); return [x && [x.id, x.name, x.cents, !!x.done], words]; };
  assert.deepEqual(add("Beans", 120), [["new", "Beans", 120, false], "Beans is on the list."]);
  assert.deepEqual(add("soap"), [null, "Soap is already on the list."]);
  assert.deepEqual(add("SOAP", 450), [["a", "Soap", 450, false], "Soap is already on the list. Its price is now $4.50."]);
  assert.deepEqual(add("rice"), [["b", "Rice", null, false], "Rice is back on the list."]);
});

test("an item's stores are lowest per ounce first, or lowest price when a size is missing", () => {
  const { run, see } = page("2026-12-20T09:00:00"), id = "a";
  const offer = (store, cents, size, unit = "fl oz") => ({ store, title: "", cents, size, unit: size ? unit : "", url: "javascript:x", note: "", on: "2026-12-19" });
  const show = (...o) => { run("S.view = v; shopping(v.budget)", { budget: { spending: null }, list: [{ id, name: "Soap", cents: null, done: false, at: 1 }], prices: { [id]: o } }); return see("list").textContent; };
  assert.match(show(offer("Small", 449, 18), offer("Big", 699, 38)), /Lowest: Big, \$0\.18 per fl ozBigLowestseen Dec 19\$6\.99\$0\.18 per fl ozUseSmallseen/);
  assert.match(show(offer("Big", 699, 38), offer("Small", 449, null)), /Lowest: Small, \$4\.49Small/, "no size, so no price per ounce to compare");
  assert.match(show(offer("Big", 699, 38), offer("Small", 449, 1, "lb")), /Lowest: Small, \$4\.49Small/, "different units");
  assert.match(show(offer("Bulk", 199, 100)), /^SoapBulk, \$1\.99Bulkseen Dec 19\$1\.99\$0\.020 per fl ozUseStorePriceSize, optionalAdd priceNameRemove from the list$/);
  assert.equal(show(), "SoapStorePriceSize, optionalAdd priceNameRemove from the list");
});

test("a price typed at a store is compared at once, takes the place of an unconfirmed one there, and comes off again", async () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const o = (store, cents, size, x = {}) => ({ store, title: "", cents, size, unit: "fl oz", url: "", note: "", on: "2026-12-19", ...x });
  const item = { id: "a", name: "Soap", cents: null, done: false, at: 1 };
  run("keepFocus = () => () => {}; globalThis.sent = []; globalThis.crypto = { randomUUID: () => `id-${Math.random()}` }; globalThis.budgetPeekHosted = () => {}; globalThis.budgetPeekSend = { send: async (x) => { if (globalThis.fail) throw new Error('There is no connection. Nothing was changed.'); sent.push(x); } }; S.view = v; shopping(v.budget)", { budget: { spending: null }, list: [item], prices: { a: [o("Near", 600, 12), o("Far", 500, 12, { unconfirmed: true })] } });
  const first = () => see("list").textContent;
  assert.match(first(), /Lowest: Near, \$0\.50/, "an unconfirmed one is never the lowest");
  assert.deepEqual([...run("[sized('12 FL OZ', ''), sized('12', 'fl oz'), sized('', 'oz'), sized('12', ''), sized('big', 'oz'), sized('0 oz', '')]")].map((x) => x && [x.size, x.unit]), [[12, "fl oz"], [12, "fl oz"], [null, ""], null, null, null]);
  await run("tell(listed()[0], { store: 'far', cents: 480, size: 12, unit: 'fl oz' }, 'ok')");
  assert.match(first(), /Lowest: far, \$0\.40 per fl oz/);
  assert.doesNotMatch(first(), /not confirmed/);
  await run("tell(listed()[0], { store: 'Far', cents: 720, size: 12, unit: 'fl oz' }, 'ok')");
  assert.match(first(), /Lowest: Near, \$0\.50 per fl oz.*Far.*\$7\.20/, "the newest one from a store counts");
  assert.doesNotMatch(first(), /\$4\.80/);
  await run("globalThis.fail = true; tell(listed()[0], { store: 'Far', cents: null }, 'ok')");
  assert.match(first(), /\$7\.20/, "one that was not sent is taken back");
  assert.match(see("list-said").textContent, /no connection/);
  await run("globalThis.fail = false; tell(listed()[0], { store: 'Far', cents: null }, 'ok')");
  assert.doesNotMatch(first(), /\$7\.20/);
  assert.equal(run("sent").length, 3);
});

test("a set shows what it saves while all its items are to buy, and counts once in the total", async () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const o = (store, cents) => ({ store, title: "", cents, size: null, unit: "", url: "", note: "", on: "2026-12-19" });
  const item = (id, name, done = false) => ({ id, name, cents: null, done, at: 1 });
  const show = (cents, list, prices) => run("S.lists = []; S.view = v; shopping(v.budget)", { budget: { spending: null }, list, prices, sets: [{ items: ["a", "b"], offers: cents.map((c) => o(`Shop ${c}`, c)) }] });
  const two = [item("b", "Good Hair conditioner"), item("a", "Good Hair shampoo")], apart = { a: [o("X", 700), o("Y", 650)], b: [o("X", 601)] };
  const sets = () => see("list-sets").children.filter((x) => !/^Show/.test(x.textContent)).map((x) => x.textContent);
  show([1200, 1301, 1251], two, apart);
  assert.deepEqual(sets().map((x) => x.replace("seen Dec 19", "|")), ["Set at Shop 1200Good Hair shampoo and conditioner$0.51 less than the lowest prices apart|$12Use",
    "Set at Shop 1251Good Hair shampoo and conditionerThe same as the lowest prices apart|$12.51Use", "Set at Shop 1301Good Hair shampoo and conditioner$0.50 more than the lowest prices apart|$13.01Use"]);
  run("globalThis.budgetPeekSend = { send: async () => ({}) }; globalThis.crypto = { randomUUID: () => 'x' }; keepFocus = () => () => {}");
  await see("list-sets").children[0].children[2].onclick();
  assert.equal(see("list-sum").textContent, "Total $12 ");
  assert.match(sets()[0], /In total$/);
  run("S.lists = []; S.view.sets[0].offers = v; shopping(S.view.budget)", [{ ...o("Rumor", 900), unconfirmed: true }, { ...o("Over", 800), until: "2026-12-19" }, { ...o("Sale", 1100), until: "2026-12-20" }]);
  assert.deepEqual(sets().map((x) => x.slice(0, 13)), ["Set at SaleGo", "Set at RumorG"], "a sale counts on its last day, and an unconfirmed price stands last");
  assert.match(sets()[1], /not confirmed at the store/);
  show([1200], two, { a: apart.a });
  assert.doesNotMatch(sets()[0], /apart/, "one price is missing, so there is nothing to compare with");
  for (const list of [[two[0]], [two[0], item("a", "Good Hair shampoo", true)]]) { show([1200], list, apart); assert.equal(see("list-sets").hidden, true); }
  for (const [c, a] of [[1001, [3, 3]], [100, [0, 5]], [1297, [697, 697]]]) assert.equal(run("split(v[0], v[1]).reduce((n, x) => n + x, 0)", [c, a]), c);
});

test("the cheapest trip counts the gas for the whole loop, and one more stop only when it saves more than that", () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const o = (store, cents, x = {}) => ({ store, title: "", cents, size: null, unit: "", url: "", note: "", on: "2026-12-19", ...x });
  const list = ["a", "b"].map((id) => ({ id, name: { a: "Soap", b: "Rice" }[id], cents: null, done: false, at: 1 }));
  // A line of road: the start at 0, Near at 1 mile, Far at 3 miles.
  const at = [0, 1, 3], miles = at.map((x) => at.map((y) => Math.abs(x - y)));
  const trip = (gas) => ({ car: "", mpg: 30, gas, gas_on: "2026-12-20", gas_from: "", places: [{ store: "Near", at: "" }, { store: "Far", at: "" }], miles, minutes: miles.map((r) => r.map((m) => m * 3)) });
  const show = (gas, prices, sets = []) => { run("S.view = v; shopping(v.budget)", { budget: { spending: null }, list, prices, sets, trip: trip(gas) }); return see("trip").hidden ? "" : see("trip").textContent; };
  const p = { a: [o("Near", 500), o("Far", 440)], b: [o("Near", 300), o("Far", 290)] };
  // Near alone: $8 and 2 miles, 20 cents of gas at $3. Far alone: $7.30 and 6 miles, 60 cents.
  assert.match(show(3, p), /^Cheapest trip: Far\$7\.90 with \$0\.60 of gas.*6\.0 miles there and back, 18 min.*Next: Near, \$8\.20 with gas, 12 min less driving\./);
  assert.match(show(9, p), /^Cheapest trip: Near\$8\.60 with \$0\.60 of gas.*Next: Far, \$9\.10/, "the same prices with dearer gas");
  const both = { a: [o("Near", 500), o("Far", 440)], b: [o("Near", 300), o("Far", 900)] };
  assert.match(show(9, both), /^Cheapest trip: Near\$8\.60.*Going to Near and Far saves \$0\.60 on prices and takes \$1\.20 more gas\./);
  assert.match(show(1, both), /^Cheapest trip: Near and Far\$7\.60 with \$0\.20 of gas/);
  assert.match(show(3, { a: [o("Near", 500), o("Far", 1, { ships: true }), o("far", 100, { unconfirmed: true })], b: [o("Near", 300)] }), /^Cheapest trip: Near\$8\.20.*not confirmed at the store: Near,  and Far, : \$4\.60 with gas, \$3\.60 less/);
  assert.match(show(3, p, [{ items: ["a", "b"], offers: [o("Near", 600)] }]), /^Cheapest trip: Near\$6\.20 with/, "a set is one price for both");
  assert.match(show(3, { a: p.a }), /Not counted, with no confirmed price at a store nearby: Rice\./);
  assert.equal(show(3, { a: [o("Elsewhere", 100)] }), "", "no store nearby has a price");
  // A price typed at the store counts for the trip at once.
  run("S.typed = [{ at: 1, price: { item: 'a', store: 'Near', cents: 100, size: null, unit: '', on: '2026-12-20' } }]");
  assert.match(show(3, { a: [o("Far", 440)], b: [o("Near", 300)] }), /^Cheapest trip: Near\$4\.20 with/);
  run("S.typed = []");
  // The week pays for the gas too.
  const week = (left) => { run("S.view = v; shopping(v.budget)", { budget: { week: { left_cents: left }, spending: { through: "2026-12-20", periods: [{ from: "2026-12-18", to: "2026-12-24", everyday_cents: 4000 }] } }, list, prices: p, sets: [], trip: trip(3) }); return see("trip").textContent; };
  assert.match(week(10000), /^Cheapest trip: Far\$7\.90 with \$0\.60 of gas\. It would leave \$52 this week\./);
  assert.match(week(4750), /of gas\. That is \$0\.40 more than what is left this week\./);
  // A store that closed is left out, and comes back.
  show(3, p);
  const press = (what) => { const find = (n) => (typeof n === "string" ? null : n.onclick && n.textContent === what ? n : n.kids.map(find).find(Boolean)); find(see("trip")).onclick(); return see("trip").textContent; };
  run("keepFocus = () => () => {}");
  assert.match(press("Leave out"), /^Cheapest trip: Near\$8\.20.*Left out on this device: Far, \./);
  assert.match(press("Leave out"), /^Left out on this device: Near, ; Far, \. Put back$/, "with none left there is still a way back");
  assert.match(press("Put back"), /^Cheapest trip: Far/);
  run("S.view.trip = null; shopping(S.view.budget)");
  assert.equal(see("trip").hidden, true, "nothing is set");
});

test("a change sent or taken back while the waiting list loads counts once", async () => {
  const { run, see } = page(), made = (id, at, category) => ({ id, at, move: { date: "2026-12-24", name: "Store", cents: 500, category, always: false } });
  run("globalThis.repaint = () => {}; globalThis.budgetPeekSend = { send: async () => ({}) }; S.view = { budget: {} }");
  const goes = () => run("(waits({ date: '2026-12-24', name: 'Store', cents: 500 }) || { move: {} }).move.category");
  const [a, b] = [made("a", 1, "Fuel"), made("b", 2, "Coffee")];
  // Sent first, then the list arrives with it; and the other way round.
  for (const order of [[[b], [a, b]], [[a, b], [b]]]) {
    run("S.waiting = []; S.back.clear()");
    for (const list of order) run("joined(v)", list);
    assert.equal(goes(), "Coffee", "the later one");
    await run("takeBack(v)", b);
    assert.equal(goes(), "Fuel");
    assert.equal(see("sorted").textContent, "Taken back.");
    run("joined(v)", [a, b]);
    assert.equal(goes(), "Fuel", "a late list does not bring it back");
  }
});

test("hiding amounts hides the short ones too", () => {
  const { run } = page();
  assert.equal(run("brief(1234500000)"), "$12.3M");
  run("S.hide = true");
  assert.deepEqual([...run("[brief(1234500000), brief(500), SHORT.format(1200)]")], ["$•••", "$•••", "$•••"]);
});

test("a page left open loads itself again after an update, but not while something is typed", () => {
  const { run, see } = page();
  see("price").value = see("find").value = "";
  const says = (build) => run("updated(v)", { build });
  assert.deepEqual([says("a"), says("a"), says("b")], [false, false, true]);
  see("price").value = "12";
  assert.equal(says("b"), false);
  see("price").value = "";
  assert.equal(says("b"), true, "once the price is gone");
  assert.equal(says(undefined), false, "the web copy has no build");
});

test("the week bars say how many weeks stayed within this week's amount", () => {
  const { run, see } = page();
  const wk = (from, to, cents) => ({ label: "Week", from, to, everyday_cents: cents });
  const weeks = [wk("2026-12-04", "2026-12-10", 60000), wk("2026-12-11", "2026-12-17", 51700), wk("2026-12-18", "2026-12-24", 90000)];
  const go = (left, all = weeks) => { run("globalThis.period = () => {}; S.period = ''; spending(v)", { week: { left_cents: left }, spending: { through: "2026-12-23", periods: [{ ...all[2], label: "This week" }, { ...all[1], label: "Last week" }, { ...wk("2026-12-01", "2026-12-31", 0), label: "This month" }, { ...wk("2026-11-01", "2026-11-30", 0), label: "Last month" }], weeks: all } }); return see("weeks-plan"); };
  assert.equal(go(51700).textContent, "The dashed line is this week's $517. 1 of the last 2 full weeks was within it.");
  assert.equal(see("weeks").children.length, 4, "three bars and the line");
  assert.equal(go(200000).textContent, "2 of the last 2 full weeks were within this week's $2,000.");
  assert.equal(see("weeks").children.length, 3, "a line far above is left out");
  assert.equal(go(-100).hidden, true);
});

test("an open category shows its weeks, and a bill or a single week does not", () => {
  const { run } = page();
  const wk = (from, to, cents) => ({ from, to, categories: cents === null ? [] : [{ name: "Coffee", cents }] });
  const s = (...c) => ({ through: "2026-12-23", weeks: [wk("2026-12-04", "2026-12-10", c[0]), wk("2026-12-11", "2026-12-17", c[1]), wk("2026-12-18", "2026-12-24", c[2])] });
  const text = (c, x) => { const e = run("trend(v[0], v[1])", [c, x]); return e && e.textContent; };
  assert.equal(text({ name: "Coffee" }, s(1000, 2000, 700)), "$15 in an average week, over the last 2 full weeks.$10Dec 4$20$7Dec 18", "the running week is not in the average");
  assert.match(text({ name: "Coffee" }, s(1000, null, 700)), /^\$5 in an average week/, "a week without it counts as nothing");
  assert.equal(text({ name: "Coffee", covered: true }, s(1000, 2000, 700)), null);
  assert.equal(text({ name: "Coffee" }, s(null, null, 700)), null);
});

test("new numbers keep the picked day or the search, and another period starts fresh", () => {
  const { run, see } = page("2026-12-20T09:00:00"), buy = (date, name, cents, covered = false) => ({ date, name, cents, category: "Phone", covered });
  const p = { label: "This week", from: "2026-12-18", to: "2026-12-24", everyday_cents: 1000, covered_cents: 5104, days: [1000, 0, 0, 0, 0, 0, 0], categories: [], before: null, purchases: [buy("2026-12-18", "Cafe", 1000), buy("2026-12-19", "Phone Co", 5104, true)] };
  const s = { through: "2026-12-20", periods: [0, 0, p, { ...p, from: "2026-11-01", purchases: [] }] }, draw = (x = p) => run("period(v[0], v[1])", [x, s]), said = () => see("day-pick").textContent;
  draw();
  for (const key of ["ArrowRight", "ArrowRight"]) see("days").onkeydown({ key, preventDefault() {} });
  assert.equal(said(), "Sat, Dec 19: $0 everyday, $51.04 bills");
  draw();
  assert.match(said(), /^Sat, Dec 19/);
  see("find").value = "cafe";
  see("find").oninput();
  draw();
  assert.deepEqual([said(), see("find").value, see("find-box").hidden], ["1 purchase, $10", "cafe", false]);
  draw({ ...p, from: "2026-12-11", to: "2026-12-17" });
  assert.deepEqual([said(), see("find").value], ["Latest purchases", ""]);
});

test("each month's total stands against the plan, and the plan lists only the bills over their line", () => {
  const { run, see } = page();
  const m = (from, to, cents, categories = []) => ({ from, to, everyday_cents: cents, purchases: [1], categories });
  run("month(v)", { left_month_cents: 100000, monthly_pay_cents: 150000, lines: [{ name: "Phone", category: "Phone", cents: 5000, monthly_cents: 5000, every: 1, status: "set", icon: "", note: "" }], pending: [],
    spending: { through: "2026-12-24", periods: [0, 0, m("2026-12-01", "2026-12-31", 40000, [{ name: "Phone", cents: 9000, merchants: [{ name: "Shop", cents: 4000 }] }]), m("2026-11-01", "2026-11-30", 120000)] } });
  assert.deepEqual(see("plan").children.map((x) => [x.textContent, x.children.length]), [["Phone in December $40 over the plan$90 of $50", 2]]);
  const adds = () => see("month-sub").children.map((x) => x.textContent);
  const plain = ["Pay in an average month$1,500", "Bills\u2212$500", "Left for everyday spending$1,000"];
  assert.deepEqual(adds(), plain, "without three months of purchases only the plan is known");
  for (const [cents, end] of [[80000, ["\u2212$800", "Under the plan$200"]], [120000, ["\u2212$1,200", "Over the plan$200"]]]) {
    run("S.usual = { everyday_cents: v, categories: {}, months: 5 }; month({ left_month_cents: 100000, monthly_pay_cents: 150000, lines: [], pending: [], spending: null })", cents);
    assert.deepEqual(adds(), [...plain, `Spent, average of 5 months${end[0]}`, end[1]]);
  }
  run("S.usual = null");
  const bar = (label, to, cents) => { run("S.monthPlan = 1000; period(v[0], v[1])", [{ label, from: "2026-12-01", to, everyday_cents: cents, days: [], categories: [], before: null, purchases: [{}] }, { through: "2026-12-24", periods: [], weeks: [] }]); return see("month-meter").hidden ? null : [see("month-left").textContent, see("month-of").textContent]; };
  run("globalThis.dayChart = () => {}");
  assert.deepEqual(bar("This month", "2026-12-31", 40000), ["$600 left", "of $1,000 a month"]);
  assert.deepEqual(bar("Last month", "2026-12-20", 120000), ["$200 over the plan", "of $1,000 a month"]);
  assert.deepEqual(bar("Last month", "2026-12-20", 90000), ["$100 under the plan", "of $1,000 a month"]);
  assert.equal(see("month-mark").hidden && see("month-day").hidden, true, "a finished month has no line");
  bar("This month", "2026-12-31", 40000);
  assert.deepEqual([see("month-mark").hidden, see("month-day").textContent], [false, "The line marks Dec 24, day 24 of 31."]);
  assert.equal(bar("This week", "2026-12-27", 40000), null);
});

test("the dates head the total of any period, a picked older week too", () => {
  const { run, see } = page("2026-12-20T09:00:00");
  const p = { label: "Week", from: "2026-11-16", to: "2026-11-22", everyday_cents: 12000, covered_cents: 5000, days: [0, 0, 0, 0, 0, 0, 12000], categories: [], before: null, purchases: [] };
  run("period(v[0], v[1])", [p, { through: "2026-12-20", periods: [] }]);
  assert.deepEqual([see("spend-when").textContent, see("spend-sum").textContent, see("spend-sub").textContent], ["Nov 16 to Nov 22", "$120", "Everyday spending. Bills were another $50."]);
});

test("a new week with nothing in it offers the week before, and one with purchases does not", () => {
  const { run, see } = page("2026-12-21T09:00:00");
  const w = (from, to, cents) => ({ label: "Week", from, to, everyday_cents: cents, covered_cents: 0, days: [cents, 0, 0, 0, 0, 0, 0], categories: [], before: null, purchases: cents ? [{ date: from, name: "Cafe", cents, category: "Coffee" }] : [] });
  const now = { ...w("2026-12-21", "2026-12-27", 0), label: "This week" }, weeks = [w("2026-12-07", "2026-12-13", 500), w("2026-12-14", "2026-12-20", 7900), now];
  run("period(v[0], v[1])", [now, { through: "2026-12-20", periods: [now], weeks }]);
  assert.deepEqual([see("spend-last").hidden, see("spend-last").textContent], [false, "Last weekDec 14 to Dec 20$79"]);
  run("period(v[0], v[1])", [now, { through: "2026-12-22", periods: [now], weeks }]);
  assert.equal(see("spend-last").hidden, true, "purchases are loaded into this week, there are just none");
});

test("from an empty new week, a step back shows the last week and a step forward stays", () => {
  const { run, see } = page("2026-12-21T09:00:00");
  const w = (from, to, cents) => ({ label: "Week", from, to, everyday_cents: cents, covered_cents: 0, days: [cents, 0, 0, 0, 0, 0, 0], categories: [], before: null, purchases: cents ? [{ date: from, name: "Cafe", cents, category: "Coffee" }] : [] });
  const now = { ...w("2026-12-21", "2026-12-27", 0), label: "This week" }, last = { ...w("2026-12-14", "2026-12-20", 7900), label: "Last week" };
  const month = (label) => ({ ...w("2026-12-01", "2026-12-31", 8400), label });
  run("S.period = 'This week'; spending(v)", { spending: { through: "2026-12-20", periods: [now, last, month("This month"), month("Last month")], weeks: [w("2026-11-30", "2026-12-06", 300), w("2026-12-07", "2026-12-13", 500), w("2026-12-14", "2026-12-20", 7900)] } });
  run("S.step(1)");
  assert.equal(see("spend-when").textContent, "Dec 21 to Dec 27");
  see("spend-last").focus = see("spend-when").focus = () => {};
  see("spend-last").onclick();
  assert.deepEqual([see("spend-when").textContent, see("spend-sum").textContent, see("spend-last").hidden], ["Dec 14 to Dec 20", "$79", true]);
});

test("looking up a store lists its purchases from both months", () => {
  const { run, see } = page("2026-12-20T09:00:00"), buy = (date, name, cents) => ({ date, name, cents, category: "Groceries" });
  const p = { label: "This week", from: "2026-12-14", to: "2026-12-20", everyday_cents: 1000, days: [1000, 0, 0, 0, 0, 0, 0], categories: [], before: null, purchases: [buy("2026-12-14", "Corner Market", 1000)] };
  run("period(v[0], v[1])", [p, { through: "2026-12-20", periods: [p, p, p, { ...p, from: "2026-11-01", to: "2026-11-30", purchases: [buy("2026-11-09", "Corner Market", 2500), buy("2026-11-10", "Cafe", 400)] }] }]);
  see("day-pick").focus = see("day-pick").scrollIntoView = () => {};
  run("S.look('Corner Market')");
  assert.deepEqual([see("day-pick").textContent, see("find").value, see("find-box").hidden], ["2 purchases, $35", "Corner Market", false]);
});

test("an opened purchase says how often its store was used, and only when that is more than once", () => {
  const { run, see } = page("2026-12-20T09:00:00"), buy = (date, name, cents, more) => ({ date, name, cents, category: "Groceries", ...more });
  const p = { from: "2026-12-01", to: "2026-12-31", purchases: [buy("2026-12-14", "Corner Market", 1000), buy("2026-12-15", "Corner Market", 300, { of: 500 }), buy("2026-12-15", "Corner Market", 200, { of: 500, cut: true })] };
  run("S.view = v", { sorts: ["Groceries"], budget: { spending: { through: "2026-12-20", periods: [p, p, p, { ...p, from: "2026-11-01", purchases: [buy("2026-11-09", "Corner Market", 2500), buy("2026-11-10", "Cafe", 400)] }] } } });
  see("find").value = "";
  const says = (name) => run("often(v)", buy("2026-12-14", name, 1000))?.textContent ?? null;
  assert.equal(says("Corner Market"), "3 purchases since Nov 1, $40 See them", "two parts of one purchase count once");
  assert.equal(says("Cafe"), null);
  assert.equal(says("Groceries"), null, "a name that is only a category is no store");
  see("find").value = "corner market";
  assert.equal(says("Corner Market"), null, "its list is already open");
});

test("the first week of a month opens with a recap of the one before, until it is put away", () => {
  const cat = (name, cents, covered = false) => ({ name, cents, covered }), kept = {};
  const week = (from, to) => ({ from, to, everyday_cents: 4000, purchases: [], categories: [], before: null });
  const old = { from: "2026-12-01", to: "2026-12-31", everyday_cents: 90000, purchases: [{}], categories: [cat("Groceries", 50000), cat("Phone", 9000, true)], before: { everyday_cents: 100000, categories: { Groceries: 20000, Phone: 100 } } };
  const b = { week: { left_cents: 5000 }, left_month_cents: 120000, lines: [{ category: "Phone" }], spending: { through: "2027-01-01", periods: [week("2027-01-01", "2027-01-07"), week("2026-12-25", "2026-12-31"), { from: "2027-01-01", to: "2027-01-31", purchases: [] }, old] } };
  const on = (now, x = b) => { const p = page(now, kept); p.run("recap(v)", x); return p.see("recap-month").hidden ? null : p; };
  const p = on("2027-01-01T09:00:00");
  assert.equal(p.see("recap-month-h").textContent, "December recap");
  assert.deepEqual(p.see("recap-month-rows").children.map((x) => x.textContent), ["Spent$900$100 less than the month before", "The plan for a month$1,200$300 under", "Biggest changeGroceries$300 more"]);
  assert.ok(on("2027-01-07T09:00:00"));
  assert.equal(on("2027-01-08T09:00:00"), null, "a week later");
  assert.equal(on("2027-01-01T09:00:00", { ...b, spending: { ...b.spending, through: "2026-12-30" } }), null, "the last day is not loaded");
  p.see("main").focus = () => {};
  p.see("recap-month-done").onclick();
  assert.equal(on("2027-01-02T09:00:00"), null, "put away");
});
