// Hosted copy only: asks for the key, decrypts the budget in this browser, and locks itself again.
// The numbers stay in this page's memory and the key is never sent. With "Remember on this phone" the browser
// keeps the key in a form that opens the budget on this device but cannot be read back or copied out.
"use strict";

const ROUNDS = 600000;
const IDLE_MS = 5 * 60 * 1000;

const bytes = (b64) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
/** Capitals and digits only; O, I and L are read as the digits they look like. */
const normalKey = (k) => k.toUpperCase().replace(/[^A-Z0-9]/g, "").replace(/O/g, "0").replace(/[IL]/g, "1");

const importKey = (key) => crypto.subtle.importKey("raw", new TextEncoder().encode(normalKey(key)), "PBKDF2", false, ["deriveKey"]);

/** The remembered key: get, put or delete. Null when there is none, or the browser keeps nothing. */
const remembered = (does, value) => new Promise((done) => {
  try {
    const r = indexedDB.open("budget-peek", 1);
    r.onupgradeneeded = () => r.result.createObjectStore("keys");
    r.onerror = r.onblocked = () => done(null);
    r.onsuccess = () => {
      const t = r.result.transaction("keys", does === "get" ? "readonly" : "readwrite"), keys = t.objectStore("keys");
      const q = does === "put" ? keys.put(value, "key") : keys[does]("key");
      t.oncomplete = () => { r.result.close(); done(does === "get" ? q.result || null : true); };
      t.onerror = t.onabort = () => { r.result.close(); done(null); };
    };
  } catch (_) { done(null); }
});

/** The encrypted budget and the page's files, kept on a device that also keeps the key. */
const offline = {
  read: async () => { try { return await (await caches.open("budget-peek")).match("/budget"); } catch (_) { return null; } },
  async keep(text) {
    try {
      await (await caches.open("budget-peek")).put("/budget", new Response(text));
      const at = globalThis.trustedTypes ? trustedTypes.createPolicy("peek-offline", { createScriptURL: () => "/sw.js" }).createScriptURL("") : "/sw.js";
      await navigator.serviceWorker.register(at);
    } catch (_) { /* The page still works with a connection. */ }
  },
  async drop() {
    try {
      for (const r of await navigator.serviceWorker.getRegistrations()) await r.unregister();
      await caches.delete("budget-peek");
    } catch (_) { /* Nothing was kept. */ }
  },
};

/** A line for the top of the page when an update was missed. Uploads come once a day, so 30 hours is a missed one. */
const missed = (sealedAt, now = Date.now()) => (now - Date.parse(sealedAt) > 30 * 3600 * 1000
  ? `These numbers are from ${new Date(sealedAt).toLocaleDateString("en-US", { weekday: "long", month: "short", day: "numeric" })}. The computer that updates them has not done it since.` : "");

/** The phone alert's button. The browser gives an address for this phone, and the computer that sends alerts is told it by hand. */
function phoneAlert(key) {
  const box = document.createElement("div"), go = document.createElement("button"), said = document.createElement("p"), out = document.createElement("textarea"), copy = document.createElement("button");
  box.className = "alert-box";
  Object.assign(go, { type: "button", className: "quiet" });
  Object.assign(copy, { type: "button", className: "quiet", textContent: "Copy" });
  Object.assign(out, { readOnly: true, rows: 3 });
  out.setAttribute("aria-label", "This phone's alert address");
  said.className = "muted small";
  said.setAttribute("role", "status");
  let now = null;
  const show = (sub, note = "") => {
    now = sub;
    go.textContent = sub ? "Turn off the phone alert" : "Phone alert";
    said.textContent = note || (sub ? "On the computer that makes this budget, run peek alerts add with this address:" : "A notification when a bill is due or the money falls short. It shows no amounts.");
    out.value = sub ? sub.endpoint : "";
    box.replaceChildren(go, said, ...(sub ? [out, copy] : []));
  };
  copy.addEventListener("click", async () => {
    try { await navigator.clipboard.writeText(out.value); copy.textContent = "Copied"; } catch (_) { out.focus(); out.select(); }
  });
  go.addEventListener("click", async () => {
    go.disabled = true;
    try {
      if (now) { await now.unsubscribe(); return show(null, "Off on this phone."); }
      if (await Notification.requestPermission() !== "granted") return show(null, "Notifications are blocked for this page in the phone's settings.");
      const at = await navigator.serviceWorker.ready;
      const raw = bytes(key.replace(/-/g, "+").replace(/_/g, "/"));
      show(await at.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: raw }));
    } catch (_) { show(now, "The phone did not turn it on."); } finally { go.disabled = false; }
  });
  show(null);
  navigator.serviceWorker.ready.then((at) => at.pushManager.getSubscription()).then((s) => { if (s) show(s); }).catch(() => {});
  return box;
}

/** Leaves this phone's alert keys for the computer, until it has them. With them an alert can say what it is about. */
async function alertKeys(known, send) {
  const sub = await (await navigator.serviceWorker.ready).pushManager.getSubscription();
  if (!sub || known.includes(sub.endpoint.slice(-16))) return;
  // The computer collects once a day, so it is not left again each time the page opens.
  if (Date.now() - Number(localStorage.getItem("alert-keys") || 0) < 20 * 3600 * 1000) return;
  const { p256dh, auth } = sub.toJSON().keys;
  await send({ phone: { address: sub.endpoint, p256dh, auth } });
  localStorage.setItem("alert-keys", String(Date.now()));
}

/** A passkey is added on Cloudflare's sign-in page, which only a signed-out visitor sees. Signing out touches nothing kept here. */
function passkey() {
  const box = document.createElement("div"), go = document.createElement("button"), said = document.createElement("p");
  box.className = "alert-box";
  Object.assign(go, { type: "button", className: "quiet", id: "passkey", textContent: "Add a passkey" });
  said.className = "muted small";
  said.textContent = "Signs out and opens the sign-in page, where one can be added. The budget key stays on this device.";
  go.addEventListener("click", () => location.assign(`/cdn-cgi/access/logout?returnTo=${encodeURIComponent(`${location.origin}/`)}`));
  box.append(go, said);
  return box;
}

/** `raw` is a typed key, or one from importKey. */
async function unseal(sealed, raw) {
  if (sealed.v !== 1) throw new Error("This page is older than the budget file.");
  const enc = new TextEncoder();
  if (typeof raw === "string") raw = await importKey(raw);
  const aes = await crypto.subtle.deriveKey({ name: "PBKDF2", hash: "SHA-256", salt: bytes(sealed.salt), iterations: ROUNDS }, raw, { name: "AES-GCM", length: 256 }, false, ["decrypt"]);
  let plain;
  try {
    plain = await crypto.subtle.decrypt({ name: "AES-GCM", iv: bytes(sealed.iv), additionalData: enc.encode("budget-peek/1") }, aes, bytes(sealed.data));
  } catch (_) {
    throw new Error("That key does not open this budget.");
  }
  return JSON.parse(new TextDecoder().decode(plain));
}

/** Sorting changes, encrypted with the budget's key before they leave this page. `salt` is the open budget's own. */
function sender(raw, salt) {
  const enc = new TextEncoder(), b64 = (a) => btoa(String.fromCharCode(...new Uint8Array(a))), form = (iv) => ({ name: "AES-GCM", iv, additionalData: enc.encode("budget-peek/move/1") });
  const keys = new Map();
  const aes = (s) => {
    if (!keys.has(s)) keys.set(s, crypto.subtle.deriveKey({ name: "PBKDF2", hash: "SHA-256", salt: bytes(s), iterations: ROUNDS }, raw, { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]));
    return keys.get(s);
  };
  const ask = async (o = {}) => {
    const r = await fetch("/moves", { ...o, headers: { "X-Budget-Peek": "1" }, cache: "no-store", redirect: "manual", signal: AbortSignal.timeout(20000) }).catch(() => null);
    if (!r || r.status >= 500) throw new Error("There is no connection. Nothing was changed.");
    if (r.status === 429) throw new Error("Too many changes are waiting for the computer. Nothing was changed.");
    if (!r.ok) throw new Error("The sign-in has ended. Nothing was changed. Close the page and open it again.");
    return r;
  };
  return {
    async send(v) {
      const it = { id: crypto.randomUUID(), at: Date.now(), ...v }, iv = crypto.getRandomValues(new Uint8Array(12));
      const data = await crypto.subtle.encrypt(form(iv), await aes(salt), enc.encode(JSON.stringify(it)));
      await ask({ method: "POST", body: JSON.stringify({ v: 1, salt, iv: b64(iv), data: b64(data) }) });
      return it;
    },
    /** The ones that still wait, oldest first, without those taken back. */
    async waiting() {
      const all = [];
      for (const text of await (await ask()).json()) {
        try {
          const x = JSON.parse(text);
          all.push(JSON.parse(new TextDecoder().decode(await crypto.subtle.decrypt(form(bytes(x.iv)), await aes(x.salt), bytes(x.data)))));
        } catch (_) { /* Made with another key. */ }
      }
      const back = new Set(all.map((x) => x.undo));
      return all.filter((x) => (x.move || x.items || x.split || x.price) && !back.has(x.id)).sort((a, b) => a.at - b.at);
    },
  };
}

globalThis.budgetPeekHosted = ({ $, draw, status, forget }) => {
  const form = document.createElement("form");
  form.className = "card unlock";
  $("wait").hidden = true;
  const scene = document.querySelector(".scene").cloneNode(true);
  // The locked page says nothing about the week.
  delete scene.dataset.mood;
  // Its own gradient names: the original's do not draw while the page is hidden.
  for (const e of scene.querySelectorAll("[id]")) e.id += "-lock";
  for (const e of scene.querySelectorAll("[fill^=url], [mask]")) for (const a of ["fill", "mask"]) {
    if (e.hasAttribute(a)) e.setAttribute(a, e.getAttribute(a).replace(")", "-lock)"));
  }
  const label = document.createElement("label");
  label.htmlFor = "key";
  label.textContent = "Key";
  const input = document.createElement("input");
  Object.assign(input, { id: "key", name: "password", type: "password", autocomplete: "current-password", spellcheck: false, required: true });
  input.setAttribute("autocapitalize", "characters");
  // Named so a phone's password manager can save the key and fill it with Face ID.
  const user = document.createElement("input");
  // Not read-only: some password managers skip a login whose name they cannot fill.
  Object.assign(user, { id: "user", name: "username", type: "text", autocomplete: "username", value: "budget", tabIndex: -1, className: "visually-hidden" });
  user.setAttribute("aria-hidden", "true");
  const go = document.createElement("button");
  go.textContent = "Unlock";
  const help = document.createElement("p");
  help.className = "muted small";
  const cmd = document.createElement("code");
  cmd.textContent = "peek key";
  help.append(cmd, " prints it on the computer that made this budget. Closes after 5 minutes without use.");
  const wrong = document.createElement("p");
  wrong.id = "key-error";
  wrong.className = "wrong";
  wrong.setAttribute("role", "alert");
  const keep = document.createElement("label");
  keep.className = "keep";
  const box = document.createElement("input");
  Object.assign(box, { type: "checkbox", id: "remember", checked: true });
  keep.append(box, "Remember on this device");
  const drop = document.createElement("button");
  Object.assign(drop, { type: "button", className: "quiet", id: "forget", textContent: "Forget this device" });
  form.append(scene, user, label, input, keep, wrong, go, help);
  let saved = null;
  /** With a remembered key the form is one button. */
  const shape = () => {
    for (const e of [user, label, input, keep, help]) e.hidden = !!saved;
    input.required = !saved;
    go.textContent = saved ? "Open" : "Unlock";
    if (saved) form.append(drop); else drop.remove();
  };
  drop.addEventListener("click", async () => {
    if (!await remembered("delete")) return status("This browser did not remove the key. Clearing its data for this site removes it.", true);
    await offline.drop();
    lock();
  });
  input.addEventListener("input", () => { input.removeAttribute("aria-invalid"); input.removeAttribute("aria-describedby"); wrong.textContent = ""; });

  // A page on the Home Screen has no reload button, so this one asks for the new sign-in.
  let ended = false;
  let open = false, last = 0;
  // The numbers leave the page at once, even if the reload that clears its memory is slow or fails.
  let locking = false;
  const lock = () => {
    if (locking) return;
    locking = true;
    open = false;
    try { sessionStorage.setItem("closed", "1"); } catch (_) { /* It opens by itself again. */ }
    $("out").hidden = true;
    $("out").replaceChildren();
    forget();
    status("Locked.");
    location.reload();
  };
  const used = () => { last = Date.now(); };
  const check = () => { if (open && Date.now() - last > IDLE_MS) lock(); };
  for (const e of ["pointerdown", "pointermove", "keydown", "wheel", "touchstart"]) document.addEventListener(e, () => { check(); used(); }, { passive: true });
  // Out of sight in the app switcher, back on return if the page has not locked.
  document.addEventListener("visibilitychange", () => {
    if (!open) return;
    if (document.hidden) $("out").hidden = true;
    else { check(); if (open) $("out").hidden = false; }
  });
  setInterval(check, 5000);
  addEventListener("pagehide", () => { if (open) $("out").replaceChildren(); });
  addEventListener("pageshow", (e) => { if (e.persisted) lock(); });
  $("close").addEventListener("click", lock);

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (go.disabled) return;
    if (ended) return location.reload();
    go.disabled = true;
    wrong.textContent = "";
    status("");
    go.textContent = "Opening…";
    try {
      const copy = await offline.read();
      // A server error is the same as no connection. A redirect or a refusal is a sign-in that ended.
      const live = await fetch("/budget", { headers: { "X-Budget-Peek": "1" }, cache: "no-store", redirect: "manual", signal: AbortSignal.timeout(copy ? 5000 : 20000) }).then(async (r) => (r.status >= 500 ? null : { ok: r.ok, text: await r.text() })).catch(() => null);
      if (live && !live.ok) { ended = form.noValidate = true; throw new Error("The sign-in has ended."); }
      if (!live && !copy) throw new Error("There is no connection, and this device has no copy of the budget.");
      const text = live ? live.text : await copy.text();
      const raw = saved || await importKey(input.value);
      const v = await unseal(JSON.parse(text), raw).catch(async (x) => {
        // A remembered key that no longer fits: ask for the new one.
        if (saved && /does not open/.test(x.message)) { await remembered("delete"); saved = null; shape(); }
        throw x;
      });
      const stays = saved || (box.checked && await remembered("put", raw));
      input.value = "";
      open = true;
      used();
      form.remove();
      $("close").hidden = false;
      // Without a connection there is nowhere to leave a change.
      if (!live) v.sorts = v.phone = null;
      if (v.sorts || v.phone) globalThis.budgetPeekSend = sender(raw, JSON.parse(text).salt);
      draw(v);
      const at = new Date(v.sealed_at).toLocaleString("en-US", { month: "short", day: "numeric", year: "numeric", hour: "numeric", minute: "2-digit" });
      $("foot").textContent = `${v.sorts || v.phone ? "" : "Read-only. "}Uploaded ${at}. Decrypted in this browser only.${box.checked && !stays ? " This browser did not keep the key." : ""}`;
      if (stays) $("more").prepend(drop);
      if (stays && live) offline.keep(text);
      if (stays && live) $("more").prepend(passkey());
      // iPhones offer notifications only to a page opened from the Home Screen.
      if (stays && v.alert_key && "PushManager" in globalThis && "Notification" in globalThis) $("more").prepend(phoneAlert(v.alert_key));
      if (stays && live && v.alert_key && v.phone && "PushManager" in globalThis) alertKeys(v.alert_phones || [], globalThis.budgetPeekSend.send).catch(() => {});
      if (live && missed(v.sealed_at)) status(missed(v.sealed_at));
      if (!live) status(`No connection. These are the numbers from ${at}.`);
      $("main").focus({ preventScroll: true });
      scrollTo(0, 0);
    } catch (x) {
      wrong.textContent = x.message;
      input.setAttribute("aria-invalid", "true");
      input.setAttribute("aria-describedby", "key-error");
      input.select();
    } finally {
      go.disabled = false;
      go.textContent = ended ? "Sign in" : saved ? "Open" : "Unlock";
    }
  });

  remembered("get").then((k) => {
    saved = k;
    shape();
    $("main").append(form);
    let closed = false;
    try { closed = sessionStorage.getItem("closed"); sessionStorage.removeItem("closed"); } catch (_) { /* Same as not closed. */ }
    // Closed by hand or left alone: the numbers wait for a tap.
    if (saved && !closed) form.requestSubmit(); else (saved ? go : input).focus();
  });
};
