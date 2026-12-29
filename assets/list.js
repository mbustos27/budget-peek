// budget-peek window: the shopping list.
"use strict";

/** The list as it is now: what the page came with, and every change made since. The newest one of an item wins. */
function listed() {
  const all = new Map(((S.view && S.view.list) || []).map((x) => [x.id, x]));
  for (const { at, items } of S.lists) for (const x of items) if (!all.has(x.id) || all.get(x.id).at <= at) all.set(x.id, { ...x, at });
  return [...all.values()].filter((x) => !x.gone);
}

/** The page can change the list on this computer, and on the web copy when changes can wait for the computer. */
const lists = () => !!S.view && !S.view.sample && !!S.view.list && (!globalThis.budgetPeekHosted || !!globalThis.budgetPeekSend);

function shopping(b) {
  const box = $("list-card"), rows = $("list");
  box.hidden = !(S.view && S.view.list) || (!lists() && !listed().length);
  if (box.hidden) return;
  const all = listed(), open = all.filter((x) => !x.done), done = all.filter((x) => x.done), can = lists();
  $("list-add").hidden = !can;
  $("list-count").textContent = open.length ? `${open.length} to buy` : all.length ? "All checked off" : "";
  // A price that is being typed stays put.
  const at = document.activeElement;
  const typing = at && at.dataset && at.dataset.was !== undefined && at.value !== at.dataset.was;
  if (!typing) rows.replaceChildren(...[...open, ...done].map((x) => row(x, can)));
  $("stores").replaceChildren(...stores().map((x) => el("option", { value: x })));
  const sets = packs(open, can);
  $("list-sets").hidden = !sets.length;
  capped($("list-sets"), sets, 1, "");
  tripBox(open, can);
  const priced = open.filter((x) => x.cents), sum = priced.reduce((n, x) => n + x.cents, 0), w = thisWeek(b);
  $("list-sum").className = sum ? "list-sum" : "small";
  $("list-sum").replaceChildren(...(sum ? [el("b", { text: "Total" }), " ", el("b", { class: "num", text: exact(sum) }), " ",
    el("span", { class: "tag", text: `${priced.length < open.length ? `For ${priced.length} of ${open.length} items.` : ""}${after(sum, w)}`.trim() })] : open.length && can ? ["Prices are optional. With one, the total shows here."] : []));
  $("list-clear").hidden = !can || !done.length;
}

/** What the week has left once this much of it is spent. */
function after(cents, w) {
  const left = w ? w.left - cents : 0;
  return !w ? "" : w.left <= 0 ? " Nothing is left this week." : left < 0 ? ` That is ${exact(-left)} more than what is left this week.` : ` It would leave ${floor(left)} this week.`;
}

/** What a store asks for one ounce, or whatever the item is measured in. */
const per = (o) => (o.size ? o.cents / o.size : null);
const tiniest = fmt(3);
const each = (o) => `${(per(o) < 10 ? tiniest : F2).format(per(o) / 100)} per ${o.unit}`;

/** A price that still counts today. A sale is over after its last day. */
const lasts = (o) => !o.until || o.until >= today();
const about = (o) => [o.title, o.note, o.ships ? "shipping only" : "", o.until ? `ends ${day(o.until)}` : "", o.unconfirmed ? "not confirmed at the store" : "", o.typed && o.size ? `${o.size} ${o.unit}` : "", `seen ${day(o.on)}`].filter(Boolean).join(", ");

const sameText = (a, b) => a.toLowerCase() === b.toLowerCase();

/** An item's prices with the ones typed here, the way prices.rs keeps them: the newest one from each store. */
function known(x) {
  let all = (S.view.prices || {})[x.id] || [];
  for (const { price: t } of S.typed) {
    if (t.item !== x.id) continue;
    all = all.filter((o) => !((o.typed || (t.cents && o.unconfirmed)) && sameText(o.store, t.store)));
    if (t.cents) all = [...all, { store: t.store, title: "", note: "", url: "", cents: t.cents, size: t.size, unit: t.unit, on: t.on, typed: true }];
  }
  return all;
}

/** An item's prices, the best one first and the unconfirmed ones last. Sizes compare only in the same unit; without them the lowest price is the best. */
function offers(x) {
  const all = known(x).filter(lasts), unit = (all.find((o) => o.size) || {}).unit, alike = !!unit && all.every((o) => o.size && o.unit === unit);
  return { alike, all: [...all].sort((a, b) => !!a.unconfirmed - !!b.unconfirmed || (alike ? per(a) - per(b) : 0) || a.cents - b.cents) };
}

/** "12 fl oz" to a size and its unit, a bare "12" in the unit the other prices have, or nothing. Null when it is neither. */
function sized(text, unit) {
  const m = /^(\d{1,5}(?:\.\d{1,3})?)\s*([a-z][a-z .]{0,15})?$/i.exec(text.trim());
  if (!text.trim()) return { size: null, unit: "" };
  const u = m && (m[2] || unit || "").trim().toLowerCase();
  return m && Number(m[1]) > 0 && u ? { size: Number(m[1]), unit: u } : null;
}

/** Shows a store's price at once, then sends it. One that did not get through is taken back and said. */
async function tell(x, t, text) {
  const at = S.typed.reduce((n, y) => Math.max(n, y.at + 1), Date.now());
  const it = { id: crypto.randomUUID(), at, price: { item: x.id, size: null, unit: "", on: today(), ...t } };
  S.typed.push(it);
  S.compare.add(x.id);
  relist();
  said(text);
  try {
    if (globalThis.budgetPeekSend) await globalThis.budgetPeekSend.send(it);
    else await api("POST", "/api/price", { ...it.price, at });
  } catch (e) {
    S.typed = S.typed.filter((y) => y !== it);
    relist();
    said(e.message);
  }
}

/** For a price on a shelf: the store, the price and, to compare packs, the size. */
function shelf(x, all) {
  const unit = (all.find((o) => o.size) || {}).unit || "";
  const box = (label, more) => { const i = el("input", { autocomplete: "off", "data-was": "", ...more }); return [i, el("label", {}, label, i)]; };
  const [store, a] = box("Store", { list: "stores", maxlength: "60" }), [cost, b] = box("Price", { inputmode: "decimal", placeholder: "$" }), [size, c] = box("Size, optional", { placeholder: `12 ${unit || "oz"}`, maxlength: "24" });
  // What is typed here stays when the list is drawn again.
  const typed = [store, cost, size];
  (S.drafts.get(x.id) || []).forEach((v, i) => { typed[i].value = v; });
  for (const i of typed) i.addEventListener("input", () => { if (typed.some((y) => y.value)) S.drafts.set(x.id, typed.map((y) => y.value)); else S.drafts.delete(x.id); });
  const f = el("form", { class: "shelf" }, a, b, c, el("button", { class: "quiet", text: "Add price" }));
  f.addEventListener("submit", (e) => {
    e.preventDefault();
    const name = store.value.trim(), cents = price(cost.value), s = sized(size.value, unit);
    if (!name) { said("Type the store's name."); return store.focus(); }
    if (!cents) { said("Type a price under $100,000, such as 24.99."); return cost.focus(); }
    if (!s) { said("Type a size with its unit, such as 12 oz."); return size.focus(); }
    // The same store is written the same way each time, so a trip finds it.
    const as = stores().find((y) => sameText(y, name)) || name;
    S.drafts.delete(x.id);
    store.value = cost.value = size.value = "";
    tell(x, { store: as, cents, ...s }, `${as} has ${x.name} for ${exact(cents)}.`);
  });
  return f;
}

/** Every store the page knows. */
const stores = () => [...new Set([...((S.view.trip || {}).places || []).map((p) => p.store), ...listed().flatMap((x) => known(x).map((o) => o.store))])].sort();

/** Under an item's name: where it costs the least. */
function best(x) {
  const { alike, all } = offers(x), o = all[0];
  return !o ? "" : all.length > 1 && !o.unconfirmed ? `Lowest: ${o.store}, ${alike ? each(o) : exact(o.cents)}` : `${o.store}, ${exact(o.cents)}`;
}

/** What an item's arrow opens, until it is closed again: its stores, its name and a way to take it off. */
function compare(x, can) {
  const { all } = offers(x), add = can && !S.hide;
  if ((!all.length && !can) || x.done) return [];
  const d = el("div", { class: "stores" });
  d.append(el("ul", {}, ...all.map((o, i) => {
    const shop = /^https:\/\//.test(o.url || "") ? el("a", { href: o.url, target: "_blank", rel: "noopener noreferrer", text: o.store }) : el("b", { text: o.store });
    const use = el("button", { type: "button", class: "quiet", "aria-label": `Use the price from ${o.store}`, text: "Use" });
    use.addEventListener("click", () => change([{ ...x, cents: o.cents }], `${x.name} counts as ${exact(o.cents)}.`));
    const off = el("button", { type: "button", class: "quiet drop", "aria-label": `Take off the price from ${o.store}`, text: "Take off" });
    off.addEventListener("click", () => tell(x, { store: o.store, cents: null }, `The price from ${o.store} is off.`));
    return el("li", {}, el("div", {}, shop, i || all.length < 2 || o.unconfirmed ? null : el("span", { class: "new", text: "Lowest" }),
      el("span", { class: "tag", text: about(o) }), o.typed && add ? off : null),
    el("div", { class: "num" }, exact(o.cents), o.size ? el("span", { class: "tag", text: each(o) }) : null), add && o.cents !== x.cents ? use : el("span"));
  })));
  if (add) d.append(shelf(x, all));
  if (can) d.append(naming(x));
  const more = el("button", { type: "button", class: "quiet open", "aria-label": `${can ? "Stores, name and remove" : "Stores"}: ${x.name}` });
  const show = (on) => { d.hidden = !on; more.setAttribute("aria-expanded", String(on)); S.compare[on ? "add" : "delete"](x.id); };
  show(S.compare.has(x.id));
  more.addEventListener("click", () => show(d.hidden));
  return [more, d];
}

/** Another name for an item keeps its price and its stores. */
function naming(x) {
  const name = el("input", { autocomplete: "off", maxlength: "80", enterkeyhint: "done", "data-was": x.name });
  name.value = x.name;
  name.addEventListener("change", () => {
    const text = name.value.trim();
    if (!text || text === x.name) { name.value = x.name; return; }
    name.dataset.was = name.value;
    change([{ ...x, name: text }], `${x.name} is now ${text}.`);
  });
  name.addEventListener("keydown", (e) => { if (e.key === "Enter") name.blur(); if (e.key === "Escape") { name.value = x.name; name.blur(); } });
  const gone = el("button", { type: "button", class: "quiet drop", "aria-label": `Remove ${x.name}`, text: "Remove from the list" });
  gone.addEventListener("click", () => remove([x], `${x.name} is off the list.`));
  return el("div", { class: "naming" }, el("label", {}, "Name", name), gone);
}

/** Names in one phrase. The words they all begin with are said once, so a brand is not repeated. */
function together(names) {
  const w = names.map((n) => n.split(" "));
  let i = 0;
  while (w.every((x) => i < x.length - 1 && x[i].toLowerCase() === w[0][i].toLowerCase())) i++;
  const rest = w.map((x, n) => (n ? x.slice(i) : x).join(" "));
  return `${rest.slice(0, -1).join(", ")} and ${rest.at(-1)}`;
}

const listing = (a) => (a.length > 1 ? together(a) : a[0] || "");

/** The lowest price an item has by itself, or 0. */
const lowest = (x) => offers(x).all.filter((o) => !o.unconfirmed).reduce((n, o) => (n ? Math.min(n, o.cents) : o.cents), 0);

/** A pack's price divided over its items by what they cost apart, so the total counts the pack once. */
function split(cents, apart) {
  const all = apart.every(Boolean) ? apart : apart.map(() => 1), sum = all.reduce((n, x) => n + x, 0), parts = all.map((x) => Math.floor((cents * x) / sum));
  parts[0] += cents - parts.reduce((n, x) => n + x, 0);
  return parts;
}

/** Packs that hold several of the things still to buy, against the lowest price of each one apart. The best one is first. */
function packs(open, can) {
  const all = (S.view.sets || []).flatMap((s) => {
    const items = s.items.map((id) => open.find((x) => x.id === id));
    if (!items.every(Boolean)) return [];
    const apart = items.map(lowest);
    const sum = apart.every(Boolean) ? apart.reduce((n, x) => n + x, 0) : null;
    return s.offers.filter(lasts).map((o) => ({ items, apart, o, less: sum === null ? null : sum - o.cents }));
  });
  return all.sort((a, b) => !!a.o.unconfirmed - !!b.o.unconfirmed || (b.less ?? -Infinity) - (a.less ?? -Infinity) || a.o.cents - b.o.cents).map(({ items, apart, o, less }) => {
    const parts = split(o.cents, apart), names = together(items.map((x) => x.name)), used = items.every((x, i) => x.cents === parts[i]);
    const use = el("button", { type: "button", class: "quiet", "aria-label": `Use the set from ${o.store}`, text: "Use" });
    use.addEventListener("click", () => change(items.map((x, i) => ({ ...x, cents: parts[i] })), `The ${exact(o.cents)} set is split over its ${items.length} items.`));
    const than = less === null ? "" : less === 0 ? "the same as the lowest prices apart" : `${exact(Math.abs(less))} ${less > 0 ? "less" : "more"} than the lowest prices apart`;
    const shop = `Set at ${o.store}`;
    return el("li", { class: "pack" }, el("div", {}, /^https:\/\//.test(o.url || "") ? el("a", { href: o.url, target: "_blank", rel: "noopener noreferrer", text: shop }) : el("b", { text: shop }),
      el("span", { text: names }), than ? el("span", { class: less > 0 && !o.unconfirmed ? "good" : "tag", text: than[0].toUpperCase() + than.slice(1) }) : null,
      el("span", { class: "tag", text: about(o) })),
    el("div", { class: "num" }, exact(o.cents), o.size ? el("span", { class: "tag", text: each(o) }) : null), used ? el("span", { class: "tag", text: "In total" }) : can && !S.hide ? use : el("span"));
  });
}

function row(x, can) {
  const box = el("input", { type: "checkbox", ...(x.done ? { checked: "" } : {}), ...(can ? {} : { disabled: "" }) });
  box.addEventListener("change", () => change([{ ...x, done: box.checked }], ""));
  const low = x.done ? "" : best(x), under = compare(x, can), tag = low ? el("span", { class: "tag", text: low }) : null;
  // The store's line opens the stores. It does not check the item off.
  if (tag) tag.addEventListener("click", (e) => { e.preventDefault(); under[0].click(); });
  const name = el("label", {}, box, el("span", {}, el("span", { text: x.name }), tag));
  if (!can || S.hide || x.done) return el("li", { class: x.done ? "got" : "" }, name, el("span", { class: "num", text: x.cents ? exact(x.cents) : "" }), can && x.done ? off(x) : null, ...under);
  const was = x.cents ? (x.cents / 100).toFixed(2) : "";
  const cost = el("input", { inputmode: "decimal", autocomplete: "off", placeholder: "$", "aria-label": `Price of ${x.name}`, "data-was": was });
  cost.value = was;
  cost.addEventListener("change", () => {
    const cents = price(cost.value);
    if (cents === null) { said("Type a price under $100,000, such as 24.99."); cost.setAttribute("aria-invalid", "true"); return; }
    cost.dataset.was = cost.value;
    change([{ ...x, cents: cents || null }], "");
  });
  cost.addEventListener("keydown", (e) => { if (e.key === "Enter") cost.blur(); if (e.key === "Escape") { cost.value = was; cost.blur(); } });
  return el("li", {}, name, cost, ...under);
}

function off(x) {
  const b = el("button", { type: "button", class: "quiet", "aria-label": `Remove ${x.name}`, text: "×" });
  b.addEventListener("click", () => remove([x], `${x.name} is off the list.`));
  return b;
}

const said = (...x) => $("list-said").replaceChildren(...x);

function remove(items, text) {
  const back = el("button", { type: "button", class: "quiet", text: "Undo" });
  back.addEventListener("click", () => change(items, "Back on the list."));
  change(items.map((x) => ({ ...x, gone: true })), text, back);
}

/** Shows a change at once, then sends it. One that did not get through is taken back and said. */
async function change(items, text, undo) {
  // A later change always counts as later, also within the same millisecond.
  const at = S.lists.reduce((n, x) => Math.max(n, x.at + 1), Date.now());
  const it = { id: crypto.randomUUID(), at, items: items.map(({ id, name, cents, done, gone }) => ({ id, name, cents: cents || null, done: !!done, gone: !!gone })) };
  S.lists.push(it);
  relist();
  said(text, " ", ...(undo ? [undo] : []));
  if (undo) undo.focus({ preventScroll: true });
  try {
    // A few at a time: the host takes only small changes.
    for (let i = 0; i < it.items.length; i += 4) {
      const part = it.items.slice(i, i + 4);
      if (globalThis.budgetPeekSend) await globalThis.budgetPeekSend.send({ id: i ? crypto.randomUUID() : it.id, at, items: part });
      else await api("POST", "/api/list", { at, items: part });
    }
    return true;
  } catch (e) {
    S.lists = S.lists.filter((x) => x !== it);
    relist();
    said(e.message);
    return false;
  }
}

function relist() {
  const back = keepFocus();
  shopping(sorted(S.view.budget));
  back();
}

/** A name that is on the list already is not added twice: it comes back when it was checked off, and takes a new price. */
function adding(name, cents) {
  const same = listed().filter((x) => sameText(x.name, name)), x = same.find((y) => !y.done) || same[0];
  if (!x) return [{ id: crypto.randomUUID(), name, cents }, `${name} is on the list.`];
  if (!x.done && (!cents || cents === x.cents)) return [null, `${x.name} is already on the list.`];
  return [{ ...x, done: false, cents: cents || x.cents }, x.done ? `${x.name} is back on the list.` : `${x.name} is already on the list. Its price is now ${exact(cents)}.`];
}

function listBox() {
  const name = $("list-name"), cost = $("list-price");
  $("list-add").addEventListener("submit", async (e) => {
    e.preventDefault();
    const text = name.value.trim(), cents = price(cost.value);
    if (!text) return name.focus();
    if (cents === null) { said("Type a price under $100,000, such as 24.99."); return cost.focus(); }
    const typed = [name.value, cost.value], [item, words] = adding(text, cents);
    name.value = cost.value = "";
    name.focus();
    if (!item) return said(words);
    if (!await change([item], words) && !name.value) [name.value, cost.value] = typed;
  });
  $("list-clear").addEventListener("click", () => {
    const got = listed().filter((x) => x.done);
    remove(got, `${got.length} checked item${got.length === 1 ? " is" : "s are"} off the list.`);
  });
}
