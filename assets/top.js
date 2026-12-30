// budget-peek window: the top card, the price check, the recap and the pot.
"use strict";

/** This week's number, or null while the purchases do not reach into the week that is still running. */
function thisWeek(b) {
  const s = b.spending, p = s && s.periods[0];
  if (!p || s.through < p.from || today() > p.to) return null;
  return { start: b.week.left_cents, spent: p.everyday_cents, left: b.week.left_cents - p.everyday_cents };
}

/** Counts to the new number. The first one, and a hidden one, are just shown. */
function roll(to) {
  const from = S.number, show = (c) => { $("left").textContent = c < 0 ? F0.format(Math.max(1, Math.floor(-c / 100))) : floor(c); };
  S.number = to;
  cancelAnimationFrame(S.frame);
  if (from === null || from === to || S.hide || !moving()) return show(to);
  const t0 = performance.now();
  const next = (t) => {
    const x = Math.min(1, Math.max(0, (t - t0) / 450));
    show(x === 1 ? to : from + (to - from) * (1 - (1 - x) ** 3));
    if (x < 1) S.frame = requestAnimationFrame(next);
  };
  S.frame = requestAnimationFrame(next);
}

/** Lines that add up: a name, its cents, and whether it is a result. */
const sums = (box, rows) => box.replaceChildren(...rows.map(([name, cents, sum]) => el("div", sum ? { class: "sum" } : {}, el("dt", { text: name }), el("dd", { class: "num", text: `${cents < 0 ? "\u2212" : ""}${exact(Math.abs(cents))}` }))));

/** How the number at the top is worked out, as lines that add up to it. `more` is a price being tried. */
function source(b, w, more) {
  const k = b.week, z = b.season, c = w && k.paycheck, pot = w ? k.topup_cents + k.share_cents : 0, all = w ? k.pay_cents : b.weekly_pay_cents, start = w ? w.start : b.left_week_cents;
  const pay = !c ? (z ? "The usual check" : "Average pay in a week")
    : z && c.cents > k.pay_cents - k.share_cents ? `The usual part of the ${exact(c.cents)} paycheck, ${day(c.date)}`
    : `Paycheck, ${day(c.date)}`;
  const left = start - (w ? w.spent : 0) - more;
  return [[pay, all - pot], pot ? ["From the pot", pot] : null, ["Bills, one week's part", start - all],
    ...(w ? [["This week's amount", start, true], ["Spent so far", -w.spent], more ? ["If I buy this", -more] : null] : []),
    [!w ? "Left each week" : left < 0 ? "Over this week" : "Left this week", w && left < 0 ? -left : left, true]].filter(Boolean);
}

/** The pig follows the week: a smile, worried under a fifth of it, half asleep once it is over. */
const mood = (start, left) => (left < 0 ? "sleepy" : left < start / 5 ? "worried" : "happy");

/** The sky follows the clock, and the season follows the month. Summer time in January means the southern half of the world. */
function scene(now = new Date()) {
  const h = now.getHours(), y = now.getFullYear(), root = document.documentElement.dataset;
  const south = new Date(y, 0, 1).getTimezoneOffset() < new Date(y, 6, 1).getTimezoneOffset();
  root.time = h < 5 || h >= 20 ? "night" : h < 10 ? "morning" : h < 17 ? "day" : "evening";
  root.season = ["winter", "spring", "summer", "autumn"][Math.floor(((now.getMonth() + 1 + (south ? 6 : 0)) % 12) / 3)];
  // The week around New Year's Day has its own look, in either half of the world.
  root.party = (now.getMonth() === 11 && now.getDate() > 25) || (now.getMonth() === 0 && now.getDate() === 1) ? "yes" : "";
}

/** The day after this week ends. */
function nextWeek(b) {
  const d = new Date(b.spending.periods[0].to + "T12:00:00");
  d.setDate(d.getDate() + 1);
  return d.toLocaleDateString("en-US", { weekday: "long" });
}

function hero(b) {
  const w = thisWeek(b), price = w ? S.price : 0;
  const start = w ? w.start : b.left_week_cents, spent = (w ? w.spent : 0) + price;
  const left = start - spent, over = !!w && left < 0;
  $("hero-h").textContent = !w ? "Left each week" : `${over ? "Over" : "Left"} this week${price ? " with this" : ""}`;
  $("left").classList.toggle("bad", over);
  document.querySelector("#out .scene").dataset.mood = w ? mood(start, left) : "happy";
  roll(left);
  $("meter").hidden = !w;
  if (w) {
    $("meter").querySelector("i").style.setProperty("--h", start > 0 ? Math.min(1, Math.max(0, spent / start)) : 1);
    $("meter-spent").textContent = `${exact(spent)} ${price ? "with this" : "spent"}`;
    $("meter-of").textContent = `of ${floor(start)}`;
  }
  // The line stands at the last loaded day. On the week's last day it would be at the end of the bar.
  const dayNo = w ? Math.round((new Date(b.spending.through + "T12:00:00") - new Date(b.spending.periods[0].from + "T12:00:00")) / 864e5) + 1 : 0, marked = dayNo > 0 && dayNo < 7;
  $("week-mark").hidden = !marked;
  $("week-mark").style.setProperty("--at", dayNo / 7);
  // The last day has the week's own number, and an over week has nothing to share out.
  const end = w && b.spending.periods[0].to, days = w ? Math.round((new Date(end + "T12:00:00") - new Date(today() + "T12:00:00")) / 864e5) + 1 : 0;
  $("per-day").hidden = !(left >= 100 && days > 1);
  $("per-day").textContent = $("per-day").hidden ? "" : `${floor(left / days)} a day through ${new Date(end + "T12:00:00").toLocaleDateString("en-US", { weekday: "long" })}`;
  // Near the end of a week, or once it is over, what comes next is the useful number.
  $("next-week").hidden = !(w && (over || days <= 2));
  $("next-week").textContent = $("next-week").hidden ? "" : `The next week starts ${nextWeek(b)} with ${b.week.next_known ? "" : "about "}${floor(b.week.next_left_cents)}`;
  sums($("how-rows"), source(b, w, price || 0));
  $("left-sub").textContent = (w ? `Purchases through ${day(b.spending.through)}${marked ? `, day ${dayNo} of 7. The line on the bar marks it` : ""}.` : b.spending ? `No purchases from this week are loaded yet, only through ${day(b.spending.through)}.` : "");
  $("try").hidden = !w;
  $("try-clear").hidden = !$("price").value;
  if (w) $("try-out").textContent = tryText(b, w);
  if (w) $("try-later").textContent = tryLater(b);
}

/** The same price bought once the next week has started. */
function tryLater(b) {
  const start = b.week.next_left_cents, left = start - S.price, about = b.week.next_known ? "" : "about ";
  if (!S.price || !(start > 0)) return "";
  return `From ${nextWeek(b)} instead: ${about}${left < 0 ? `${exact(-left)} more than that week's ${floor(start)}` : `${floor(left)} left of ${floor(start)}`}.`;
}

/** What the typed price does to the week, and to the pot when the week does not cover it. */
function tryText(b, w) {
  if (S.price === null) return "Type a price under $100,000, such as 24.99.";
  if (!S.price) return "";
  const over = Math.max(0, S.price - w.left) - Math.max(0, -w.left), z = b.season;
  const now = `Without it: ${w.left < 0 ? `${exact(-w.left)} over` : `${floor(w.left)} left`}.`;
  if (!over || !z) return now;
  const pot = Math.max(0, z.pot_cents - over);
  return `${now} ${z.pot_cents ? `The pot goes from ${floor(z.pot_cents)} to ${floor(pot)}.` : "The pot is empty."}`;
}

/** "24.99", "$1,200" or "" to cents; null when it is not a price. */
function price(text) {
  const t = text.replace(/[$,\s]/g, "");
  if (!t) return 0;
  return /^\d{0,5}(\.\d{0,2})?$/.test(t) && /\d/.test(t) ? Math.round(Number(t) * 100) : null;
}

/** The sun is high in the peak, and sinks as the pot runs down. Without season mode it stays where it is. */
function sky(b) {
  const z = b.season, sun = document.querySelector("#out .sun");
  const level = !z ? null : z.peak_since ? 1 : z.high_cents > 0 ? z.pot_cents / z.high_cents : 0;
  sun.style.setProperty("--sun", level === null ? "0px" : `${Math.round(64 - 78 * level)}px`);
  // The coin falls for a check that put money in the pot, once. Without season mode it is only the entrance.
  const add = z && z.added && z.added.date;
  if (z ? add && kept("coin") !== add : !S.shown) {
    const pig = $("out");
    pig.classList.remove("coin-now");
    void pig.offsetWidth;
    pig.classList.add("coin-now");
    if (add) kept("coin", add);
  }
}

function pot(b) {
  const z = b.season, line = $("pot-line");
  // An empty pot is one line in the plan, not a card.
  $("pot").hidden = !z || (!z.pot_cents && !z.peak_since);
  $("pot-empty").hidden = !z || !$("pot").hidden;
  line.hidden = $("pot").hidden;
  if (!z) return;
  $("pot-empty").textContent = `The pot is empty. A paycheck above ${exact(z.usual_cents)} adds to it.`;
  const share = b.week ? b.week.share_cents : 0;
  if (!line.hidden) {
    line.replaceChildren(...(z.peak_since
      ? [el("b", { text: `Peak since ${day(z.peak_since)}: ` }), `${floor(z.pot_cents)} of extra pay is in the pot. Weeks stay on the usual check.`]
      : share ? [el("b", { text: `${dollars(share)} of this is from the pot. ` }), `${floor(z.pot_cents)} is left in it.`]
      : [el("b", { text: "The pot: " }), `${floor(z.pot_cents)} of extra pay, kept for smaller weeks. The weekly number leaves it out.`]));
  }
  const to = day(z.spread_to);
  $("pot-week").textContent = z.weekly_cents ? `${dollars(z.weekly_cents)} a week` : z.pot_cents ? "Nothing a week yet" : "Empty";
  $("pot-sub").textContent = z.weekly_cents ? (z.peak_since ? `What it would add through ${to} if the peak ended now.` : `What it can add through ${to}.`)
    : z.pot_cents ? "It fills the first rows below before it adds to the weeks." : `A paycheck above ${exact(z.usual_cents)} adds to it.`;
  const row = (name, cents, of) => el("li", {}, el("span", {}, name, " ", of > cents ? el("span", { class: "tag", text: `of ${dollars(of)}` }) : null), el("b", { class: "num", text: dollars(cents) }),
    of ? el("span", { class: "track", "aria-hidden": "true" }, el("i", { vars: { "--h": Math.min(1, cents / of) } })) : null);
  $("pot-rows").hidden = !z.pot_cents;
  $("pot-rows").replaceChildren(row("A month of bills", z.bills_cents, b.monthly_total_cents),
    ...(b.payoff && b.payoff.balance_cents > 0 ? [row(`The rest of ${z.card_name}`, z.card_cents, b.payoff.balance_cents)] : []),
    row(`The weeks through ${to}`, z.spread_cents, 0));
  $("pot-foot").textContent = `${z.added ? `The ${day(z.added.date)} paycheck added ${exact(z.added.cents)}. ` : ""}Smaller paychecks and weeks that go over come out of the pot. It is a sum on this page; no money moves.`;
}

/** One card when a new week starts, and one when a new month does, once all of the purchases before it are in. Each
 * stays until it is put away, the month's for a week at most. */
function recap(b) {
  const s = b.spending, [week, was, month, old] = s ? s.periods : [];
  const name = (iso, o) => new Date(iso + "T12:00:00").toLocaleDateString("en-US", o);
  const ready = (p) => !!p && s.through >= p.to && p.purchases.length > 0;
  card("recap", thisWeek(b) && ready(was) && week.from, () => [`${name(week.from, { weekday: "long" })} recap`, recapRows(b, was, "Last week", "the week before")]);
  const now = today();
  card("recap-month", ready(old) && now >= month.from && now <= month.to && Number(now.slice(8)) <= 7 && month.from, () => {
    const rows = recapRows(b, old, "Spent", "the month before"), gap = Math.floor(b.left_month_cents / 100) - Math.round(old.everyday_cents / 100);
    if (b.left_month_cents > 0) rows.splice(1, 0, ["The plan for a month", F0.format(Math.floor(b.left_month_cents / 100)), gap ? `${F0.format(Math.abs(gap))} ${gap > 0 ? "under" : "over"}` : "met"]);
    return [`${name(old.from, { month: "long" })} recap`, rows];
  });
}

/** `on` is what it is about: once put away, it comes back with the next one. */
function card(id, on, holds) {
  const show = !!on && kept(id) !== on;
  $(id).hidden = !show;
  if (!show) return;
  const [title, rows] = holds();
  $(`${id}-h`).textContent = title;
  $(`${id}-rows`).replaceChildren(...rows.map(([k, v, tag]) => el("div", {}, el("dt", { text: k }), el("dd", {}, el("b", { text: v }), tag ? el("span", { class: "tag", text: tag }) : null))));
  $(`${id}-done`).onclick = () => { kept(id, on); $(id).hidden = true; $("main").focus({ preventScroll: true }); };
}

/** The total of a finished week or month, and the category that changed most. */
function recapRows(b, p, label, before) {
  const was = p.before, d = was ? p.everyday_cents - was.everyday_cents : 0;
  const rows = [[label, dollars(p.everyday_cents), !was ? "" : `${d === 0 ? "the same as" : `${dollars(Math.abs(d))} ${d > 0 ? "more" : "less"} than`} ${before}`]];
  if (!was) return rows;
  const now = Object.fromEntries(p.categories.filter((c) => !c.covered).map((c) => [c.name, c.cents]));
  const bills = new Set(b.lines.map((l) => (l.category || "").toLowerCase()));
  const all = new Set([...Object.keys(now), ...Object.keys(was.categories).filter((n) => !bills.has(n.toLowerCase()))]);
  const [name, x] = [...all].map((n) => [n, (now[n] || 0) - (was.categories[n] || 0)]).sort((a, z) => Math.abs(z[1]) - Math.abs(a[1]))[0] || [];
  if (x) rows.push(["Biggest change", name, `${dollars(Math.abs(x))} ${x > 0 ? "more" : "less"}`]);
  return rows;
}

/** Typing changes the numbers; Clear or Escape puts them back. */
function priceBox(redraw) {
  const box = $("price"), read = () => { S.price = price(box.value); box.setAttribute("aria-invalid", String(S.price === null)); redraw(); };
  const clear = () => { box.value = ""; read(); box.focus(); };
  box.addEventListener("input", read);
  box.addEventListener("keydown", (e) => { if (e.key === "Escape") clear(); });
  $("try-clear").addEventListener("click", clear);
}

/** The first cash balance, minus the bills that come out before the next paycheck. */
function payday(b) {
  const p = b.payday, box = $("payday");
  box.hidden = !p;
  const short = !!p && today() < p.date && p.left_cents < 0;
  $("short").hidden = !short;
  const due = short ? p.balance_cents - p.left_cents : 0;
  if (short) $("short").textContent = p.balance_cents < 0
    ? `${p.balance_name} is ${exact(-p.balance_cents)} below zero${due > 0 ? `, and ${exact(due)} of bills come out before the ${day(p.date)} paycheck` : ""}.`
    : `${p.balance_name} is ${exact(-p.left_cents)} short of the bills due before the ${day(p.date)} paycheck.`;
  if (!p) return;
  const check = `${day(p.date)} paycheck`, have = `${exact(p.balance_cents)} in ${p.balance_name}`;
  if (today() >= p.date) return void box.replaceChildren(el("b", { text: `${check}: ` }), `not in the bank data yet. ${have} on ${day(p.read)}.`);
  const bills = p.bills.map((x) => `${x.line} ${exact(x.cents)}`);
  const sum = !bills.length ? "no dated bills."
    : `${have}, minus ${names(bills)}, ${p.left_cents < 0 ? `is ${exact(-p.left_cents)} short` : `leaves ${exact(p.left_cents)}`}.`;
  box.replaceChildren(el("b", { text: `Until the ${check}: ` }), sum,
    p.undated.length ? el("span", { class: "tag line", text: `Also coming, no date set: ${names(p.undated.map((x) => `${x.line} ${exact(x.cents)}`))}.` }) : "");
  box.classList.toggle("short", p.left_cents < 0);
}

function balances(b) {
  // One date for all of them is said once.
  const from = (x) => x.as_of || b.balances_as_of || "", one = new Set(b.balances.map(from)).size === 1;
  $("balances").replaceChildren(...b.balances.map((x) =>
    el("div", {}, el("dt", {}, `${x.name} `, !one && from(x) ? el("span", { class: "tag", text: day(from(x)) }) : ""), el("dd", { text: exact(x.cents) + (x.kind === "card" ? " owed" : "") }))),
    ...(b.owed_cents > 0 ? [el("div", {}, el("dt", { text: "Owed to you" }), el("dd", { text: exact(b.owed_cents) }))] : []));
  $("bal-date").textContent = !b.balances.length ? "No balances yet." : one && from(b.balances[0]) ? `As of ${day(from(b.balances[0]))}.` : "";
}
