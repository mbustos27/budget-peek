// budget-peek window: the plan, the dated bills, and what starts the page.
"use strict";

async function api(method, path) {
  let r;
  try {
    r = await fetch(path, { method, headers: { "X-Budget-Peek": "1" } });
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

/** What the plan leaves for everyday spending, over what the last two months really took. */
function month(b) {
  // Whole dollars that add up: what is left is never rounded up.
  const plan = Math.floor(b.left_month_cents / 100), pay = Math.floor(b.monthly_pay_cents / 100), s = b.spending;
  $("month-sub").textContent = `An average month: ${F0.format(pay)} of pay, ${F0.format(pay - plan)} of bills.`;
  const row = (name, cents, limit) => {
    const n = Math.round(cents / 100);
    return { name, n, tag: n > limit ? `${F0.format(n - limit)} over the plan` : "" };
  };
  const months = !s ? [] : [s.periods[3], s.periods[2]].filter((p) => p.purchases.length);
  const rows = [{ name: "Left after bills", n: plan, tag: "the plan", plan: true },
    ...months.map((p) => row(`${monthName(p.from)} spending${s.through < p.to ? " so far" : ""}`, p.everyday_cents, plan)),
    // A bill's category that took more this month than its line sets aside.
    ...b.lines.map((l) => ({ l, c: took(b, l) })).filter((x) => x.c && x.c.cents > x.l.cents * 1.1).map((x) => {
      const r = row(`${x.l.name} in ${monthName(s.periods[2].from)}`, x.c.cents, Math.round(x.l.cents / 100)), big = x.c.merchants[0];
      // One purchase larger than the whole line explains the difference.
      if (big.cents > x.l.cents) r.tag += `, includes ${calm(big.name)} ${dollars(big.cents)}${big.cents > x.c.cents ? ", less money back" : ""}`;
      return r;
    })];
  const top = Math.max(1, ...rows.map((r) => r.n));
  $("plan").replaceChildren(...rows.map((r) => el("li", { class: r.plan ? "is-plan" : "" },
    el("span", {}, r.name, " ", r.tag ? el("span", { class: "tag", text: r.tag }) : null), el("b", { class: "num", text: F0.format(r.n) }),
    el("span", { class: "track", "aria-hidden": "true" }, el("i", { vars: { "--h": Math.max(0, r.n) / top } })))));

  $("bills-box").hidden = !b.lines.length;
  $("bills-h").textContent = `All bills, ${F0.format(pay - plan)} a month`;
  $("bills").replaceChildren(...b.lines.map((l) => {
    const c = took(b, l);
    const tag = [l.every > 1 ? `${exact(l.cents)} ${every(l.every)}` : "", l.status !== "set" ? STATUS[l.status] : "", c == null ? "" : `${dollars(c.cents)} in ${monthName(s.periods[2].from)}`, l.note].filter(Boolean).join(". ");
    return el("li", {}, el("span", {}, el("span", { class: "dot", "aria-hidden": "true", text: l.icon }), l.name, tag ? el("span", { class: "tag line", text: tag }) : null),
      el("span", { class: "num", text: dollars(l.monthly_cents) }));
  }));
  const p = b.left_week_without_pending_cents;
  $("without").textContent = p == null ? "" : `Without ${b.pending.join(" and ")}: ${floor(p - b.left_week_cents)} more each week.`;
}

function soon(b) {
  const now = today();
  capped($("soon"), b.upcoming.filter((u) => u.date >= now).map((u) =>
    el("li", {}, el("time", { datetime: u.date, text: day(u.date) }), el("span", { text: u.line }), el("span", { class: "num", text: exact(u.cents) }))), 3, "No dated bills.");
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
  return () => { const e = all().find((x) => name(x) === was) || all()[n]; if (e) e.focus({ preventScroll: true }); };
}

function draw(v) {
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
  const back = keepFocus();
  sky(b);
  S.shown = now;
  paint(b);
  back();
}

function paint(b) {
  hero(b); pot(b); payday(b); recap(b); balances(b); spending(b); month(b); soon(b);
}

async function refresh() {
  if (S.closed || document.hidden) return;
  try { draw(await api("GET", "/api/budget")); } catch (e) { $("wait").hidden = true; status(e.message, true); }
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
  // On a phone the two choices sit at the end of the page, and the numbers come first.
  const phone = matchMedia("(max-width: 34rem)"), bar = $("choices").parentElement;
  const place = () => { if (phone.matches) $("foot-prefs").append($("choices")); else bar.prepend($("choices")); };
  phone.addEventListener("change", place);
  place();
  for (const k of ["theme", "size"]) $("pref-" + k).addEventListener("change", (e) => { localStorage.setItem("budget-peek." + k, e.target.value); applyPrefs(); });
  priceBox(() => { if (S.view && S.view.budget) hero(S.view.budget); });
  const hide = (on) => {
    S.hide = on;
    $("hide").firstChild.data = on ? "Show" : "Hide";
    if (S.view && S.view.budget) { const back = keepFocus(); paint(S.view.budget); back(); }
  };
  $("hide").addEventListener("click", () => { kept("hide", S.hide ? "" : "1"); hide(!S.hide); });
  hide(kept("hide") === "1");
  swipes();
  if (window.budgetPeekHosted) return window.budgetPeekHosted({ $, draw, status, forget: () => { S.shown = ""; S.view = null; } });
  $("close").addEventListener("click", async () => {
    try { await api("POST", "/api/close"); } catch (e) { return status(e.message, true); }
    S.closed = true;
    $("out").hidden = true;
    status("Closed. `peek ui` opens it again.");
  });
  document.addEventListener("visibilitychange", refresh);
  setInterval(refresh, 20000);
  refresh();
});
