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
  if (!(at && at.dataset && at.dataset.was !== undefined && at.value !== at.dataset.was)) rows.replaceChildren(...[...open, ...done].map((x) => row(x, can)));
  const priced = open.filter((x) => x.cents), sum = priced.reduce((n, x) => n + x.cents, 0), w = thisWeek(b);
  const left = w ? w.left - sum : 0;
  $("list-sum").textContent = !sum ? (open.length && can ? "Prices are optional. With one, the total shows here." : "")
    : `${exact(sum)}${priced.length < open.length ? ` for ${priced.length} of ${open.length}` : " in all"}.${!w ? "" : w.left <= 0 ? " Nothing is left this week." : left < 0 ? ` That is ${exact(-left)} more than what is left this week.` : ` It would leave ${floor(left)} this week.`}`;
  $("list-clear").hidden = !can || !done.length;
}

/** What a store asks for one ounce, or whatever the item is measured in. */
const per = (o) => (o.size ? o.cents / o.size : null);
const tiniest = fmt(3);
const each = (o) => `${(per(o) < 10 ? tiniest : F2).format(per(o) / 100)} per ${o.unit}`;

/** An item's prices, the best one first. Sizes compare only in the same unit; without them the lowest price is the best. */
function offers(x) {
  const all = ((S.view.prices || {})[x.id] || []), unit = (all.find((o) => o.size) || {}).unit, alike = !!unit && all.every((o) => o.size && o.unit === unit);
  return { alike, all: [...all].sort((a, b) => (alike ? per(a) - per(b) : 0) || a.cents - b.cents) };
}

/** The stores under an item, open until it is closed again. */
function compare(x, can) {
  const { alike, all } = offers(x);
  if (!all.length || x.done) return null;
  const best = all[0], d = el("details", { class: "stores" });
  d.append(el("summary", {}, el("span", { text: all.length > 1 ? `Lowest: ${best.store}, ${alike ? each(best) : exact(best.cents)}` : `${best.store}, ${exact(best.cents)}` })));
  d.append(el("ul", {}, ...all.map((o, i) => {
    const shop = /^https:\/\//.test(o.url || "") ? el("a", { href: o.url, target: "_blank", rel: "noopener noreferrer", text: o.store }) : el("b", { text: o.store });
    const use = el("button", { type: "button", class: "quiet", "aria-label": `Use the price from ${o.store}`, text: "Use" });
    use.addEventListener("click", () => change([{ ...x, cents: o.cents }], `${x.name} counts as ${exact(o.cents)}.`));
    return el("li", {}, el("div", {}, shop, i || all.length < 2 ? null : el("span", { class: "new", text: "Lowest" }),
      el("span", { class: "tag", text: [o.title, o.note, `seen ${day(o.on)}`].filter(Boolean).join(", ") })),
    el("div", { class: "num" }, exact(o.cents), o.size ? el("span", { class: "tag", text: each(o) }) : null), can && !S.hide && o.cents !== x.cents ? use : el("span"));
  })));
  d.open = S.compare.has(x.id);
  d.addEventListener("toggle", () => S.compare[d.open ? "add" : "delete"](x.id));
  return d;
}

function row(x, can) {
  const box = el("input", { type: "checkbox", ...(x.done ? { checked: "" } : {}), ...(can ? {} : { disabled: "" }) });
  box.addEventListener("change", () => change([{ ...x, done: box.checked }], ""));
  const name = el("label", {}, box, el("span", { text: x.name }));
  if (!can || S.hide || x.done) return el("li", { class: x.done ? "got" : "" }, name, el("span", { class: "num", text: x.cents ? exact(x.cents) : "" }), can ? off(x) : null, compare(x, can));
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
  return el("li", {}, name, cost, off(x), compare(x, can));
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

function listBox() {
  const name = $("list-name"), cost = $("list-price");
  $("list-add").addEventListener("submit", async (e) => {
    e.preventDefault();
    const text = name.value.trim(), cents = price(cost.value);
    if (!text) return name.focus();
    if (cents === null) { said("Type a price under $100,000, such as 24.99."); return cost.focus(); }
    const typed = [name.value, cost.value];
    name.value = cost.value = "";
    name.focus();
    if (!await change([{ id: crypto.randomUUID(), name: text, cents }], `${text} is on the list.`) && !name.value) [name.value, cost.value] = typed;
  });
  $("list-clear").addEventListener("click", () => {
    const got = listed().filter((x) => x.done);
    remove(got, `${got.length} checked item${got.length === 1 ? " is" : "s are"} off the list.`);
  });
}
