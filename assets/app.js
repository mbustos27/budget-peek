// budget-peek window: the plan, the dated bills, and what starts the page.
"use strict";

async function api(method, path, body) {
  let r;
  try {
    r = await fetch(path, { method, headers: { "X-Budget-Peek": "1" }, ...(body ? { body: JSON.stringify(body) } : {}) });
  } catch (_) {
    throw new Error("The window's server is not running. `peek ui` starts it.");
  }
  let v = {};
  try { v = await r.json(); } catch (_) { /* not JSON */ }
  if (!r.ok || v.error) throw new Error(v.error || `The window answered ${r.status}.`);
  return v;
}

/** What this month's purchases in a bill's category hold, or null. */
function took(b, l) {
  const c = b.spending && l.category && b.spending.periods[2].categories.find((x) => x.name.toLowerCase() === l.category.toLowerCase());
  return c || null;
}

/** A row that opens: its name on the left, what it holds on the right. */
const fold = (summary, name, holds) => summary.replaceChildren(el("span", { text: name }), " ", el("span", { class: "tag", text: holds }));

/** The page's own drawing for a bill it knows, and the bill's own icon for any other. */
const BILLS = [[/insur/, "insurance"], [/card|credit|payoff/, "cash"], [/phone|mobile/, "phone"], [/rent|mortgage|home|house/, "housing"], [/loan|school|tuition|student/, "education"], [/subscri/, "subscriptions"], [/car\b|auto/, "car"]];
function billIcon(l) {
  const known = [l.category, l.name].map((n) => (n || "").toLowerCase()).find((n) => n in ICONS) || (BILLS.find(([r]) => r.test(l.name.toLowerCase())) || [])[1];
  return known ? icon(known) : l.icon;
}

/** What the plan leaves for everyday spending, over what the last two months really took. */
function month(b) {
  // Whole dollars that add up: what is left is never rounded up.
  const plan = Math.floor(b.left_month_cents / 100), pay = Math.floor(b.monthly_pay_cents / 100), s = b.spending;
  // The months that are over say what everyday spending really took.
  const u = S.usual, spent = u && Math.round(u.everyday_cents / 100), rest = plan - spent;
  sums($("month-sub"), [["Pay in an average month", pay * 100], ["Bills", (plan - pay) * 100], ["Left for everyday spending", plan * 100, true],
    ...(u ? [[`Spent, average of ${u.months} months`, -spent * 100], [rest < 0 ? "Over the plan" : "Under the plan", Math.abs(rest) * 100, true]] : [])]);
  const row = (name, cents, limit) => {
    const n = Math.round(cents / 100);
    return { name, n, limit, tag: n > limit ? `${F0.format(n - limit)} over the plan` : "" };
  };
  // Each month's own bar stands under its total.
  const rows = [
    // A bill's category that took more this month than its line sets aside.
    ...b.lines.map((l) => ({ l, c: took(b, l) })).filter((x) => x.c && x.c.cents > x.l.cents * 1.1).map((x) => {
      const r = row(`${x.l.name} in ${monthName(s.periods[2].from)}`, x.c.cents, Math.round(x.l.cents / 100)), big = x.c.merchants[0];
      // One purchase larger than the whole line explains the difference.
      if (big.cents > x.l.cents) r.tag += `, includes ${calm(big.name)} ${dollars(big.cents)}${big.cents > x.c.cents ? ", less money back" : ""}`;
      return r;
    })];
  $("plan").replaceChildren(...rows.map((r) => el("li", {},
    el("span", {}, r.name, " ", r.tag ? el("span", { class: "tag", text: r.tag }) : null), el("span", { class: "num" }, el("b", { text: F0.format(r.n) }), ` of ${F0.format(r.limit)}`))));

  $("bills-box").hidden = !b.lines.length;
  fold($("bills-h"), "All bills", `${F0.format(pay - plan)} a month`);
  $("bills").replaceChildren(...b.lines.map((l) => {
    const c = took(b, l);
    const tag = [l.every > 1 ? `${exact(l.cents)} ${every(l.every)}` : "", l.status !== "set" ? STATUS[l.status] : "", c == null ? "" : `${dollars(c.cents)} in ${monthName(s.periods[2].from)}`, l.note].filter(Boolean).join(". ");
    return el("li", { class: "buy" }, el("span", { class: "chip", "aria-hidden": "true" }, billIcon(l) || l.name.slice(0, 1)), el("span", {}, l.name, tag ? el("span", { class: "tag line", text: tag }) : null),
      el("span", { class: "num", text: dollars(l.monthly_cents) }));
  }));
  const p = b.left_week_without_pending_cents;
  $("without").textContent = p == null ? "" : `Without ${b.pending.join(" and ")}: ${floor(p - b.left_week_cents)} more each week.`;
}

/** The last charge of each subscription, and what changed, from this month's and last month's purchases. */
/** The day after a date, which is the first of the next month when the date ends one. */
function day1(iso) {
  const d = new Date(iso + "T12:00:00");
  d.setDate(d.getDate() + 1);
  return d.toLocaleDateString("en-CA");
}

function subscriptions(b) {
  const s = b.spending, by = new Map();
  const sub = (x) => /^subscriptions?$/i.test(x.category) && x.cents > 0;
  for (const x of s ? [...s.periods[3].purchases, ...s.periods[2].purchases].filter(sub) : []) by.set(x.name, [...(by.get(x.name) || []), x]);
  const before = s && s.periods[3], month = before && monthName(before.from);
  // Last month counts only when the purchases go back to its first week.
  const whole = !!before && before.purchases.some((x) => Number(x.date.slice(8)) <= 7);
  const rows = [...by.values()].map((all) => {
    all.sort((x, y) => x.date.localeCompare(y.date));
    const last = all[all.length - 1], old = all.filter((x) => x.date <= before.to), now = all.filter((x) => x.date > before.to);
    // One charge in each month is a price that can be compared. Several are different things.
    const d = old.length === 1 && now.length === 1 ? last.cents - old[0].cents : 0;
    // A charge in the first days of a month can be the one that fell just before last month.
    const fresh = whole && !old.length && Number(last.date.slice(8)) > 3;
    return { last, times: (now.length ? now : old).length, due: !now.length, up: d > 0 || fresh, note: d ? `${exact(Math.abs(d))} ${d > 0 ? "more" : "less"} than in ${month}` : fresh ? `no charge in ${month}` : "" };
  }).sort((x, y) => y.last.cents - x.last.cents);
  const changed = rows.filter((x) => x.up).length;
  $("subs-box").hidden = !rows.length;
  // Two months are only told apart when all of the last one is here.
  $("subs-sum").hidden = !whole || !rows.length;
  if (whole) {
    const sum = (p) => p.purchases.filter((x) => /^subscriptions?$/i.test(x.category)).reduce((n, x) => n + x.cents, 0), here = monthName(day1(before.to)), due = rows.filter((x) => x.due);
    $("subs-sum").textContent = `${exact(sum(s.periods[2]))} so far in ${here}, ${exact(sum(before))} in ${month}.${due.length ? ` ${due.length} charged in ${month} ${due.length === 1 ? "has" : "have"} no charge in ${here} yet, ${exact(due.reduce((n, x) => n + x.last.cents, 0))}.` : ""}`;
  }
  fold($("subs-h"), "Subscriptions", `${rows.length}, ${changed ? "" : "last charges "}${dollars(rows.reduce((n, x) => n + x.last.cents, 0))}${changed ? `, ${changed} new or higher` : ""}`);
  $("subs").replaceChildren(...rows.map(({ last: x, times, note, up }) => el("li", { class: "buy" }, el("span", { class: "chip", "aria-hidden": "true", text: calm(x.name).slice(0, 1) }), el("span", {}, calm(x.name), " ", el("span", { class: "tag", text: `last charge ${day(x.date)}${times > 1 ? `, ${times} in ${monthName(x.date)}` : ""}` }),
    note ? el("span", { class: "tag line" + (up ? " up" : ""), text: note }) : null), el("span", { class: "num", text: exact(x.cents) }))));
}

/** How far off a date is, in the words people use. */
function away(iso) {
  const n = Math.round((new Date(iso + "T12:00:00") - new Date(today() + "T12:00:00")) / 864e5);
  return n === 0 ? "today" : n === 1 ? "tomorrow" : `in ${n} days`;
}

/** What is dated from today on, soonest first. The next paycheck stands among the bills, so what comes before it and after it shows. */
function ahead(b) {
  const now = today(), pay = b.payday ? [{ date: b.payday.date, line: "Paycheck", cents: b.weekly_pay_cents, pay: true }] : [];
  return [...pay, ...b.upcoming].filter((u) => u.date >= now).sort((x, y) => x.date.localeCompare(y.date));
}

function soon(b) {
  const all = ahead(b);
  capped($("soon"), all.map((u) =>
    el("li", {}, el("time", { datetime: u.date, class: u.pay ? "tile pay" : "tile" }, day(u.date).split(" ")[0], " ", el("b", { text: day(u.date).split(" ")[1] })),
      el("span", {}, u.line, " ", el("span", { class: "tag", text: away(u.date) + (u.pay ? (b.season ? ", the usual amount" : ", the average amount") : "") })),
      el("span", { class: u.pay ? "num pay" : "num", text: `${u.pay ? "+" : ""}${exact(u.cents)}` }))), 3 + all.filter((u) => u.pay).length, "No dated bills.");
  subscriptions(b);
  const p = b.payoff;
  if (!p) return void ($("payoff-end").textContent = "");
  const n = p.payments.length, last = n && p.payments[n - 1].date;
  const paid = p.balance_cents <= 0 ? `${p.balance_name} has nothing owed.` : n ? `${p.balance_name} is paid off ${day(last, true)}, after ${n} ${n === 1 ? "payment" : "payments"}.` : `${exact(p.balance_cents)} owed on ${p.balance_name}.`;
  const rest = p.left_at_end_cents > 0 ? ` ${exact(p.left_at_end_cents)} would still be owed then.` : "";
  $("payoff-end").textContent = `${paid} The promo rate ends ${p.ends_estimate ? "about " : ""}${day(p.ends, true)}.${rest}`;
}

/** New numbers rebuild the lists. Puts the keyboard back on the same button or category afterwards. */
function keepFocus() {
  const at = document.activeElement, box = at && at.closest("#out [id]");
  if (!box || at === box) return () => {};
  const name = (e) => (e.querySelector(".cat-name") || e).textContent;
  const was = name(at), tag = at.tagName, all = () => [...box.querySelectorAll(tag)];
  const n = all().indexOf(at);
  return () => { const e = (was && all().find((x) => name(x) === was)) || all()[n]; if (e) e.focus({ preventScroll: true }); };
}

/** A page left open through an update has the old look. It loads itself again, but not while something is typed. */
function updated(v) {
  if (!v.build) return false;
  const old = S.build && S.build !== v.build;
  if (!old) S.build = v.build;
  return !!old && !$("price").value && !$("find").value && !$("list-name").value && !S.drafts.size && !$("settings").open;
}

function draw(v) {
  if (updated(v)) return location.reload();
  const now = JSON.stringify(v);
  status("");
  $("wait").hidden = true;
  $("empty").hidden = !!v.budget;
  $("sample").hidden = !v.sample;
  $("out").hidden = !v.budget;
  if (now === S.shown) return;
  if (!S.shown) {
    document.documentElement.classList.add("first");
    setTimeout(() => document.documentElement.classList.remove("first"), 2500);
  }
  S.view = v;
  $("version").textContent = v.version || "";
  const b = v.budget;
  if (!b) return;
  // Only the days of the last two visits are kept, so the marks stay for the whole day.
  if (!v.sample && !S.since) {
    const [last, before] = (kept("visits") || "").split(" ");
    if (last !== today()) kept("visits", `${today()} ${last || ""}`.trim());
    S.since = (last === today() ? before : last) || null;
  }
  const back = keepFocus();
  sky(b);
  S.shown = now;
  paint(b);
  back();
  if (globalThis.budgetPeekSend) globalThis.budgetPeekSend.waiting().then((all) => {
    if (S.view !== v) return;
    const lists = all.filter((x) => x.items && !S.lists.some((l) => l.id === x.id));
    const typed = all.filter((x) => x.price && !S.typed.some((t) => t.id === x.id));
    S.lists = [...S.lists, ...lists].sort((a, b) => a.at - b.at);
    S.typed = [...S.typed, ...typed].sort((a, b) => a.at - b.at);
    if (lists.length || typed.length) relist();
    const split = all.filter((x) => x.split && !S.splits.some((c) => c.id === x.id));
    if (split.length) S.splits = [...S.splits, ...split].sort((a, b) => a.at - b.at);
    if ((joined(all.filter((x) => x.move)) || split.length) && !S.sorting) repaint();
  }).catch(() => {});
}

function paint(b) {
  b = sorted(b);
  hero(b); pot(b); payday(b); recap(b); balances(b); shopping(b); spending(b); month(b); soon(b);
}

/** The categories a tapped purchase can go to. Null where the page cannot change anything. */
const sorts = () => (S.view && !S.view.sample && S.view.sorts) || null;

/** A hidden store shows a category, or "Private", in place of its name. That name stands for several stores. */
const nameless = (x) => x.name === "Private" || (sorts() || []).includes(x.name);

/** On the web copy a change waits for the computer that makes the budget. This finds the one that waits for a purchase. */
const waits = (x) => (x.cut ? undefined : S.waiting.findLast(({ move: m }) => m.name === x.name && ((m.always && !nameless(x)) || (m.date === x.date && m.cents === (x.of ?? x.cents)))));

/** The newest waiting split of each purchase. */
const cuts = () => [...S.splits.reduce((m, { split: c }) => m.set(`${c.date} ${c.cents} ${c.name}`, c), new Map()).values()];

/** The budget with the waiting changes made, so the page counts them before the computer does. Same sums as spend.rs. */
function sorted(b) {
  const split = cuts();
  if ((!S.waiting.length && !split.length) || !b.spending) return b;
  const v = JSON.parse(JSON.stringify(b)), s = v.spending, all = [...s.periods, ...s.weeks];
  const bills = new Set(all.flatMap((p) => p.purchases).filter((x) => x.covered).map((x) => x.category.toLowerCase()));
  for (const l of v.lines || []) if (l.category) bills.add(l.category.toLowerCase());
  const group = (rows, of) => rows.reduce((m, x) => m.set(of(x), [...(m.get(of(x)) || []), x]), new Map());
  const sum = (rows) => rows.reduce((n, x) => n + x.cents, 0), most = (a, z) => z.cents - a.cents || (a.name < z.name ? -1 : 1);
  const moved = [], bill = (c) => bills.has(c.toLowerCase());
  for (const p of all) {
    let changed = false;
    // The two months hold every purchase once, for the comparisons below.
    const went = (x, cents, from, to) => { changed = true; if (p === s.periods[2] || p === s.periods[3]) moved.push({ date: x.date, cents, from, to }); };
    const whose = (c) => (x) => x.name === c.name && x.date === c.date && (x.of ?? x.cents) === c.cents;
    // First in one piece, then moved, then split: the order does not matter to the computer either.
    for (const c of split) {
      const part = p.purchases.find((x) => whose(c)(x) && x.cut), rest = p.purchases.find((x) => whose(c)(x) && x.of && !x.cut);
      if (!part || !rest) continue;
      went(rest, part.cents, part.category, rest.category);
      rest.cents = c.cents;
      delete rest.of;
      p.purchases.splice(p.purchases.indexOf(part), 1);
    }
    for (const x of p.purchases) {
      const w = waits(x);
      if (!w || w.move.category === x.category) continue;
      went(x, x.cents, x.category, w.move.category);
      x.category = w.move.category;
      x.covered = bill(x.category);
    }
    for (const c of split.filter((x) => x.part)) {
      const i = p.purchases.findIndex((x) => whose(c)(x) && !x.of), x = p.purchases[i];
      if (!x) continue;
      went(x, c.part, x.category, c.category);
      x.of = c.cents;
      x.cents -= c.part;
      p.purchases.splice(i + 1, 0, { ...x, cents: c.part, category: c.category, covered: bill(c.category), cut: true });
    }
    if (!changed) continue;
    const daily = p.purchases.filter((x) => !x.covered);
    p.everyday_cents = sum(daily);
    p.covered_cents = sum(p.purchases) - p.everyday_cents;
    p.days = p.days.map((_, i) => { const d = new Date(p.from + "T12:00:00Z"); d.setUTCDate(d.getUTCDate() + i); return sum(daily.filter((x) => x.date === d.toISOString().slice(0, 10))); });
    p.categories = [...group(p.purchases, (x) => x.category)].map(([name, rows]) => ({
      name, cents: sum(rows), covered: rows[0].covered,
      merchants: [...group(rows, (x) => x.name)].map(([n, r]) => ({ name: n, cents: sum(r), count: r.length })).sort(most),
    })).sort((a, z) => a.covered - z.covered || most(a, z));
  }
  for (const p of all) for (const x of moved) {
    const w = p.before;
    if (!w || x.date < w.from || x.date > w.to) continue;
    w.everyday_cents += (bill(x.from) ? 0 : -x.cents) + (bill(x.to) ? 0 : x.cents);
    w.categories[x.from] = (w.categories[x.from] || 0) - x.cents;
    w.categories[x.to] = (w.categories[x.to] || 0) + x.cents;
  }
  return v;
}

/** Adds what the host still holds. One sent or taken back while that list was on its way counts once, as it is now. */
function joined(all) {
  const more = all.filter((x) => !S.back.has(x.id) && !S.waiting.some((w) => w.id === x.id));
  S.waiting = [...more, ...S.waiting].sort((a, b) => a.at - b.at);
  return more.length > 0;
}

async function takeBack(it) {
  await globalThis.budgetPeekSend.send({ undo: it.id });
  S.back.add(it.id);
  S.waiting = S.waiting.filter((x) => x.id !== it.id);
  repaint();
  $("sorted").replaceChildren("Taken back.");
}

function repaint() {
  const back = keepFocus();
  S.sorting = null;
  paint(S.view.budget);
  back();
}

async function leave(body, said) {
  const it = await globalThis.budgetPeekSend.send({ move: body });
  joined([it]);
  repaint();
  const undo = el("button", { type: "button", class: "quiet", text: "Undo" });
  undo.addEventListener("click", async () => {
    undo.disabled = true;
    try {
      await takeBack(it);
    } catch (e) { undo.disabled = false; $("sorted").replaceChildren(e.message, " ", undo); }
  });
  $("sorted").replaceChildren(said, " ", undo);
  undo.focus({ preventScroll: true });
}

/** Sends one move, or its undo, and shows the page with it. */
async function move(path, body, said) {
  if (globalThis.budgetPeekSend) return leave(body, `${calm(body.name)} is in ${body.category}.`);
  await api("POST", path, body);
  S.sorting = null;
  await refresh();
  $("sorted").replaceChildren(said, " ");
  if (body) {
    const back = el("button", { type: "button", class: "quiet", text: "Undo" });
    back.addEventListener("click", () => { back.disabled = true; move("/api/unsort", null, "Moved back.").catch((e) => $("sorted").replaceChildren(e.message)); });
    $("sorted").append(back);
    back.focus({ preventScroll: true });
  }
}

/** Splits a purchase, or puts it back together with a part of 0. `back` is the split that undoes it. */
async function cut(body, said, back) {
  sayUnder("day-list");
  if (globalThis.budgetPeekSend) {
    S.splits.push(await globalThis.budgetPeekSend.send({ split: body }));
    repaint();
  } else {
    await api("POST", "/api/split", body);
    S.sorting = null;
    await refresh();
  }
  $("sorted").replaceChildren(said, " ");
  if (!back) return;
  const undo = el("button", { type: "button", class: "quiet", text: "Undo" });
  undo.addEventListener("click", () => { undo.disabled = true; cut(back, "Taken back.").catch((e) => { undo.disabled = false; $("sorted").replaceChildren(e.message, " ", undo); }); });
  $("sorted").append(undo);
  undo.focus({ preventScroll: true });
}

async function refresh() {
  // An open choice stays put; the next look comes 20 seconds later.
  if (S.closed || document.hidden || (S.sorting && S.sorting.isConnected && S.sorting.open)) return;
  try { draw(await api("GET", "/api/budget")); S.good = new Date(); } catch (e) {
    $("wait").hidden = true;
    status(e.message + (S.good ? ` These are the numbers from ${S.good.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" })}.` : ""), true);
    const again = el("button", { type: "button", class: "quiet", text: "Try again" });
    again.addEventListener("click", refresh);
    $("status").append(" ", again);
  }
}

/** The "Who owes you" page, with the look this one has now. It is on another port, so it cannot read the settings kept here. */
const paybackAt = (url) => `${url}?${new URLSearchParams({ back: location.port, theme: localStorage.getItem("budget-peek.theme") || "system", size: localStorage.getItem("budget-peek.size") || "normal", hide: S.hide ? "1" : "" })}`;

/** The bar at the bottom of a phone: each button goes to its card, and the card on screen is marked. */
function tabBar() {
  const all = [...$("tabs").children], mark = (id) => { for (const b of all) if (b.dataset.to === id) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current"); };
  const see = new IntersectionObserver((seen) => { for (const s of seen) if (s.isIntersecting) mark(s.target.id); }, { rootMargin: "-30% 0px -69% 0px" });
  for (const b of all) {
    const card = $(b.dataset.to), behavior = matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
    see.observe(card);
    b.addEventListener("click", () => {
      if (b === all[0]) scrollTo({ top: 0, behavior }); else card.scrollIntoView({ block: "start", behavior });
      const h = card.querySelector("h2");
      h.tabIndex = -1;
      h.focus({ preventScroll: true });
    });
  }
}

/* ---------- prefs, same keys and choices as the other windows ---------- */

function applyPrefs() {
  const root = document.documentElement.dataset;
  const t = localStorage.getItem("budget-peek.theme") || "system";
  const z = localStorage.getItem("budget-peek.size") || "normal";
  if (t === "system") delete root.theme; else root.theme = t;
  if (z === "normal") delete root.size; else root.size = z;
  $("pref-theme").value = t;
  $("pref-size").value = z;
}

document.addEventListener("DOMContentLoaded", () => {
  applyPrefs();
  scene();
  setInterval(scene, 60000);
  const settings = $("settings");
  $("open-settings").addEventListener("click", () => settings.showModal());
  $("settings-done").addEventListener("click", () => settings.close());
  // A tap beside it closes it too.
  settings.addEventListener("click", (e) => { if (e.target === settings) settings.close(); });
  for (const k of ["theme", "size"]) $("pref-" + k).addEventListener("change", (e) => { localStorage.setItem("budget-peek." + k, e.target.value); applyPrefs(); });
  listBox();
  priceBox(() => { if (S.view && S.view.budget) hero(sorted(S.view.budget)); });
  const hide = (on) => {
    S.hide = on;
    $("hide-word").textContent = on ? "Show" : "Hide";
    if (S.view && S.view.budget) { const back = keepFocus(); paint(S.view.budget); back(); }
  };
  tabBar();
  $("hide").addEventListener("click", () => { kept("hide", S.hide ? "" : "1"); hide(!S.hide); });
  hide(kept("hide") === "1");
  swipes();
  if (window.budgetPeekHosted) return window.budgetPeekHosted({ $, draw, status, forget: () => { S.shown = ""; S.view = null; } });
  $("open-payback").hidden = false;
  $("open-payback").addEventListener("click", async () => {
    try {
      const { url } = await api("POST", "/api/payback");
      location.href = paybackAt(url);
    } catch (e) { status(e.message, true); }
  });
  $("close").addEventListener("click", async () => {
    try { await api("POST", "/api/close"); } catch (e) { return status(e.message, true); }
    S.closed = true;
    settings.close();
    $("out").hidden = true;
    status("Closed. `peek ui` opens it again.");
  });
  document.addEventListener("visibilitychange", refresh);
  setInterval(refresh, 20000);
  refresh();
});
