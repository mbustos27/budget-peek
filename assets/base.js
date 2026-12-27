// budget-peek window: what the other scripts share. Every name and note is placed with textContent.
"use strict";

const $ = (id) => document.getElementById(id);
const S = { shown: "", closed: false, period: "", open: new Set(), hide: false, usual: null, price: 0, number: null, tracks: {}, since: null, step: () => {}, sorting: null, waiting: [], splits: [], typed: [], back: new Set(), lists: [], compare: new Set(), drafts: new Map() };

function el(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === "class") e.className = v;
    else if (k === "text") e.textContent = v;
    else if (k === "vars") for (const [n, x] of Object.entries(v)) e.style.setProperty(n, x);
    else e.setAttribute(k, v);
  }
  for (const k of kids) if (k != null) e.append(k);
  return e;
}

/* ---------- words and numbers ---------- */

/** Every amount on the page comes through here, so hiding them leaves none behind. */
const fmt = (digits) => {
  const f = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", minimumFractionDigits: digits, maximumFractionDigits: digits });
  return { format: (n) => (S.hide ? "$•••" : f.format(n)) };
};
const F0 = fmt(0), F2 = fmt(2);
const dollars = (c) => F0.format(Math.round(c / 100));
/** What is left is never rounded up. */
const floor = (c) => F0.format(Math.floor(c / 100));
/** For a narrow bar: "$12.3K" from ten thousand up. */
const compact = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", notation: "compact", maximumSignificantDigits: 3 });
const SHORT = { format: (n) => (S.hide ? "$•••" : compact.format(n)) };
/** For a square or a bar as wide as a finger: "$1.2K" from a thousand up. */
const tight = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", notation: "compact", maximumSignificantDigits: 2 });
const tiny = (c) => (Math.abs(c) < 99950 ? dollars(c) : S.hide ? "$•••" : tight.format(c / 100));
const brief = (c) => (Math.abs(c) < 999950 ? dollars(c) : SHORT.format(c / 100));
const exact = (c) => (c % 100 ? F2 : F0).format(c / 100);
const day = (s, year) => new Date(s + "T12:00:00").toLocaleDateString("en-US", { month: "short", day: "numeric", ...(year ? { year: "numeric" } : {}) });
const every = (n) => (n === 1 ? "every month" : `every ${n} months`);
const STATUS = { set: "Set", planned: "Planned", estimate: "Estimate", pending: "Pending" };

const today = () => {
  const n = new Date();
  return `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, "0")}-${String(n.getDate()).padStart(2, "0")}`;
};

const names = (a) => new Intl.ListFormat("en-US").format(a);

/** Shows the first n rows, and a button for the rest. Rows stay in place, so focus and open ones do too. */
function capped(list, rows, n, none) {
  if (!rows.length) return list.replaceChildren(el("li", { class: "muted", text: none })), list;
  list.replaceChildren(...rows);
  const rest = rows.length - n;
  // A button for one more row is as tall as the row.
  if (rest <= 1) return list;
  const more = el("button", { type: "button", class: "quiet", "aria-expanded": "false" });
  const set = (all) => {
    rows.forEach((r, i) => { r.hidden = !all && i >= n; });
    more.textContent = all ? "Show fewer" : `Show ${rest} more`;
    more.setAttribute("aria-expanded", String(all));
  };
  more.addEventListener("click", () => set(more.getAttribute("aria-expanded") === "false"));
  set(false);
  list.append(el("li", { class: "more" }, more));
  return list;
}

const monthName = (iso) => new Date(iso + "T12:00:00").toLocaleDateString("en-US", { month: "long" });

/** Banks send names in capitals: "CORNER MARKET" reads better as "Corner Market". Short codes stay. A transfer is named by who it went to, and a state left at the end after a plus sign goes. */
const calm = (name) => {
  const s = name.replace(/\s*\+\s*[A-Z]{2}$/, "") || name, plain = s === s.toUpperCase() && s.length > 5 ? s.toLowerCase().replace(/(^|[\s\-&/.])\p{L}/gu, (c) => c.toUpperCase()) : s;
  return plain.replace(/^Zelle payment (to|from) (?=\S)/i, (_, way) => `Zelle ${way.toLowerCase()} `);
};

function status(text, bad) {
  // `command` in a message is shown as code.
  $("status").replaceChildren(...text.split("`").map((t, i) => (i % 2 ? el("code", { text: t }) : t)));
  $("status").className = "status" + (bad ? " bad" : "");
}

const moving = () => !matchMedia("(prefers-reduced-motion: reduce)").matches;
/** Nothing is kept when the browser blocks storage. */
const kept = (k, v) => { try { if (v === undefined) return localStorage.getItem("budget-peek." + k); localStorage.setItem("budget-peek." + k, v); } catch (_) { /* Not kept. */ } return null; };
