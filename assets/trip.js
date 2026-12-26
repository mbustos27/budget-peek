// budget-peek window: the cheapest trip for the shopping list, with the gas for the whole drive.
"use strict";

const ownTrip = () => { try { return JSON.parse(kept("trip") || "{}"); } catch (_) { return {}; /* Not readable, so not used. */ } };
const branch = (p) => `${p.store}, ${p.at}`;
/** Stores left out on this device, such as one that closed. */
const shut = () => ownTrip().shut || [];

/** The trip's settings. A gas price or mileage typed on this device counts until the computer has a newer one. */
function tripSet() {
  const t = S.view && S.view.trip;
  if (!t) return null;
  const own = ownTrip(), newer = own.gas > 0 && own.gas_on >= t.gas_on;
  return { ...t, ...(newer ? { gas: own.gas, gas_on: own.gas_on, gas_from: "typed here" } : {}), ...(own.mpg > 0 && own.was === t.mpg ? { mpg: own.mpg } : {}) };
}

/** Every way to pick up to `most` of n places. */
function picks(n, most) {
  let all = [[]];
  for (let i = 0; i < n; i++) all = all.concat(all.filter((x) => x.length < most).map((x) => [...x, i]));
  return all.slice(1);
}

/** The shortest loop from the start through these places and back. */
function loop(t, stops) {
  let best = null;
  const go = (at, left, miles, minutes, order) => {
    if (best && miles + t.miles[at][0] >= best.miles) return;
    if (!left.length) { best = { miles: miles + t.miles[at][0], minutes: minutes + t.minutes[at][0], order }; return; }
    for (const p of left) go(p + 1, left.filter((x) => x !== p), miles + t.miles[at][p + 1], minutes + t.minutes[at][p + 1], [...order, p]);
  };
  go(0, stops, 0, 0, []);
  return best;
}

/** The least that all the items cost with these offers, singles and sets together. */
function cheapest(ids, deals) {
  const memo = new Map();
  const go = (left) => {
    if (!left.length) return { cents: 0, deals: [] };
    const key = left.join();
    if (memo.has(key)) return memo.get(key);
    let best = null;
    for (const d of deals) {
      if (!d.ids.includes(left[0])) continue;
      const rest = go(left.filter((x) => !d.ids.includes(x)));
      if (rest && (!best || rest.cents + d.o.cents < best.cents)) best = { cents: rest.cents + d.o.cents, deals: [d, ...rest.deals] };
    }
    memo.set(key, best);
    return best;
  };
  return go(ids);
}

/** Whole trips that get everything a store nearby has a price for, the cheapest first. */
function trips(t, open, rumors) {
  const same = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();
  const gone = shut(), near = (o) => !o.ships && lasts(o) && t.places.some((p) => !gone.includes(branch(p)) && same(p.store, o.store));
  const single = open.flatMap((x) => ((S.view.prices || {})[x.id] || []).map((o) => ({ ids: [x.id], o })));
  const sets = (S.view.sets || []).filter((s) => s.items.every((id) => open.some((x) => x.id === id))).flatMap((s) => s.offers.map((o) => ({ ids: s.items, o })));
  const all = [...single, ...sets].filter((d) => near(d.o)), sure = all.filter((d) => !d.o.unconfirmed);
  // Both kinds of trip buy the same things, or their totals could not be compared.
  const items = open.filter((x) => sure.some((d) => d.ids.includes(x.id)));
  const ids = items.map((x) => x.id), use = (rumors ? all : sure).filter((d) => d.ids.every((id) => ids.includes(id)));
  const out = [];
  if (ids.length) for (const stops of picks(t.places.length, 4)) {
    if (stops.some((i) => gone.includes(branch(t.places[i])))) continue;
    const at = stops.map((i) => t.places[i].store);
    if (at.some((s, i) => at.findIndex((x) => same(x, s)) !== i)) continue;
    const buy = cheapest(ids, use.filter((d) => at.some((s) => same(s, d.o.store))));
    // A stop with nothing to pick up is the shorter trip with a detour.
    if (!buy || !at.every((s) => buy.deals.some((d) => same(d.o.store, s)))) continue;
    const way = loop(t, stops), gas = Math.round((way.miles / t.mpg) * t.gas * 100);
    out.push({ ...way, gas, goods: buy.cents, deals: buy.deals, total: buy.cents + gas });
  }
  return { items, all: out.sort((a, b) => a.total - b.total || a.minutes - b.minutes) };
}

const storesOf = (t, x) => names(x.order.map((i) => t.places[i].store));
const mins = (n) => `${Math.max(1, Math.round(n))} min`;

function tripBox(open, can) {
  const box = $("trip"), t = tripSet(), found = t ? trips(t, open, false) : null, best = found && found.all[0];
  // A number that is being typed stays put.
  const at = document.activeElement;
  if (at && at.dataset && at.dataset.trip !== undefined && at.value !== at.dataset.trip) return;
  const gone = t ? t.places.map(branch).filter((x) => shut().includes(x)) : [];
  const leave = (list, text) => {
    kept("trip", JSON.stringify({ ...ownTrip(), shut: list }));
    relist();
    said(text);
  };
  const back = () => {
    const b = el("button", { type: "button", class: "quiet", text: "Put back" });
    b.addEventListener("click", () => leave([], "Every store counts again."));
    return el("p", { class: "small" }, `Left out on this device: ${gone.join("; ")}. `, b);
  };
  box.hidden = !best && !gone.length;
  if (box.hidden) return;
  if (!best) return box.replaceChildren(back());
  const next = found.all[1], who = (x) => (storesOf(t, x) === storesOf(t, best) ? `${storesOf(t, x)}, ${t.places[x.order[0]].at}` : storesOf(t, x));
  const drive = (x) => { const d = Math.round(x.minutes) - Math.round(best.minutes); return d ? `${Math.abs(d)} min ${d > 0 ? "more" : "less"} driving` : "about the same drive"; };
  const lines = [];
  if (next) lines.push(`Next: ${who(next)}, ${exact(next.total)} with gas, ${drive(next)}.`);
  // One more stop that has lower prices, and costs more than it saves.
  const stop = found.all.filter((x) => x.order.length > best.order.length && x.goods < best.goods).sort((a, b) => a.goods - b.goods)[0];
  if (stop) lines.push(`Going to ${storesOf(t, stop)} saves ${exact(best.goods - stop.goods)} on prices and takes ${exact(stop.gas - best.gas)} more gas.`);
  const rumor = trips(t, open, true).all[0];
  if (rumor && rumor.total < best.total) lines.push(`With prices not confirmed at the store: ${rumor.order.map((i) => branch(t.places[i])).join(" and ")}: ${exact(rumor.total)} with gas, ${exact(best.total - rumor.total)} less, ${drive(rumor)}.`);
  const out = open.filter((x) => !found.items.includes(x)).map((x) => x.name);
  if (out.length) lines.push(`Not counted, with no confirmed price at a store nearby: ${names(out)}.`);
  const week = after(best.total, thisWeek(S.view.budget));
  const name = (id) => open.find((x) => x.id === id).name;
  const d = el("details", {}, el("summary", {}, el("span", {}, el("b", { text: `Cheapest trip: ${storesOf(t, best)}` }), el("span", { class: "tag", text: `${exact(best.total)} with ${exact(best.gas)} of gas${week && `.${week}`}` }))));
  const use = el("button", { type: "button", class: "quiet", text: "Use these prices" });
  use.addEventListener("click", () => change(best.deals.flatMap(({ ids, o }) => {
    const items = ids.map((id) => open.find((x) => x.id === id)), parts = split(o.cents, items.map(lowest));
    return items.map((x, i) => ({ ...x, cents: parts[i] }));
  }), "The list has this trip's prices."));
  const input = (label, key, value, step) => {
    const i = el("input", { inputmode: "decimal", autocomplete: "off", "data-trip": String(value) });
    i.value = String(value);
    i.addEventListener("change", () => {
      const n = Number(i.value.replace("$", "").trim());
      if (!(n > 0 && n < step)) { i.setAttribute("aria-invalid", "true"); said(`Type a number above 0 and under ${step}.`); return; }
      kept("trip", JSON.stringify({ ...ownTrip(), [key]: n, ...(key === "gas" ? { gas_on: today() } : { was: S.view.trip.mpg }) }));
      i.dataset.trip = i.value;
      said("");
      relist();
    });
    i.addEventListener("keydown", (e) => { if (e.key === "Enter") i.blur(); if (e.key === "Escape") { i.value = i.dataset.trip; i.blur(); } });
    return el("label", {}, label, i);
  };
  const omit = (p) => {
    const b = el("button", { type: "button", class: "quiet", "aria-label": `Leave out ${branch(p)}`, text: "Leave out" });
    b.addEventListener("click", () => leave([...shut(), branch(p)], `${branch(p)} is left out on this device.`));
    return b;
  };
  d.append(el("div", {},
    el("ul", { class: "rows" }, ...best.order.map((i) => el("li", {}, el("div", {}, el("b", { text: t.places[i].store }), el("span", { class: "tag", text: [t.places[i].at, listing(best.deals.filter((x) => x.o.store.toLowerCase() === t.places[i].store.toLowerCase()).flatMap((x) => x.ids.map(name)))].filter(Boolean).join(". ") }), omit(t.places[i])),
      el("span", { class: "num", text: exact(best.deals.filter((x) => x.o.store.toLowerCase() === t.places[i].store.toLowerCase()).reduce((n, x) => n + x.o.cents, 0)) }))),
    el("li", {}, el("div", {}, el("b", { text: "Gas" }), el("span", { class: "tag", text: `${best.miles.toFixed(1)} miles there and back, ${mins(best.minutes)} of driving` })), el("span", { class: "num", text: exact(best.gas) }))),
    ...lines.map((x) => el("p", { class: "small", text: x })),
    gone.length ? back() : null,
    can && !S.hide ? use : null,
    el("div", { class: "trip-set" }, input("Gas, $ per gallon", "gas", t.gas.toFixed(2), 100), input("Miles per gallon", "mpg", t.mpg, 500)),
    el("p", { class: "small", text: `${t.car ? `${t.car}. ` : ""}Gas price from ${day(t.gas_on)}${t.gas_from ? `, ${t.gas_from}` : ""}. Distances are estimates. One of each item, before tax.` })));
  d.open = S.compare.has("trip");
  d.addEventListener("toggle", () => S.compare[d.open ? "add" : "delete"]("trip"));
  box.replaceChildren(d);
}
