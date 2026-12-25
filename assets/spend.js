// budget-peek window: what was spent, by week, day and category.
"use strict";

const span = (p) => `${day(p.from)} to ${day(p.to)}`;

function spending(b) {
  const s = b.spending;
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
  const top = Math.max(1, ...bars.map((p) => p.everyday_cents));
  $("weeks").replaceChildren(...bars.map((p) => {
    const part = s.through < p.to;
    return pick(p, el("button", { type: "button", class: "wk" + (part ? " part" : ""), "aria-label": `${span(p)}: ${dollars(p.everyday_cents)}${part ? " so far" : ""}`, vars: { "--h": Math.max(0, p.everyday_cents) / top } },
      el("b", { text: brief(p.everyday_cents) }), el("i"), el("span", { text: day(p.from) })));
  }));
  // Swiping goes from week to week. A month has nothing beside it to go to.
  S.step = (n) => {
    const i = bars.findIndex((p) => p.from === (s.periods.slice(0, 2).find((x) => x.label === S.period) || {}).from || key(p) === S.period);
    const to = i < 0 ? null : bars[i + n];
    if (to) { S.period = key(to); S.open.clear(); mark(); period(to, s); }
  };
  mark();
  period(all.find((p) => key(p) === S.period), s);
}

/** Icons for common category names; any other name gets its first letter. */
const ICONS = { groceries: "🛒", "snacks & drinks": "🥤", other: "🧾", "dining out": "🍽️", coffee: "☕", fuel: "⛽", shopping: "🛍️", entertainment: "🎬", health: "💊", travel: "✈️", cash: "💵", phone: "📱", subscriptions: "🔁", insurance: "🛡️", car: "🚗", housing: "🏠", education: "📚", fees: "🧾", "gifts & donations": "🎁", "friends & family": "💞", "personal care": "🧴", "transit & rideshare": "🚌", "not sorted yet": "?" };

const longDay = (d) => d.toLocaleDateString("en-US", { weekday: "short", month: "short", day: "numeric" });

/** A purchase that opens to its category. One is open at a time, and Escape or a second tap closes it. */
function sorter(x, kids) {
  const d = el("details", {}, el("summary", {}, ...kids));
  d.addEventListener("toggle", () => {
    if (!d.open) { if (S.sorting === d) S.sorting = null; return; }
    if (S.sorting && S.sorting !== d) S.sorting.open = false;
    S.sorting = d;
    if (d.children.length > 1) return;
    const pick = el("select", {}, ...sorts().map((c) => el("option", { value: c, text: c })));
    const now = (waits(x) || { move: x }).move.category;
    if (!sorts().includes(now)) pick.prepend(el("option", { value: "", text: now }));
    pick.value = sorts().includes(now) ? now : "";
    const one = el("button", { type: "button", class: "quiet", text: "Only this one" }), all = el("button", { type: "button", class: "quiet", text: "Every one from this store" });
    const said = el("p", { class: "small", role: "alert" });
    const same = () => { one.disabled = all.disabled = !pick.value || pick.value === now; };
    const go = (always) => async () => {
      one.disabled = all.disabled = true;
      try { await move("/api/sort", { date: x.date, name: x.name, cents: x.cents, category: pick.value, always }, `${calm(x.name)} is in ${pick.value}.`); } catch (e) { said.textContent = e.message; same(); }
    };
    pick.addEventListener("change", () => { said.textContent = ""; same(); });
    one.addEventListener("click", go(false));
    all.addEventListener("click", go(true));
    same();
    d.append(el("div", { class: "sorter" }, el("label", {}, "Category", pick), one, all, said));
  });
  d.addEventListener("keydown", (e) => { if (e.key === "Escape" && d.open) { d.open = false; d.querySelector("summary").focus(); } });
  return d;
}

/** One bar per day. A tap, a drag or the arrow keys pick a day, and its purchases show under the bars. */
function dayChart(p, s) {
  const box = $("days"), week = p.days.length === 7, top = Math.max(1, ...p.days);
  const days = p.days.map((cents, i) => {
    const d = new Date(p.from + "T12:00:00");
    d.setDate(d.getDate() + i);
    return { cents, d, later: d.toLocaleDateString("en-CA") > s.through };
  });
  const last = days.filter((x) => !x.later).length - 1;
  $("day-pick").hidden = box.hidden = last < 0;
  $("day-list").hidden = $("day-hint").hidden = last < 0;
  if (last < 0) return;
  const fresh = (x) => !!S.since && !!x.seen && x.seen > S.since;
  const rows = (a, none, when) => capped($("day-list"), a.map((x) => {
    const tag = [when ? longDay(new Date(x.date + "T12:00:00")) : "", x.covered || calm(x.name) !== x.category ? (x.covered ? `${x.category}, bill` : x.category) : ""].filter(Boolean).join(", ");
    const to = waits(x);
    const kids = [el("span", {}, calm(x.name), " ", ...(fresh(x) ? [el("span", { class: "new", text: "New" }), " "] : []), tag ? el("span", { class: "tag", text: tag }) : null, ...(to ? [" ", el("span", { class: "tag", text: `to ${to.move.category} with the next update` })] : [])), el("span", { class: "num", text: exact(x.cents) })];
    return sorts() ? el("li", { class: "sortable" }, sorter(x, kids)) : el("li", {}, ...kids);
  }), when ? 3 : 4, none);
  /** Purchases by store or category, in both months the page has. Emptying the box or Escape goes back. */
  const find = $("find");
  const search = () => {
    const q = find.value.trim().toLowerCase();
    if (!q) return latest(true);
    const months = [s.periods[3], s.periods[2]], hits = months.flatMap((m) => m.purchases).filter((x) => `${calm(x.name)}\n${x.category}`.toLowerCase().includes(q));
    at = -1;
    for (const e of box.children) e.classList.remove("on");
    $("day-pick").textContent = `${hits.length} purchase${hits.length === 1 ? "" : "s"}, ${exact(hits.reduce((n, x) => n + x.cents, 0))}`;
    $("day-hint").textContent = `From ${day(months[0].from)} to ${day(s.through)}. Bills are included.`;
    rows(hits.sort((a, b) => b.date.localeCompare(a.date) || b.cents - a.cents), "None with that name.", true);
  };
  find.oninput = search;
  find.onkeydown = (e) => { if (e.key === "Escape") { find.value = ""; latest(true); } };
  /** Without a picked day, the newest purchases show, and the button under them shows the rest. */
  const latest = (open) => {
    at = -1;
    find.value = "";
    for (const e of box.children) e.classList.remove("on");
    const n = p.purchases.filter(fresh).length;
    $("day-pick").textContent = n ? `Latest purchases, ${n} new since ${day(S.since)}` : "Latest purchases";
    $("day-hint").textContent = "Tap a day above to see only that day.";
    rows([...p.purchases].sort((a, b) => fresh(b) - fresh(a) || b.date.localeCompare(a.date) || b.cents - a.cents), "No purchases.", true);
    // The search box comes with the whole list, so the short page stays short.
    const more = [...$("day-list").children].map((x) => x.querySelector("button.quiet")).find(Boolean);
    $("find-box").hidden = !open;
    if (more) more.addEventListener("click", () => { $("find-box").hidden = more.getAttribute("aria-expanded") !== "true"; });
    if (more && open) more.click();
    box.setAttribute("aria-valuenow", "0");
    box.setAttribute("aria-valuetext", "No day picked");
  };
  box.classList.toggle("week", week);
  // The same bars stay in place, so they move to the next week's heights.
  if (box.children.length !== days.length) box.replaceChildren(...days.map(() => el("div", {}, el("b"), el("i"), el("span"))));
  days.forEach((x, i) => {
    const bar = box.children[i], [b, , at] = bar.children;
    bar.className = "day" + (x.later ? " later" : x.cents > 0 ? "" : " none");
    bar.style.setProperty("--h", Math.max(0, x.cents) / top);
    b.textContent = week && !x.later ? dollars(x.cents) : "";
    at.textContent = week ? x.d.toLocaleDateString("en-US", { weekday: "short" }) : i % 7 === 0 ? String(x.d.getDate()) : "";
  });
  let at = -1;
  const pick = (i) => {
    i = Math.max(0, Math.min(last, i));
    if (i === at) return;
    at = i;
    $("find-box").hidden = true;
    [...box.children].forEach((e, n) => e.classList.toggle("on", n === i));
    const text = `${longDay(days[i].d)}: ${exact(days[i].cents)}`, iso = days[i].d.toLocaleDateString("en-CA");
    $("day-pick").textContent = text;
    $("day-hint").textContent = "Tap the same day again to see the latest.";
    rows(p.purchases.filter((x) => x.date === iso).sort((a, b) => b.cents - a.cents), "No purchases.");
    box.setAttribute("aria-valuenow", String(i + 1));
    box.setAttribute("aria-valuetext", text);
  };
  box.setAttribute("aria-valuemin", "0");
  box.setAttribute("aria-valuemax", String(last + 1));
  latest();
  const near = (e, tap) => {
    const r = box.getBoundingClientRect(), i = Math.max(0, Math.min(last, Math.floor(((e.clientX - r.left) / r.width) * days.length)));
    if (tap && i === at) latest(); else pick(i);
  };
  box.onpointerdown = (e) => near(e, true);
  box.onpointermove = (e) => { if (e.buttons) near(e); };
  box.onkeydown = (e) => {
    if (e.key === "Escape") return latest();
    const to = { ArrowLeft: at - 1, ArrowDown: at - 1, ArrowRight: at + 1, ArrowUp: at + 1, Home: 0, End: last }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    pick(to);
  };
}

function merchantRow(m) {
  return el("li", {}, el("span", { text: calm(m.name) }, m.count > 1 ? el("span", { class: "tag", text: ` ${m.count} times` }) : null), el("span", { class: "num", text: exact(m.cents) }));
}

/** "the same days last week", or the dates once a web copy is older than the week it shows. */
function beforeName(p) {
  const live = today() <= p.to || p.label.startsWith("Last"), whole = p.label.startsWith("Last");
  if (!live || whole) return span(p.before);
  return `the same days last ${p.label.endsWith("week") ? "week" : "month"}`;
}

function period(p, s) {
  // The month's view is where the plan belongs.
  $("plan-box").hidden = p.label !== "This month";
  $("spend-sum").textContent = exact(p.everyday_cents);
  const b = p.before, d = b ? p.everyday_cents - b.everyday_cents : 0;
  $("spend-diff").textContent = !b ? "" : d === 0 ? `The same as ${beforeName(p)}` : `${exact(Math.abs(d))} ${d > 0 ? "more" : "less"} than ${beforeName(p)}`;
  const late = s.through >= p.from ? "" : ` No purchases loaded after ${day(s.through)}.`;
  $("spend-sub").textContent = `Everyday spending, ${span(p)}.${p.covered_cents ? ` Bills were another ${exact(p.covered_cents)}.` : ""}${late}`;
  dayChart(p, s);
  $("cats-h").textContent = b ? `By category, against ${beforeName(p)}` : "By category";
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
        el("span", { class: "chip", "aria-hidden": "true", text: ICONS[c.name.toLowerCase()] || c.name.slice(0, 1) }),
        el("span", { class: "cat-line" }, el("span", { class: "cat-name", text: c.name }), " ", el("span", { class: "tag", text: change(c) })),
        el("span", { class: "num", text: exact(c.cents) }),
        el("span", { class: "track", "aria-hidden": "true" }, el("i", { vars: { "--h": Math.max(0, c.cents) / top } }))),
      capped(el("ul"), c.merchants.map(merchantRow), 5, ""));
    d.open = S.open.has(c.name);
    d.addEventListener("toggle", () => { if (d.open) S.open.add(c.name); else S.open.delete(c.name); });
    return el("li", {}, d);
  }), 5, "No purchases.");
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
