// budget-peek window: what was spent, by week, day and category.
"use strict";

const span = (p) => `${day(p.from)} to ${day(p.to)}`;

function spending(b) {
  const s = b.spending;
  S.monthPlan = Math.floor(b.left_month_cents / 100);
  $("spend").hidden = !s;
  if (!s) return;
  // This week and last week are both a button and a bar.
  const bars = s.weeks.map((w) => s.periods.slice(0, 2).find((p) => p.from === w.from) || w);
  const key = (p) => (p.label === "Week" ? p.from : p.label), all = [...s.periods, ...bars];
  if (!all.some((p) => key(p) === S.period)) S.period = s.periods[0].label;
  // A web copy uploaded before this week or month began shows dates in place of "This week".
  const now = today(), [week, , mon] = s.periods;
  const label = (p) => (now > (p.label.endsWith("week") ? week : mon).to ? span(p) : p.label);
  const buttons = [];
  const pick = (p, x) => {
    x.addEventListener("click", () => {
      S.period = key(p);
      S.at = null;
      S.open.clear();
      mark();
      period(p, s);
    });
    buttons.push([x, key(p)]);
    return x;
  };
  const mark = () => { for (const [x, k] of buttons) x.setAttribute("aria-pressed", String(k === S.period)); };
  $("periods").replaceChildren(...s.periods.filter((p, i) => i !== 1 || bars.length < 3).map((p) => pick(p, el("button", { type: "button", text: label(p) }))));
  $("weeks-box").hidden = bars.length < 3;
  // The line is what this week has to spend, so every bar reads as over or under it.
  const plan = b.week && b.week.left_cents > 0 ? b.week.left_cents : 0;
  const most = Math.max(1, ...bars.map((p) => p.everyday_cents)), full = bars.filter((p) => p.to <= s.through), kept = full.filter((p) => p.everyday_cents <= plan).length;
  // Far above every bar, the line would only flatten them.
  const line = plan > 0 && plan <= 2 * most, top = line ? Math.max(plan, most) : most;
  $("weeks-plan").hidden = !plan || !full.length;
  $("weeks-plan").textContent = `${line ? `The dashed line is this week's ${floor(plan)}. ` : ""}${kept} of the last ${full.length} full weeks ${kept === 1 ? "was" : "were"} within ${line ? "it" : `this week's ${floor(plan)}`}.`;
  $("weeks").replaceChildren(...(line ? [el("i", { class: "plan-line", "aria-hidden": "true", vars: { "--h": plan / top } })] : []), ...bars.map((p, i) => {
    const part = s.through < p.to;
    return pick(p, el("button", { type: "button", class: "wk" + (part ? " part" : ""), "aria-label": `${span(p)}: ${dollars(p.everyday_cents)}${part ? " so far" : ""}`, vars: { "--h": Math.max(0, p.everyday_cents) / top } },
      el("b", { text: brief(p.everyday_cents) }), el("i"), el("span", { text: i && bars[i - 1].from.slice(0, 7) === p.from.slice(0, 7) ? String(Number(p.from.slice(8))) : day(p.from) })));
  }));
  // Swiping goes from week to week. A month has nothing beside it to go to.
  S.step = (n) => {
    const at = s.periods.slice(0, 2).find((x) => x.label === S.period);
    let i = bars.findIndex((p) => p.from === (at || {}).from || key(p) === S.period);
    // A week with nothing in it yet has no bar. It stands after the last one.
    if (i < 0 && at === s.periods[0]) i = bars.length;
    const to = i < 0 ? null : bars[i + n];
    if (to) { S.period = key(to); S.at = null; S.open.clear(); mark(); period(to, s); }
  };
  mark();
  byMonth(s);
  toSort(s);
  period(all.find((p) => key(p) === S.period), s);
}

/** A year of months, newest first. A tap opens one to its largest categories. */
function byMonth(s) {
  const find = (l) => s.periods.find((p) => p.label === l), box = $("months"), was = new Set([...box.querySelectorAll("details[open]")].map((d) => d.id));
  const top = (p) => p.categories.filter((c) => !c.covered).map((c) => [c.name, c.cents]);
  const near = [find("Last month"), find("This month")].filter((p) => p && p.purchases?.length).map((p) => ({ from: p.from, everyday_cents: p.everyday_cents, categories: top(p), part: s.through < p.to }));
  const all = [...(s.older || []), ...near].reverse(), full = all.filter((m) => !m.part);
  $("months-box").hidden = all.length < 3;
  S.usual = null;
  if (all.length < 3) return;
  const paid = s.paid || {}, some = all.some((m) => paid[m.from] !== undefined), most = Math.max(1, ...all.map((m) => Math.max(m.everyday_cents, paid[m.from] || 0))), name = (m) => new Date(m.from + "T12:00:00").toLocaleDateString("en-US", { month: "short", year: "numeric" });
  const usual = full.reduce((n, m) => n + m.everyday_cents, 0) / full.length;
  const pays = full.map((m) => paid[m.from]).filter((x) => x !== undefined), pay = pays.length > 1 ? pays.reduce((a, b) => a + b, 0) / pays.length : undefined;
  $("months-usual").textContent = "Everyday spending, without bills. The dashed line is the average month.";
  $("months-pay").hidden = !some;
  box.style.setProperty("--usual", usual / most);
  const off = (m) => { const n = Math.round(m.everyday_cents / 100) - Math.round(usual / 100); return !n ? "The same as the average month." : `${dollars(Math.abs(n) * 100)} ${n > 0 ? "above" : "below"} the average month${m.part ? " so far" : ""}.`; };
  // What an average month goes to, from the months that are over.
  const sums = new Map();
  for (const [c, cents] of full.flatMap((m) => m.categories)) sums.set(c, (sums.get(c) || 0) + cents / full.length);
  S.usual = { everyday_cents: usual, categories: Object.fromEntries(sums), months: full.length };
  /** The category that moved a month the most, in the direction the month went. */
  const why = (m) => {
    const up = Math.sign(Math.round(m.everyday_cents / 100) - Math.round(usual / 100)), here = new Map(m.categories);
    const [c, n] = [...sums].map(([c, x]) => [c, up * ((here.get(c) || 0) - x)]).sort((a, b) => b[1] - a[1])[0] || [];
    return m.part || !up || !(n >= 100) ? "" : ` Largest difference: ${c}, ${dollars(n)} ${up > 0 ? "above" : "below"}.`;
  };
  /** How far a category is from its average month. */
  const apart = (c, x) => { const n = x - (sums.get(c) || 0); return Math.abs(n) < 50 ? "average" : `${dollars(Math.abs(n))} ${n > 0 ? "above" : "below"}`; };
  const row = (id, title, cents, pay, note, cats, part, total, beside) => {
    const d = el("details", { id, class: total ? "total" : "" }, el("summary", { "aria-label": `${title}: ${dollars(cents)}${part ? " so far" : ""}${pay === undefined ? "" : `, ${dollars(pay)} pay`}` },
      el("span", {}, title, total && part ? el("span", { class: "tag", text: " so far" }) : null), total ? null : el("i", { "aria-hidden": "true" }, el("i", { class: part ? "part" : "", vars: { "--h": Math.max(0, cents) / most } }), pay === undefined ? null : el("i", { class: "paid", vars: { "--h": pay / most } })), el("b", { class: "num", text: dollars(cents) })),
    el("p", { class: "muted", text: note }),
    pay === undefined ? null : el("p", { class: "paid" }, el("span", { text: "Pay" }), el("span", { class: "num", text: dollars(pay) })),
    capped(el("ul"), cats.filter((c) => c[1]).map(([c, x]) => el("li", {}, el("span", { text: c }), x < 0 ? el("span", { class: "tag", text: "money back" }) : beside ? el("span", { class: "tag", text: apart(c, x) }) : null, el("span", { class: "num", text: dollars(Math.abs(x)) }))), 5, "No everyday purchases."));
    d.open = was.has(id);
    return el("li", {}, d);
  };
  const rows = [];
  all.forEach((m, i) => {
    // A month between two others can be missing.
    for (let n = i ? gap(all[i - 1].from, m.from) : 1, d = new Date((i ? all[i - 1] : m).from + "T12:00:00"); n > 1; n--) {
      d.setMonth(d.getMonth() - 1);
      rows.push(el("li", { class: "muted none", text: `${name({ from: d.toLocaleDateString("en-CA") })}: no purchases loaded` }));
    }
    rows.push(row("month-" + m.from, name(m), m.everyday_cents, paid[m.from], off(m) + why(m), m.categories, m.part, false, !m.part));
  });
  const over = pay === undefined || pays.length === full.length ? "" : `, pay over ${pays.length}`;
  rows.unshift(row("month-average", "Average", usual, pay, `Over ${full.length} full months${over}.`, [...sums].filter((c) => Math.abs(c[1]) >= 50).sort((a, b) => b[1] - a[1])));
  // The newest year with three months or more, up to the last day with purchases.
  const year = [...new Set(all.map((m) => m.from.slice(0, 4)))].find((y) => all.filter((m) => m.from.startsWith(y)).length > 2), its = all.filter((m) => m.from.startsWith(year));
  if (its.length) {
    const cats = new Map(), got = its.map((m) => paid[m.from]).filter((x) => x !== undefined), last = its[0], first = its.at(-1);
    for (const [c, cents] of its.flatMap((m) => m.categories)) cats.set(c, (cats.get(c) || 0) + cents);
    const end = new Date(last.from + "T12:00:00"), holes = gap(last.from, first.from) + 1 - its.length;
    end.setMonth(end.getMonth() + 1, 0);
    const note = `${day(first.from)} to ${day(last.part ? s.through : end.toLocaleDateString("en-CA"))}.${holes ? ` ${holes} ${holes === 1 ? "month is" : "months are"} not loaded.` : ""}${got.length && got.length < its.length ? ` Pay is over ${got.length} months.` : ""}`;
    rows.unshift(row("year-" + year, year, its.reduce((n, m) => n + m.everyday_cents, 0), got.length ? got.reduce((a, b) => a + b, 0) : undefined, note, [...cats].filter((c) => Math.abs(c[1]) >= 50).sort((a, b) => b[1] - a[1]), last.part, true));
  }
  box.replaceChildren(...rows);
}

/** How many months from the earlier day back to the later one: 1 for neighbors. */
const gap = (a, b) => (Number(a.slice(0, 4)) - Number(b.slice(0, 4))) * 12 + Number(a.slice(5, 7)) - Number(b.slice(5, 7));

/** Icons for common category names; any other name gets its first letter. */
const ICONS = {
  "groceries": "M4 5h2l2 10h9l2-7H7M9.5 19h.01M16 19h.01",
  "snacks & drinks": "M7 8h10l-1 12H8zM6 8h12M12 8l1-5h3",
  "dining out": "M7 4v16M4.5 4v4a2.5 2.5 0 0 0 5 0V4M17 20V4c-2.5 1-3.5 4-3.5 8H17",
  "coffee": "M5 9h11v6a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4zM16 10h1.500a2.500 2.500 0 0 1 0 5H16M9 3v2.500M12.500 3v2.500",
  "fuel": "M5 20V5h9v15M3.500 20h12M8 9h3M14 11h2.500v5a1.700 1.700 0 0 0 3.400 0V9L17 6",
  "shopping": "M5.500 8h13l1 12h-15zM9 10.500V7a3 3 0 0 1 6 0v3.500",
  "entertainment": "M4 7h16v3.500a1.500 1.500 0 0 0 0 3V17H4v-3.500a1.500 1.500 0 0 0 0-3zM14 7v10",
  "health": "M12 20C6 16 4 13 4 9.500A4 4 0 0 1 12 8a4 4 0 0 1 8 1.500C20 13 18 16 12 20z",
  "travel": "M5 8h14v11H5zM9 8V5h6v3M9.500 11.500v4M14.500 11.500v4",
  "cash": "M3.500 7h17v10h-17zM12 9.700a2.300 2.300 0 1 0 0 4.600 2.300 2.300 0 0 0 0-4.600",
  "phone": "M7.500 3.500h9v17h-9zM11 17.500h2",
  "subscriptions": "M5 11a7 7 0 0 1 12-4l2 2M19 5v4h-4M19 13a7 7 0 0 1-12 4l-2-2M5 19v-4h4",
  "insurance": "M12 3.500l7 2.500v5.500c0 4-3 7-7 9-4-2-7-5-7-9V6z",
  "car": "M4 17v-4.500l2-5.500h12l2 5.500V17zM4 12.500h16M7 17v2M17 17v2",
  "housing": "M4 11.500 12 5l8 6.500M6 10v10h12V10M10 20v-5h4v5",
  "education": "M12 6.500C10 5 7 5 4 5.500v13c3-.5 6-.5 8 1 2-1.500 5-1.500 8-1v-13c-3-.5-6-.5-8 1zM12 6.500v13",
  "fees": "M6 3.500h12v17l-3-2-3 2-3-2-3 2zM9 8.500h6M9 12.500h6",
  "other": "M6 3.500h12v17l-3-2-3 2-3-2-3 2zM9 8.500h6M9 12.500h6",
  "gifts & donations": "M5 11h14v9H5zM4 7.500h16V11H4zM12 7.500V20M12 7.500C8 7.500 7.500 3.500 10 3.500c1.500 0 2 2 2 4 0-2 .5-4 2-4 2.500 0 2 4-2 4",
  "friends & family": "M9 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6M3.500 19c0-3.500 2.500-5 5.500-5s5.500 1.500 5.500 5M15.500 5.500a3 3 0 0 1 0 5M17 14.500c2 .5 3.500 2 3.500 4.500",
  "personal care": "M8 10h8v10H8zM10 10V7h4v3M12 7V4h4",
  "transit & rideshare": "M5.500 5h13v12h-13zM5.500 12h13M8.500 17v2.500M15.500 17v2.500M8.500 14.500h.01M15.500 14.500h.01",
  "not sorted yet": "M9 9.500a3 3 0 1 1 4.500 2.500c-1 .6-1.500 1.200-1.500 2.500M12 18h.01",
};

function icon(name) {
  const d = ICONS[name.toLowerCase()];
  if (!d) return name.slice(0, 1);
  const ns = "http://www.w3.org/2000/svg", svg = document.createElementNS(ns, "svg"), path = document.createElementNS(ns, "path");
  svg.setAttribute("viewBox", "0 0 24 24");
  path.setAttribute("d", d);
  svg.append(path);
  return svg;
}

const longDay = (d) => d.toLocaleDateString("en-US", { weekday: "short", month: "short", day: "numeric" });

/** The most expensive first. Both parts of a split purchase stand together. */
const dearer = (a, b) => (b.of ?? b.cents) - (a.of ?? a.cents) || (a.of && b.of && a.name === b.name ? !!a.cut - !!b.cut : 0);

/** A purchase that opens to its category. One is open at a time, and Escape or a second tap closes it. */
/** Purchases with these words in the store or category, in both months the page has. Two parts of one purchase count once. */
function found(q, s) {
  q = q.trim().toLowerCase();
  const all = [s.periods[3], s.periods[2]].flatMap((m) => m.purchases).filter((x) => `${calm(x.name)}\n${x.name}\n${x.category}`.toLowerCase().includes(q));
  return { all, n: all.filter((x) => !x.cut || !all.some((y) => y.of === x.of && !y.cut && y.date === x.date && y.name === x.name)).length, cents: all.reduce((n, x) => n + x.cents, 0) };
}

/** How often this store was used in both months, with a button that lists it. Nothing for a single purchase. */
function often(x) {
  const s = !nameless(x) && sorted(S.view.budget).spending, name = calm(x.name), { n, cents } = s ? found(name, s) : { n: 0 };
  if (n < 2 || $("find").value.trim().toLowerCase() === name.toLowerCase()) return null;
  const go = el("button", { type: "button", class: "see", text: "See them" });
  go.addEventListener("click", () => S.look(name));
  return el("p", { class: "often" }, `${n} purchases since ${day(s.periods[3].from)}, ${exact(cents)} `, go);
}

function sorter(x, kids) {
  const d = el("details", {}, el("summary", {}, ...kids));
  d.addEventListener("toggle", () => {
    if (!d.open) { if (S.sorting === d) S.sorting = null; return; }
    if (S.sorting && S.sorting !== d) S.sorting.open = false;
    S.sorting = d;
    if (d.children.length > 1) return;
    if (x.of) return void d.append(whole(x));
    const pick = el("select", {}, ...sorts().map((c) => el("option", { value: c, text: c })));
    const left = waits(x), now = (left || { move: x }).move.category;
    if (!sorts().includes(now)) pick.prepend(el("option", { value: "", text: now }));
    pick.value = sorts().includes(now) ? now : "";
    const one = el("button", { type: "button", class: "quiet", text: "Only this one" }), all = el("button", { type: "button", class: "quiet", text: "Every one from this store" });
    const said = el("p", { class: "small", role: "alert" });
    const same = () => { one.disabled = all.disabled = !pick.value || pick.value === now; };
    const go = (always) => async () => {
      one.disabled = all.disabled = true;
      sayUnder("day-list");
      try { await move("/api/sort", { date: x.date, name: x.name, cents: x.cents, category: pick.value, always }, `${calm(x.name)} is in ${pick.value}.`); } catch (e) { said.textContent = e.message; same(); }
    };
    pick.addEventListener("change", () => { said.textContent = ""; same(); });
    one.addEventListener("click", go(false));
    all.addEventListener("click", go(true));
    // A name that is only a category says nothing about the store, so there is no "every one" to move.
    all.hidden = nameless(x);
    same();
    // A change that still waits for the computer can be taken back from its own row, also after the page was closed.
    const undo = left ? [el("button", { type: "button", class: "quiet", text: "Take it back" })] : [];
    if (left) undo[0].addEventListener("click", async () => {
      undo[0].disabled = true;
      try { await takeBack(left); } catch (e) { said.textContent = e.message; undo[0].disabled = false; }
    });
    const box = el("div", { class: "sorter" }, often(x), el("label", {}, "Category", pick), one, all, ...undo, said);
    if (x.cents > 1) {
      const two = el("button", { type: "button", class: "quiet", text: "Split in two" });
      two.addEventListener("click", () => {
        const form = halves(x, now, () => { form.replaceWith(box); two.focus(); });
        box.replaceWith(form);
        form.querySelector("input").focus();
      });
      said.before(two);
    }
    d.append(box);
  });
  d.addEventListener("keydown", (e) => { if (e.key === "Escape" && d.open) { d.open = false; d.querySelector("summary").focus(); } });
  return d;
}

/** What a change did is said under the list it came from. */
const sayUnder = (id) => $(id).after($("sorted"));

/** Purchases with no category yet, from this month and last, each with the categories used most as buttons. */
function toSort(s) {
  const all = s.periods.slice(2, 4).flatMap((p) => p.purchases), can = sorts();
  const open = can ? all.filter((x) => x.category === "Not sorted yet" && !x.of).sort((a, b) => b.date.localeCompare(a.date) || dearer(a, b)) : [];
  $("tosort-box").hidden = $("tab-count").hidden = !open.length;
  $("tab-count").replaceChildren(String(open.length), el("span", { class: "visually-hidden", text: " with no category" }));
  if (!open.length) return $("tosort").replaceChildren();
  const used = new Map();
  for (const x of all) if (!x.covered && can.includes(x.category) && x.category !== "Not sorted yet") used.set(x.category, (used.get(x.category) || 0) + 1);
  const top = [...used].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, 4).map(([c]) => c), rest = can.filter((c) => !top.includes(c) && c !== "Not sorted yet");
  fold($("tosort-h"), `${open.length} with no category`, exact(open.reduce((n, x) => n + x.cents, 0)));
  capped($("tosort"), open.map((x) => {
    const said = el("p", { class: "small", role: "alert" }), pick = el("select", { "aria-label": `Another category for ${calm(x.name)}` }, el("option", { value: "", text: "Another category" }), ...rest.map((c) => el("option", { value: c, text: c })));
    const go = async (category) => {
      for (const e of [...buttons, pick]) e.disabled = true;
      sayUnder("tosort-box");
      try { await move("/api/sort", { date: x.date, name: x.name, cents: x.cents, category, always: false }, `${calm(x.name)} is in ${category}.`); } catch (e) { said.textContent = e.message; for (const y of [...buttons, pick]) y.disabled = false; pick.value = ""; }
    };
    const buttons = top.map((c) => { const b = el("button", { type: "button", class: "quiet", text: c }); b.addEventListener("click", () => go(c)); return b; });
    pick.addEventListener("change", () => { if (pick.value) go(pick.value); });
    return el("li", { class: "tosort" }, el("span", {}, calm(x.name), " ", el("span", { class: "tag", text: longDay(new Date(x.date + "T12:00:00")) })), el("span", { class: "num", text: exact(x.cents) }), el("div", { class: "sorter" }, ...buttons, pick, said));
  }), 3, "");
}

/** Both parts of a split purchase open to this. */
function whole(x) {
  const b = el("button", { type: "button", class: "quiet", text: "Put it back together" }), said = el("p", { class: "small", role: "alert" });
  const part = S.view && sorted(S.view.budget).spending.periods.flatMap((p) => p.purchases).find((y) => y.cut && y.name === x.name && y.date === x.date && y.of === x.of);
  const as = { date: x.date, name: x.name, cents: x.of };
  b.addEventListener("click", async () => {
    b.disabled = true;
    try { await cut({ ...as, part: 0, category: "" }, `${calm(x.name)} is in one piece again.`, part && { ...as, part: part.cents, category: part.category }); } catch (e) { said.textContent = e.message; b.disabled = false; }
  });
  return el("div", { class: "sorter" }, el("p", { text: `One of two parts of ${exact(x.of)}.` }), b, said);
}

/** Asks how much of a purchase goes in another category. The rest stays in `now`. */
function halves(x, now, close) {
  const much = el("input", { inputmode: "decimal", autocomplete: "off", placeholder: "$" });
  const pick = el("select", {}, el("option", { value: "", text: "Pick one" }), ...sorts().filter((c) => c !== now).map((c) => el("option", { value: c, text: c })));
  const go = el("button", { type: "button", class: "quiet", text: "Split it" }), no = el("button", { type: "button", class: "quiet", text: "Cancel" });
  const said = el("p", { class: "small", role: "status" });
  const read = () => {
    const part = price(much.value), good = part > 0 && part < x.cents;
    much.setAttribute("aria-invalid", String(!!much.value.trim() && !good));
    said.textContent = good ? `${exact(x.cents - part)} stays in ${now}.` : much.value.trim() ? `Type an amount under ${exact(x.cents)}.` : "";
    go.disabled = !good || !pick.value;
    return part;
  };
  much.addEventListener("input", read);
  pick.addEventListener("change", read);
  much.addEventListener("keydown", (e) => { if (e.key === "Enter" && !go.disabled) go.click(); });
  no.addEventListener("click", close);
  go.addEventListener("click", async () => {
    const as = { date: x.date, name: x.name, cents: x.cents }, part = read();
    go.disabled = true;
    try { await cut({ ...as, part, category: pick.value }, `${exact(part)} of ${calm(x.name)} is in ${pick.value}.`, { ...as, part: 0, category: "" }); } catch (e) { said.textContent = e.message; go.disabled = false; }
  });
  read();
  return el("div", { class: "sorter" }, el("label", {}, `Amount to move, of ${exact(x.cents)}`, much), el("label", {}, "Move it to", pick), go, no, said);
}

/** One bar per day. A tap, a drag or the arrow keys pick a day, and its purchases show under the bars. */
/** On a wide screen a month's calendar is far taller than three purchases or five categories, so more of both fit beside it. */
const roomy = (p) => p.days.length > 7 && innerWidth >= 67.5 * parseFloat(getComputedStyle(document.documentElement).fontSize);

/** A bill or the paycheck on a day still to come. */
function due1(u) {
  const b = S.view.budget, how = u.pay ? (b.season ? "the usual amount" : "the average amount") : "bill";
  return el("li", { class: "buy" }, el("span", { class: "chip", "aria-hidden": "true" }, u.pay ? icon("cash") : billIcon((b.lines || []).find((l) => l.name === u.line) || { name: u.line }) || icon(u.line)),
    el("span", {}, u.line, " ", el("span", { class: "tag", text: how })), el("span", { class: u.pay ? "num pay" : "num", text: `${u.pay ? "+" : ""}${exact(u.cents)}` }));
}

function dayChart(p, s) {
  const box = $("days"), week = p.days.length === 7;
  // The running week has a line at an even share of what it started with.
  const now = S.view && S.view.budget && S.view.budget.week && p.from === s.periods[0].from && thisWeek({ week: S.view.budget.week, spending: s });
  const share = week && now && now.start > 0 ? Math.floor(now.start / 7) : 0, top = Math.max(1, share, ...p.days);
  box.classList.toggle("lined", !!share);
  box.style.setProperty("--line", share / top);
  $("day-line").hidden = !share;
  /** What the line is, or how far a picked day is from it. */
  const line = (cents) => {
    const gap = cents === undefined ? 0 : cents - share;
    $("day-line").textContent = !share ? "" : cents === undefined ? `The dashed line is ${floor(share)} a day, an even share of this week's ${floor(now.start)}.`
      : Math.abs(gap) < 100 ? `On the dashed line, ${floor(share)} a day.` : `${floor(Math.abs(gap))} ${gap > 0 ? "above" : "below"} the dashed line, ${floor(share)} a day.`;
  };
  line();
  const days = p.days.map((cents, i) => {
    const d = new Date(p.from + "T12:00:00");
    d.setDate(d.getDate() + i);
    return { cents, d, later: d.toLocaleDateString("en-CA") > s.through };
  });
  const last = days.filter((x) => !x.later).length - 1;
  // Days still to come show the bills and the pay that fall on them, and the line under them says what they are.
  const coming = S.view && S.view.budget && S.view.budget.upcoming ? ahead(S.view.budget) : [], on = (x) => { const iso = x.d.toLocaleDateString("en-CA"); return x.later ? coming.filter((u) => u.date === iso) : []; };
  const due = days.flatMap(on), some = due.slice(0, 3).map((u) => `${u.line} ${day(u.date)}, ${u.pay ? "+" : ""}${dollars(u.cents)}`);
  // A month in one line. With a day or two behind it, there is nothing to sum up yet.
  const gone = days.slice(0, last + 1), free = gone.filter((x) => !x.cents).length, big = gone.reduce((a, x) => (x.cents > a.cents ? x : a), { cents: 0 });
  $("day-facts").hidden = week || last < 2 || !big.cents;
  $("day-facts").textContent = $("day-facts").hidden ? "" : `${free ? `${free} of ${gone.length} days had no everyday spending.` : `All ${gone.length} days had everyday spending.`} The most was ${dollars(big.cents)} on ${longDay(big.d)}.`;
  $("day-ahead").hidden = !due.length || last < 0;
  $("day-ahead").textContent = due.length ? `Still to come: ${some.join("; ")}${due.length > 3 ? `; and ${due.length - 3} more` : ""}.` : "";
  $("day-pick").hidden = box.hidden = last < 0;
  $("day-list").hidden = $("day-hint").hidden = $("find-open").hidden = last < 0;
  // New numbers come every so often. A picked day, a search or an open list is still there after them.
  const place = p.from + p.to, was = S.at && S.at.place === place ? S.at : {};
  if (last < 0) return;
  const fresh = (x) => !!S.since && !!x.seen && x.seen > S.since;
  /** A day's name over its purchases, with their total when all of them are here. New ones stand apart, each with its date. */
  const head = (a, i, all) => {
    const x = a[i], on = (y) => (y && !fresh(y) ? y.date : "");
    if (fresh(x) || on(a[i - 1]) === x.date) return null;
    const here = a.filter((y) => on(y) === x.date && !y.covered), whole = all && here.length > 1 && here.length === p.purchases.filter((y) => y.date === x.date && !y.covered).length;
    return el("p", { class: "day-head" }, longDay(new Date(x.date + "T12:00:00")), whole ? el("span", { class: "num", text: exact(here.reduce((n, y) => n + y.cents, 0)) }) : null);
  };
  // The open list and the search can also stand with the largest first. Then each purchase says its date.
  let largest = !!was.largest;
  const order = (a, usual) => (largest ? a.sort((a, b) => b.cents - a.cents || b.date.localeCompare(a.date)) : a.sort(usual));
  const rows = (a, none, when, whole) => capped($("day-list"), a.map((x, i) => {
    const tag = [when && (largest || fresh(x)) ? longDay(new Date(x.date + "T12:00:00")) : "", x.covered || calm(x.name) !== x.category ? (x.covered ? `${x.category}, bill` : x.category) : "", x.of ? `part of ${exact(x.of)}` : ""].filter(Boolean).join(", ");
    const kids = [el("span", { class: "chip", "aria-hidden": "true" }, icon(x.category)), el("span", {}, calm(x.name), " ", ...(fresh(x) ? [el("span", { class: "new", text: "New" }), " "] : []), tag ? el("span", { class: "tag", text: tag }) : null), el("span", { class: "num", text: exact(x.cents) })];
    const top = when && !largest ? head(a, i, whole) : null;
    return sorts() ? el("li", { class: "sortable" }, top, sorter(x, kids)) : el("li", { class: "buy" }, top, ...kids);
  }), !when ? 4 : roomy(p) ? 6 : 3, none);
  /** Purchases by store or category, in both months the page has. Emptying the box or Escape goes back. */
  const find = $("find");
  const search = () => {
    const q = find.value.trim().toLowerCase();
    if (!q) return latest(true);
    S.at = { place, q: find.value, largest };
    const { all: hits, n, cents } = found(q, s);
    at = -1;
    line();
    for (const e of box.children) e.classList.remove("on");
    $("day-pick").textContent = `${n} purchase${n === 1 ? "" : "s"}, ${exact(cents)}`;
    $("day-hint").textContent = `From ${day(s.periods[3].from)} to ${day(s.through)}. Bills are included.`;
    rows(order(hits, (a, b) => b.date.localeCompare(a.date) || dearer(a, b)), "None with that name.", true);
    say();
  };
  find.oninput = search;
  const say = () => { $("big").textContent = largest ? "Newest first" : "Largest first"; };
  $("big").onclick = () => { largest = !largest; if (find.value.trim()) search(); else latest(true); };
  S.look = (name) => {
    find.value = name;
    $("find-box").hidden = false;
    $("find-open").hidden = true;
    search();
    $("day-pick").focus({ preventScroll: true });
    $("day-pick").scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  };
  find.onkeydown = (e) => { if (e.key === "Escape") { find.value = ""; latest(true); } };
  /** Without a picked day, the newest purchases show, and the button under them shows the rest. */
  const latest = (open) => {
    at = -1;
    line();
    largest = largest && !!open;
    S.at = { place, all: open, largest };
    say();
    find.value = "";
    for (const e of box.children) e.classList.remove("on");
    const n = p.purchases.filter(fresh).length;
    $("day-pick").textContent = largest ? "Largest purchases" : n ? `Latest purchases, ${n} new since ${day(S.since)}` : "Latest purchases";
    $("day-hint").textContent = "Tap a day to see only that day.";
    rows(order([...p.purchases], (a, b) => fresh(b) - fresh(a) || b.date.localeCompare(a.date) || dearer(a, b)), "No purchases.", true, true);
    // The search box comes with the whole list, so the short page stays short.
    const more = [...$("day-list").children].map((x) => x.querySelector("button.quiet")).find(Boolean);
    $("find-box").hidden = !open;
    $("find-open").hidden = !!open;
    if (more) more.addEventListener("click", () => { S.at.all = more.getAttribute("aria-expanded") === "true"; $("find-box").hidden = !S.at.all; $("find-open").hidden = S.at.all; if (largest && !S.at.all) { latest(); $("find-open").focus({ preventScroll: true }); } });
    if (more && open) more.click();
    box.setAttribute("aria-valuenow", "0");
    box.setAttribute("aria-valuetext", "No day picked");
  };
  // A month is a calendar: seven columns from Sunday, darker for more.
  const skip = days[0].d.getDay(), lines = Math.ceil((skip + days.length) / 7);
  $("weekdays").hidden = week || last < 0;
  box.classList.toggle("week", week);
  // The same bars stay in place, so they move to the next week's heights.
  if (box.children.length !== days.length) box.replaceChildren(...days.map(() => el("div", {}, el("b"), el("i"), el("span"))));
  days.forEach((x, i) => {
    const bar = box.children[i], [b, , at] = bar.children;
    bar.className = "day" + (x.later ? " later" : x.cents > 0 ? "" : " none");
    bar.style.setProperty("--h", Math.max(0, x.cents) / top);
    bar.style.setProperty("--shade", `${Math.round(45 * Math.sqrt(Math.max(0, x.cents) / top))}%`);
    bar.style.setProperty("--col", i ? "auto" : skip + 1);
    const next = on(x), pay = next.filter((u) => u.pay);
    b.className = pay.length ? "pay" : next.length ? "bill" : "";
    b.textContent = next.length ? (pay.length && week ? "+" : "") + tiny((pay.length ? pay : next).reduce((n, u) => n + u.cents, 0)) : x.later ? "" : week ? dollars(x.cents) : !x.cents ? "" : tiny(x.cents);
    at.textContent = week ? x.d.toLocaleDateString("en-US", { weekday: "short" }) : String(x.d.getDate());
  });
  let at = -1;
  const pick = (i) => {
    // A day still to come opens only when something falls on it. The keys go past the others.
    for (const by = i < at ? -1 : 1; days[i] && days[i].later && !on(days[i]).length;) i += by;
    i = Math.max(0, i);
    if (i === at || !days[i]) return;
    at = i;
    largest = false;
    line(days[i].later ? undefined : days[i].cents);
    $("find-box").hidden = true;
    $("find-open").hidden = false;
    [...box.children].forEach((e, n) => e.classList.toggle("on", n === i));
    const iso = days[i].d.toLocaleDateString("en-CA"), bills = p.purchases.filter((x) => x.covered && x.date === iso).reduce((n, x) => n + x.cents, 0);
    const text = days[i].later ? `${longDay(days[i].d)}, still to come` : `${longDay(days[i].d)}: ${exact(days[i].cents)}${bills ? ` everyday, ${exact(bills)} bills` : ""}`;
    S.at = { place, iso };
    $("day-pick").textContent = text;
    $("day-hint").textContent = "Tap the same day again to see the latest.";
    if (days[i].later) capped($("day-list"), on(days[i]).map(due1), 4);
    else rows(p.purchases.filter((x) => x.date === iso).sort(dearer), "No purchases.");
    box.setAttribute("aria-valuenow", String(i + 1));
    box.setAttribute("aria-valuetext", text);
  };
  box.setAttribute("aria-valuemin", "0");
  box.setAttribute("aria-valuemax", String(1 + days.findLastIndex((x) => !x.later || on(x).length)));
  $("find-open").onclick = () => { latest(true); $("find-box").hidden = false; $("find-open").hidden = true; find.focus(); };
  latest(was.all);
  if (was.q) { find.value = was.q; $("find-box").hidden = false; $("find-open").hidden = true; search(); }
  else if (was.iso) pick(days.findIndex((x) => x.d.toLocaleDateString("en-CA") === was.iso));
  const near = (e, tap) => {
    const r = box.getBoundingClientRect(), x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height;
    let i = Math.floor(x * days.length);
    if (!week) {
      i = Math.floor(y * lines) * 7 + Math.floor(x * 7) - skip;
      // The empty corners of a calendar, and days that have not come, pick nothing.
      if (i < 0 || i >= days.length || x < 0 || x >= 1) return;
    }
    i = Math.max(0, Math.min(days.length - 1, i));
    if (days[i].later && !on(days[i]).length) return;
    if (tap && i === at) latest(); else pick(i);
  };
  box.onpointerdown = (e) => near(e, true);
  box.onpointermove = (e) => { if (e.buttons) near(e); };
  box.onkeydown = (e) => {
    if (e.key === "Escape") return latest();
    const to = { ArrowLeft: at - 1, ArrowDown: week ? at - 1 : at < 0 ? 0 : at + 7, ArrowRight: at + 1, ArrowUp: week ? at + 1 : at - 7, Home: 0, End: last }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    pick(to);
  };
}

/** A store in a category. A tap lists its purchases, where the search reaches back that far. */
function merchantRow(m, taps) {
  const kids = [el("span", { text: calm(m.name) }, m.count > 1 ? el("span", { class: "tag", text: ` ${m.count} times` }) : null), el("span", { class: "num", text: exact(m.cents) })];
  if (!taps) return el("li", {}, ...kids);
  const go = el("button", { type: "button", class: "store" }, ...kids);
  go.addEventListener("click", () => S.look(calm(m.name)));
  return el("li", { class: "taps" }, go);
}

/** "the same days last week", or the dates once a web copy is older than the week it shows. */
function beforeName(p) {
  if (!p.before) return "an average month";
  const live = today() <= p.to || p.label.startsWith("Last"), whole = p.label.startsWith("Last");
  if (!live || whole) return span(p.before);
  return `the same days last ${p.label.endsWith("week") ? "week" : "month"}`;
}

/** One category in each of the last 8 months, oldest first. A month that is not loaded has no amount. */
function monthsOf(c, s) {
  const near = s.periods.filter((p) => /month$/.test(p.label) && p.purchases.length), known = {};
  for (const m of s.older || []) known[m.from] = { cents: (m.categories.find((x) => x[0] === c.name) || [0, 0])[1] };
  for (const p of near) known[p.from] = { cents: (p.categories.find((x) => x.name === c.name) || { cents: 0 }).cents, part: s.through < p.to };
  const have = Object.keys(known).sort(), out = [];
  if (!have.length) return out;
  for (const d = new Date(have.at(-1) + "T12:00:00"); out.length < 8; d.setMonth(d.getMonth() - 1)) {
    const from = d.toLocaleDateString("en-CA");
    if (from < have[0]) break;
    out.unshift({ w: { from }, ...(known[from] || { cents: 0, none: true }) });
  }
  return out;
}

/** One category in each week on the page, or in each month under a month, or null when there is nothing to compare. A bill's say nothing. */
function trend(c, s, month) {
  const months = month ? monthsOf(c, s) : [], by = months.filter((x) => !x.part && !x.none).length > 1 ? "month" : "week";
  const each = by === "month" ? months : s.weeks.map((w) => ({ w, cents: (w.categories.find((x) => x.name === c.name) || { cents: 0 }).cents, part: s.through < w.to }));
  const name = (x) => (by === "week" ? day(x.w.from) : new Date(x.w.from + "T12:00:00").toLocaleDateString("en-US", { month: "short" }));
  const full = each.filter((x) => !x.part && !x.none), top = Math.max(1, ...each.map((x) => x.cents));
  if (c.covered || full.length < 2 || each.filter((x) => x.cents > 0).length < 2) return null;
  const usual = full.reduce((n, x) => n + x.cents, 0) / full.length;
  return el("div", { class: "trend" },
    el("p", { class: "small", text: `${dollars(usual)} in an average ${by}, over ${by === "week" ? `the last ${full.length} full weeks` : `${full.length} full months`}.` }),
    el("div", { class: "trend-bars" + (by === "month" ? " by-month" : ""), role: "img", "aria-label": each.map((x) => `${by === "week" ? "Week of " : ""}${name(x)}: ${x.none ? "not loaded" : dollars(x.cents)}${x.part ? " so far" : ""}`).join(", ") },
      ...each.map((x, i) => el("div", { class: (x.part ? "part" : "") + (x.none || x.cents === top || i === each.length - 1 ? " key" : "") }, el("b", { text: x.none ? "?" : tiny(x.cents) }), el("i", { vars: { "--h": Math.max(0, x.cents) / top } }),
        el("span", { text: by === "month" || i === 0 || i === each.length - 1 ? name(x) : "" })))));
}

function period(p, s) {
  // The month's view is where the plan belongs.
  $("plan-box").hidden = p.label !== "This month";
  // A week picked from the bars has no button of its own, so the dates head every total.
  $("spend-when").textContent = span(p);
  $("spend-sum").textContent = exact(p.everyday_cents);
  // A month stands against what the plan leaves for one. A week has its own bar at the top of the page.
  const plan = S.monthPlan, gap = plan - Math.round(p.everyday_cents / 100), whole = /month$/.test(p.label);
  $("month-meter").hidden = !whole || !(plan > 0) || !p.purchases.length;
  if (!$("month-meter").hidden) {
    $("month-meter").querySelector("i").style.setProperty("--h", Math.min(1, Math.max(0, p.everyday_cents / 100 / plan)));
    $("month-left").textContent = `${F0.format(Math.abs(gap))} ${gap < 0 ? "over the plan" : s.through < p.to ? "left" : "under the plan"}`;
    $("month-left").className = gap < 0 ? "over" : "";
    $("month-of").textContent = `of ${F0.format(plan)} a month`;
    // A month still running has a line at the last day with purchases loaded, so the bar reads as ahead of it or behind.
    const on = s.through >= p.from && s.through < p.to, nth = Number(s.through.slice(8)), of = Number(p.to.slice(8));
    $("month-mark").hidden = $("month-day").hidden = !on;
    $("month-mark").style.setProperty("--at", nth / of);
    $("month-day").textContent = on ? `The line marks ${day(s.through)}, day ${nth} of ${of}.` : "";
  }
  // With no purchases from the month before, a month that is over stands against the average one.
  const b = p.before || (p.label === "Last month" && s.through >= p.to && p.purchases.length ? S.usual : null), d = b ? p.everyday_cents - b.everyday_cents : 0;
  $("spend-diff").textContent = !b ? "" : Math.abs(d) < 0.5 ? `The same as ${beforeName(p)}` : `${exact(Math.abs(d))} ${d > 0 ? "more" : "less"} than ${beforeName(p)}`;
  const late = s.through >= p.from ? "" : ` No purchases loaded after ${day(s.through)}.`;
  $("spend-sub").textContent = `Everyday spending.${p.covered_cents ? ` Bills were another ${exact(p.covered_cents)}.` : ""}${late}`;
  // A new week starts empty, so the one before it is a tap away.
  const last = p.purchases.length || s.through >= p.from ? null : s.weeks.findLast((w) => w.to < p.from);
  $("spend-last").hidden = !last;
  if (last) {
    $("spend-last").replaceChildren(el("span", {}, "Last week", el("span", { class: "tag", text: span(last) })), el("b", { class: "num", text: exact(last.everyday_cents) }));
    $("spend-last").onclick = () => { S.step(-1); $("spend-when").focus({ preventScroll: true }); };
  }
  dayChart(p, s);
  $("cats-than").textContent = b ? `Compared with ${beforeName(p)}${p.before ? "" : `, over ${b.months} full months`}.` : "";
  const top = Math.max(1, ...p.categories.map((c) => c.cents));
  const change = (c) => {
    if (c.covered) return "bill";
    if (!b) return "";
    const x = c.cents - (b.categories[c.name] || 0);
    return Math.abs(x) < 50 ? "the same" : `${dollars(Math.abs(x))} ${x > 0 ? "more" : "less"}`;
  };
  capped($("cats"), p.categories.map((c) => {
    const d = el("details", { class: c.covered ? "is-bill" : "" },
      el("summary", {},
        el("span", { class: "chip", "aria-hidden": "true" }, icon(c.name)),
        el("span", { class: "cat-line" }, el("span", { class: "cat-name", text: c.name }), " ", el("span", { class: "tag", text: change(c) })),
        el("span", { class: "num", text: exact(c.cents) }),
        el("span", { class: "track", "aria-hidden": "true" }, el("i", { vars: { "--h": Math.max(0, c.cents) / top } }))),
      trend(c, s, whole), capped(el("ul"), c.merchants.map((m) => merchantRow(m, s.periods[3] && p.from >= s.periods[3].from)), 5, ""));
    d.open = S.open.has(c.name);
    d.addEventListener("toggle", () => { if (d.open) S.open.add(c.name); else S.open.delete(c.name); });
    return el("li", {}, d);
  }), roomy(p) ? 8 : 5, "No purchases.");
  // Each category's bar starts at the length it had before.
  const bars = [...$("cats").querySelectorAll("summary")].map((x) => [x.querySelector(".cat-name").textContent, x.querySelector(".track i")]);
  const to = {};
  for (const [name, i] of bars) { to[name] = i.style.getPropertyValue("--h"); if (name in S.tracks) i.style.setProperty("--h", S.tracks[name]); }
  void $("cats").offsetWidth;
  for (const [name, i] of bars) i.style.setProperty("--h", to[name]);
  S.tracks = to;
}

/** A sideways swipe on the spending card shows the week before or after. The bars and buttons do the same. */
function swipes() {
  let from = null;
  $("spend").addEventListener("touchstart", (e) => {
    const t = e.touches[0];
    // The day bars take their own drags, and the screen's edge belongs to the browser's Back.
    from = e.touches.length > 1 || e.target.closest("#days") || t.clientX < 24 || t.clientX > innerWidth - 24 ? null : [t.clientX, t.clientY];
  }, { passive: true });
  $("spend").addEventListener("touchend", (e) => {
    if (!from) return;
    const t = e.changedTouches[0], x = t.clientX - from[0], y = t.clientY - from[1];
    from = null;
    if (Math.abs(x) > 60 && Math.abs(x) > 2 * Math.abs(y)) S.step(x > 0 ? -1 : 1);
  }, { passive: true });
}
