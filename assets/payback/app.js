// payback window. Every name and memo is placed with textContent.
"use strict";

const $ = (id) => document.getElementById(id);
const form = $("add");
const S = { data: null, shown: "", hide: false, closed: false, paying: null, all: new Set(), bought: [], picked: null };

function el(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === "text") e.textContent = v;
    else if (k === "click") e.addEventListener("click", v);
    else e.setAttribute(k, v);
  }
  e.append(...kids.filter((k) => k != null));
  return e;
}

const F0 = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 0 });
const F2 = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });
/** Every amount on the page comes through here, so hiding them leaves none behind. */
const money = (c) => (S.hide ? "$•••" : (c % 100 ? F2 : F0).format(c / 100));
const day = (s) => {
  const year = s.slice(0, 4) !== today().slice(0, 4) ? { year: "numeric" } : {};
  return new Date(s + "T12:00:00").toLocaleDateString("en-US", { month: "short", day: "numeric", ...year });
};
const today = () => {
  const n = new Date();
  return `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, "0")}-${String(n.getDate()).padStart(2, "0")}`;
};
const ago = (n) => (n <= 0 ? "today" : n === 1 ? "1 day ago" : `${n} days ago`);
const button = (text, click, quiet) => el("button", { type: "button", class: quiet ? "quiet" : "", text, click });

/* ---------- talking to the server ---------- */

async function call(path, body) {
  const r = await fetch(path, { method: body === undefined ? "GET" : "POST", headers: { "X-Payback": "1" }, body, cache: "no-store" });
  const v = await r.json();
  if (!r.ok) throw new Error(v.error);
  return v;
}

function status(text, bad, undo) {
  $("status").textContent = S.hide ? text.replace(/\$[\d,.]*\d/g, "$•••") : text;
  $("bar").classList.toggle("bad", !!bad);
  $("undo").hidden = !undo;
  $("same").hidden = true;
}

function take(v) {
  const s = JSON.stringify([v.ledger, v.purchases]) + today();
  $("version").textContent = v.version;
  if (s === S.shown) return;
  S.shown = s;
  S.data = v.ledger;
  S.bought = v.purchases;
  draw();
}

/** Sends one change. True when it was made. */
async function act(a) {
  try {
    const v = await call("/api/do", JSON.stringify(a));
    S.paying = null;
    S.shown = "";
    take(v);
    status(v.said, false, true);
    if ((a.do === "payback" && a.owed === null) || a.do === "other") offerSame(a);
    ($("same").hidden ? $("undo") : $("same")).focus({ preventScroll: true });
    return true;
  } catch (e) {
    status(e instanceof TypeError ? "The payback program is not running. Nothing was changed." : e.message, true);
    return false;
  }
}

/** After one payment is sorted, offers the same for the rest with that name. */
function offerSame(a) {
  const from = S.data.payments.find((p) => p.id === a.payment).from;
  const n = S.data.payments.filter((p) => p.sort === "unsorted" && p.from === from).length;
  if (!n) return;
  $("same").textContent = `Same for ${n} more from ${from}`;
  $("same").onclick = () => act({ do: "same", payment: a.payment });
  $("same").hidden = false;
}

/** A message about everything one person still owes, ready to paste. Amounts are real even while the page hides them. */
async function remind(who) {
  const real = (c) => (c % 100 ? F2 : F0).format(c / 100);
  const mine = S.data.open.filter((o) => o.who.toLowerCase() === who.toLowerCase());
  const parts = mine.map((o) => `${real(o.open)}${o.what ? ` for ${o.what}` : ""} (${day(o.date)})`);
  const total = mine.length > 1 ? `${real(mine.reduce((n, o) => n + o.open, 0))}: ` : "";
  const text = `Hi ${who.split(" ")[0]}, a reminder about ${total}${new Intl.ListFormat("en-US").format(parts)}. Thanks!`;
  try {
    await navigator.clipboard.writeText(text);
    status(`Copied: ${text}`);
  } catch (_) {
    status(`The browser did not allow copying. The message: ${text}`, true);
  }
}

async function poll() {
  if (S.closed || S.paying !== null) return;
  try {
    const first = !S.data;
    take(await call("/api/ledger"));
    if (first || S.lost) status("");
    S.lost = false;
  } catch (e) {
    S.lost = true;
    status(e instanceof TypeError ? "The payback program is not running. These are the last numbers it sent." : e.message, true);
  }
}

/* ---------- drawing ---------- */

/** Shows the first n rows, and a button for the rest. */
function fill(id, rows, n, none) {
  const list = $(id);
  if (!rows.length) return list.replaceChildren(el("li", { class: "none", text: none }));
  const all = S.all.has(id);
  list.replaceChildren(...(all ? rows : rows.slice(0, n)));
  if (rows.length > n) {
    list.append(el("li", { class: "more" }, button(all ? "Show fewer" : `Show ${rows.length - n} more`, () => {
      if (all) S.all.delete(id); else S.all.add(id);
      draw();
      $(id).querySelector(".more button").focus();
    }, true)));
  }
}

const SEEN = { bank: "in the bank", email: "email only, not matched to the bank", missing: "email only, and the bank has no such deposit", hand: "entered by hand" };

function payment(p, acts) {
  const about = [p.memo && `“${p.memo}”`, `${p.service === "By hand" ? "" : p.service + ", "}${SEEN[p.seen]}`];
  return el("li", {},
    el("div", { class: "line" }, el("span", { text: p.from }), el("span", { class: "num", text: money(p.cents) })),
    el("p", { class: "tag" + (p.seen === "missing" ? " bad" : "") , text: [day(p.date), ...about.filter(Boolean)].join(" · ") }),
    ...acts);
}

function toSort(p) {
  const open = S.data.open.filter((o) => p.fits.includes(o.id)).slice(0, 3);
  return payment(p, [el("div", { class: "acts" },
    ...open.map((o) => button(`For ${o.what || "what they owe"} (${money(o.open)} open)`, () => act({ do: "payback", payment: p.id, owed: o.id }))),
    button("Paid me back", () => act({ do: "payback", payment: p.id, owed: null }), open.length > 0),
    button("Not a payback", () => act({ do: "other", payment: p.id }), true),
    p.link && el("a", { href: p.link, target: "_blank", rel: "noreferrer", class: "mail", text: "Open the email" }))]);
}

const BY = { memo: "from the memo", amount: "matched by name and amount", you: "" };

function sorted(p) {
  const what = p.sort === "payback" ? (p.toward.length ? "Paid back: " + p.toward.join(", ") : "Payback") : "Not a payback";
  const open = p.sort === "payback" && p.free > 0 ? S.data.open.filter((o) => p.fits.includes(o.id)).slice(0, 3) : [];
  return payment(p, [
    el("p", { class: "tag", text: [what, BY[p.by]].filter(Boolean).join(", ") }),
    p.seen !== "hand" && el("div", { class: "acts" },
      ...open.map((o) => button(`Put toward ${o.what || "what they owe"}`, () => act({ do: "payback", payment: p.id, owed: o.id }), true)),
      button("Sort again", () => act({ do: "unsort", payment: p.id }), true)),
  ].filter(Boolean));
}

function owed(o) {
  const acts = el("div", { class: "acts" });
  if (S.paying === o.id) {
    const amount = el("input", { inputmode: "decimal", autocomplete: "off", "aria-label": `Amount ${o.who} paid`, value: S.hide ? "" : (o.open / 100).toFixed(2), placeholder: "All of it" });
    const back = () => { S.paying = null; draw(); $("owed-list").querySelector(`[data-pay="${o.id}"]`)?.focus(); };
    const row = el("form", { class: "acts" }, amount, el("button", { type: "submit", text: "Save" }), button("Cancel", back, true));
    row.addEventListener("submit", (e) => { e.preventDefault(); act({ do: "paid", owed: o.id, amount: amount.value.trim() || null }); });
    row.addEventListener("keydown", (e) => { if (e.key === "Escape") back(); });
    setTimeout(() => amount.select());
    return owedRow(o, row);
  }
  const paid = button("They paid", () => { S.paying = o.id; draw(); });
  paid.dataset.pay = o.id;
  acts.append(paid, button("Copy a reminder", () => remind(o.who), true), button("Write off", () => act({ do: "writeoff", owed: o.id }), true), button("Remove", () => act({ do: "remove", owed: o.id }), true));
  return owedRow(o, acts);
}

function owedRow(o, acts) {
  let bar = null;
  if (o.open < o.cents) {
    const i = el("i");
    i.style.setProperty("--h", (o.cents - o.open) / o.cents);
    bar = el("div", { class: "meter", "aria-hidden": "true" }, i);
  }
  return el("li", {},
    el("div", { class: "line" }, el("span", { text: o.who }), el("span", { class: "num", text: money(o.open) })),
    el("p", { class: "tag", text: [o.what, `${day(o.date)}, ${ago(o.days)}`, bar && `${money(o.cents - o.open)} of ${money(o.cents)} paid`].filter(Boolean).join(" · ") }),
    bar, acts);
}

function draw() {
  const d = S.data;
  if (!d) return;
  $("out").hidden = false;
  const people = new Set(d.open.map((o) => o.who.toLowerCase())).size;
  $("open").textContent = money(d.open_cents);
  $("open-sub").textContent = people ? `${people} ${people === 1 ? "person" : "people"}, ${d.open.length} ${d.open.length === 1 ? "thing" : "things"}` : "Nothing open";
  $("back").textContent = money(d.back_cents);
  $("back-sub").textContent = [d.since && `Payments since ${day(d.since)}`, d.bank_through ? `bank checked through ${day(d.bank_through)}` : "no bank rows loaded"].filter(Boolean).join(", ");
  const waiting = d.payments.filter((p) => p.sort === "unsorted");
  $("sort-h").textContent = waiting.length ? `${waiting.length} ${waiting.length === 1 ? "payment" : "payments"} to sort` : "Payments to sort";
  fill("sort-list", waiting.map(toSort), 5, "Every payment is sorted.");
  fill("owed-list", d.open.map(owed), 5, "Nobody owes you anything on this list.");
  fill("past-list", d.payments.filter((p) => p.sort !== "unsorted").map(sorted), 5, "None yet.");
  $("people").replaceChildren(...[...new Set([...d.open.map((o) => o.who), ...d.payments.map((p) => p.from)])].map((n) => el("option", { value: n })));
  drawPick();
  $("foot").textContent = "Only payments received are tracked. Data stays on this computer.";
}

/* ---------- picking a purchase ---------- */

function drawPick() {
  $("pick").hidden = !S.bought.length;
  const find = $("pick-find").value.trim().toLowerCase().replace("$", "");
  const rows = S.bought.filter((p) => p.name.toLowerCase().includes(find) || (p.cents / 100).toFixed(2).startsWith(find));
  fill("pick-list", rows.map((p) => {
    const b = button("", () => pick(p), true);
    b.append(el("span", { text: `${p.name}, ${day(p.date)}` }), el("span", { class: "num", text: money(p.cents) }));
    b.className = "quiet choice";
    return el("li", {}, b);
  }), 6, "No purchase in the last 60 days matches.");
}

function openPick(on) {
  $("pick-box").hidden = !on;
  $("pick-open").setAttribute("aria-expanded", String(on));
  (on ? $("pick-find") : $("pick-open")).focus();
}

const SHARES = [["All of it", 1], ["Half", 2], ["A third", 3]];

/** Fills the form from a purchase. Who owes it is the one thing left to say. */
function pick(p) {
  S.picked = p;
  form.what.value = p.name;
  form.date.value = p.date;
  share(1);
  openPick(false);
  form.who.focus();
}

/** Offers parts of the picked purchase. Typing an amount puts the parts away. */
function share(n) {
  $("share").hidden = !S.picked;
  if (!S.picked) return;
  form.amount.value = (Math.round(S.picked.cents / n) / 100).toFixed(2);
  $("share").replaceChildren(...SHARES.map(([text, by], i) => {
    const b = button(text, () => { share(by); $("share").children[i].focus(); }, by !== n);
    b.setAttribute("aria-pressed", String(by === n));
    return b;
  }));
}

$("pick-open").addEventListener("click", () => openPick($("pick-box").hidden));
$("pick-find").addEventListener("input", drawPick);
$("pick-box").addEventListener("keydown", (e) => { if (e.key === "Escape") openPick(false); });

/* ---------- controls ---------- */

const kept = (k, v) => { try { if (v === undefined) return localStorage.getItem("payback." + k); localStorage.setItem("payback." + k, v); } catch (_) { /* Not kept. */ } return null; };

for (const [id, key] of [["pref-theme", "theme"], ["pref-size", "size"]]) {
  const set = (v) => { document.documentElement.dataset[key] = v; };
  const old = kept(key);
  if (old && [...$(id).options].some((o) => o.value === old)) { $(id).value = old; set(old); }
  $(id).addEventListener("change", (e) => { set(e.target.value); kept(key, e.target.value); });
}

const hide = (on) => { S.hide = on; $("hide").textContent = on ? "Show amounts" : "Hide amounts"; draw(); };
$("hide").addEventListener("click", () => { hide(!S.hide); kept("hide", S.hide ? "1" : ""); });
hide(kept("hide") === "1");

$("undo").addEventListener("click", async () => {
  try {
    const v = await call("/api/undo", "");
    S.paying = null;
    take(v);
    status(v.said);
    $("main").focus({ preventScroll: true });
  } catch (e) { status(e.message, true); }
});

$("close").addEventListener("click", async () => {
  try { await call("/api/close", ""); } catch (_) { /* Already stopped. */ }
  S.closed = true;
  $("out").hidden = true;
  status("Closed. You can close this tab.");
});

form.date.value = today();
form.date.max = today();
form.amount.addEventListener("input", () => { S.picked = null; share(); });
form.addEventListener("submit", async (e) => {
  e.preventDefault();
  const v = Object.fromEntries(new FormData(form));
  const bad = !v.who.trim() ? "who" : !/^\$?[\d,]*\.?\d{0,2}$/.test(v.amount.trim()) || !/[1-9]/.test(v.amount) ? "amount" : "";
  for (const n of ["who", "amount"]) form[n].setAttribute("aria-invalid", String(n === bad));
  $("add-wrong").textContent = { who: "Enter who owes it.", amount: "Enter an amount, like 12.50.", "": "" }[bad];
  if (bad) return form[bad].focus();
  if (await act({ do: "owe", who: v.who, amount: v.amount, what: v.what, date: v.date || null })) {
    form.reset();
    S.picked = null;
    share();
    form.date.value = today();
  }
});

poll();
setInterval(poll, 20000);
document.addEventListener("visibilitychange", () => { if (!document.hidden) poll(); });

// Opened from another tool's window (?back=its port): a link back to it. Only a port on this PC is taken.
document.addEventListener("DOMContentLoaded", () => {
  const port = /^\d{4,5}$/.exec(new URLSearchParams(location.search).get("back") || "");
  if (!port) return;
  const a = document.createElement("a");
  a.href = "http://127.0.0.1:" + port[0] + "/";
  a.textContent = "\u2190 Back";
  a.className = "back";
  document.querySelector(".brand").prepend(a);
  // The budget window sends its own look along. Its settings are the ones that count then, and it is the one to close.
  const q = new URLSearchParams(location.search), root = document.documentElement.dataset;
  if (!q.has("theme")) return;
  for (const [key, id] of [["theme", "pref-theme"], ["size", "pref-size"]]) if ([...$(id).options].some((o) => o.value === q.get(key))) root[key] = q.get(key);
  $("choices").hidden = $("close").hidden = true;
  if (q.get("hide")) hide(true);
});
