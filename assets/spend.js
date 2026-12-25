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
  $("periods").replaceChildren(...s.periods.map((p) => pick(p, el("button", { type: "button", text: label(p) }))));
  $("weeks-box").hidden = bars.length < 3;
  const top = Math.max(1, ...bars.map((p) => p.everyday_cents));
  $("weeks").replaceChildren(...bars.map((p) => {
    const part = s.through < p.to;
    return pick(p, el("button", { type: "button", class: "wk" + (part ? " part" : ""), "aria-label": `${span(p)}: ${dollars(p.everyday_cents)}${part ? " so far" : ""}`, vars: { "--h": Math.max(0, p.everyday_cents) / top } },
      el("b", { text: dollars(p.everyday_cents) }), el("i"), el("span", { text: day(p.from) })));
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
  // No day is open until one is picked, which keeps the categories close.
  $("day-list").hidden = true;
  $("day-pick").textContent = "Tap a day to see its purchases.";
  $("day-pick").classList.add("hint");
  if (last < 0) return;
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
    [...box.children].forEach((e, n) => e.classList.toggle("on", n === i));
    const text = `${longDay(days[i].d)}: ${exact(days[i].cents)}`, iso = days[i].d.toLocaleDateString("en-CA");
    $("day-pick").textContent = text;
    $("day-pick").classList.remove("hint");
    $("day-list").hidden = false;
    capped($("day-list"), p.purchases.filter((x) => x.date === iso).sort((a, b) => b.cents - a.cents).map((x) =>
      el("li", {}, el("span", {}, calm(x.name), " ", x.covered || calm(x.name) !== x.category ? el("span", { class: "tag", text: x.covered ? `${x.category}, bill` : x.category }) : null), el("span", { class: "num", text: exact(x.cents) }))), 4, "No purchases.");
    box.setAttribute("aria-valuenow", String(i + 1));
    box.setAttribute("aria-valuetext", text);
  };
  box.setAttribute("aria-valuemin", "0");
  box.setAttribute("aria-valuenow", "0");
  box.setAttribute("aria-valuetext", "No day picked");
  box.setAttribute("aria-valuemax", String(last + 1));
  const near = (e) => { const r = box.getBoundingClientRect(); pick(Math.floor(((e.clientX - r.left) / r.width) * days.length)); };
  box.onpointerdown = near;
  box.onpointermove = (e) => { if (e.buttons) near(e); };
  box.onkeydown = (e) => {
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
  $("spend-sum").textContent = exact(p.everyday_cents);
  const b = p.before, d = b ? p.everyday_cents - b.everyday_cents : 0;
  $("spend-diff").textContent = !b ? "" : d === 0 ? `The same as ${beforeName(p)}` : `${exact(Math.abs(d))} ${d > 0 ? "more" : "less"} than ${beforeName(p)}`;
  const late = s.through >= p.from ? "" : ` No purchases loaded after ${day(s.through)}.`;
  $("spend-sub").textContent = `Everyday spending, ${span(p)}.${p.covered_cents ? ` Bills were another ${exact(p.covered_cents)}.` : ""}${late}`;
  dayChart(p, s);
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
