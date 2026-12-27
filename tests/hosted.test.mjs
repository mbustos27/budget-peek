// node --test tests/hosted.test.mjs   (run `cargo build --release` first; PEEK_EXE names another build)
// Seals a made-up budget with the real program, then checks the Worker and the browser decryption.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import vm from "node:vm";
import { collect } from "../tools/moves.mjs";

const exe = process.env.PEEK_EXE || join(import.meta.dirname, "../target/release/peek" + (process.platform === "win32" ? ".exe" : ""));
const env = { TEAM_DOMAIN: "team.cloudflareaccess.com", POLICY_AUD: "app-1", ALLOWED_EMAILS: "me@example.com, partner@example.com" };
const NOW = Math.floor(Date.now() / 1000);
let dir, worker, sealed, key, pair, other, realFetch;

const b64 = (x) => Buffer.from(typeof x === "string" ? x : JSON.stringify(x)).toString("base64url");
const rsa = () => crypto.subtle.generateKey({ name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" }, true, ["sign", "verify"]);
async function token(change = {}, head = {}, signer = pair) {
  const claims = { iss: "https://team.cloudflareaccess.com", aud: ["app-1"], exp: NOW + 600, nbf: NOW - 5, email: "Me@Example.com", ...change };
  const body = `${b64({ alg: "RS256", kid: "k1", ...head })}.${b64(claims)}`;
  return `${body}.${Buffer.from(await crypto.subtle.sign("RSASSA-PKCS1-v1_5", signer.privateKey, Buffer.from(body))).toString("base64url")}`;
}
const ask = async (path, { jwt, method = "GET", headers = {}, e = env } = {}) =>
  worker.default.fetch(new Request("https://peek.example" + path, { method, headers: { ...(jwt ? { "Cf-Access-Jwt-Assertion": jwt } : {}), ...headers } }), { ...e, ASSETS: { fetch: async (u) => { try { return new Response(readFileSync(join(dir, "out/files", new URL(u).pathname))); } catch { return new Response("", { status: 404 }); } } } });

before(async () => {
  dir = mkdtempSync(join(tmpdir(), "peek-hosted-"));
  const run = (...a) => execFileSync(exe, a, { env: { ...process.env, BUDGET_PEEK_HOME: join(dir, "home") }, encoding: "utf8" });
  run("init");
  run("seal", "--out", join(dir, "out"));
  key = run("key").trim();
  sealed = readFileSync(join(dir, "out/files/budget.sealed.json"), "utf8");
  const mjs = join(dir, "out/worker.js");
  worker = await import(`data:text/javascript;base64,${readFileSync(mjs).toString("base64")}`);
  [pair, other] = await Promise.all([rsa(), rsa()]);
  const jwk = { ...(await crypto.subtle.exportKey("jwk", pair.publicKey)), kid: "k1" };
  realFetch = globalThis.fetch;
  globalThis.fetch = async (u) => {
    assert.equal(String(u), "https://team.cloudflareaccess.com/cdn-cgi/access/certs");
    return Response.json({ keys: [jwk] });
  };
});
after(() => { globalThis.fetch = realFetch; rmSync(dir, { recursive: true, force: true }); });

test("a good sign-in gets the page and the sealed budget, with the strict headers", async () => {
  const jwt = await token();
  const page = await ask("/", { jwt });
  assert.equal(page.status, 200);
  assert.match(await page.text(), /hosted\.js/);
  assert.match(page.headers.get("content-security-policy"), /default-src 'none'/);
  assert.equal(page.headers.get("cache-control"), "no-store");
  assert.match(page.headers.get("x-robots-tag"), /noindex/);
  assert.equal((await ask("/budget", { jwt })).status, 403, "the page's own header is needed");
  assert.equal(await (await ask("/budget", { jwt, headers: { "X-Budget-Peek": "1" } })).text(), sealed);
  assert.equal((await ask("/", { jwt, method: "POST" })).status, 405);
  assert.equal((await ask("/", { jwt: await token({ email: "partner@example.com" }) })).status, 200, "the second person");
  const m = JSON.parse(await (await ask("/manifest.webmanifest", { jwt })).text());
  assert.equal(m.display, "standalone");
  for (const i of m.icons) {
    const png = Buffer.from(await (await ask(i.src, { jwt })).arrayBuffer());
    assert.equal(png.toString("latin1", 1, 4), "PNG");
    assert.equal(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`, i.sizes);
  }
  // Every script the page asks for, and every file kept for opening offline, is served.
  const html = await (await ask("/", { jwt })).text(), sw = await (await ask("/sw.js", { jwt })).text();
  const asked = [...html.matchAll(/<script src="([^"]+)"/g)].map((m) => m[1]), keeps = JSON.parse(/const FILES = (\[.*\]);/.exec(sw)[1]);
  assert.equal(asked.length, 7);
  for (const p of [...asked, ...keeps]) assert.equal((await ask(p, { jwt })).status, 200, p);
  for (const p of asked) assert.ok(keeps.includes(p), p);
  assert.equal((await ask("/toString", { jwt })).status, 404);
});

test("every bad sign-in is refused, on every path", async () => {
  const good = await token();
  const bad = {
    none: undefined,
    "other person": await token({ email: "you@example.com" }),
    "part of an email": await token({ email: "me" + "@example.co" }),
    "no email (service token)": await token({ email: undefined }),
    expired: await token({ exp: NOW - 1 }),
    "no expiry": await token({ exp: undefined }),
    "not yet valid": await token({ nbf: NOW + 600 }),
    "other application": await token({ aud: ["app-2"] }),
    "other team": await token({ iss: "https://evil.cloudflareaccess.com" }),
    "wrong signer": await token({}, {}, other),
    "unknown key": await token({}, { kid: "k2" }),
    "alg none": `${b64({ alg: "none", kid: "k1" })}.${good.split(".")[1]}.`,
    "changed claims": [good.split(".")[0], b64({ ...JSON.parse(Buffer.from(good.split(".")[1], "base64url")), exp: NOW + 9e6 }), good.split(".")[2]].join("."),
    garbage: "x.y.z",
  };
  for (const [why, jwt] of Object.entries(bad))
    for (const path of ["/", "/app.js", "/sw.js", "/budget", "/budget.sealed.json", "/manifest.webmanifest", "/icon-180.png"]) assert.equal((await ask(path, { jwt, headers: { "X-Budget-Peek": "1" } })).status, 403, `${why} ${path}`);
  for (const k of Object.keys(env)) assert.equal((await ask("/", { jwt: good, e: { ...env, [k]: "" } })).status, 403, `missing ${k}`);
});

test("the browser code opens what the program sealed, and only with the key", async () => {
  const box = vm.createContext({ crypto, TextEncoder, TextDecoder, Uint8Array, atob });
  vm.runInContext(readFileSync(join(import.meta.dirname, "../assets/hosted.js"), "utf8") + "\nglobalThis.unseal = unseal;", box);
  const v = await box.unseal(JSON.parse(sealed), key.toLowerCase().replaceAll("-", " "));
  assert.equal(v.budget.lines.length, 4);
  await assert.rejects(box.unseal(JSON.parse(sealed), "00000-00000-00000-00000"), /does not open/);
  const cut = JSON.parse(sealed);
  cut.data = "AAAA" + cut.data.slice(4);
  await assert.rejects(box.unseal(cut, key), /does not open/);
});

test("the uploaded files hold no key and no numbers", () => {
  const all = sealed + ["worker.js", "files/index.html", "files/base.js", "files/top.js", "files/spend.js", "files/list.js", "files/trip.js", "files/app.js", "files/sw.js", "files/hosted.js"].map((f) => readFileSync(join(dir, "out", f), "utf8")).join("");
  assert.ok(!all.includes(key) && !all.includes("weekly_pay_cents\":"));
});

test("the alert shows its fixed words, and a tap opens the budget", async () => {
  const on = {}, shown = [], opened = [];
  let windows = [], wait;
  const self = {
    addEventListener: (name, f) => { on[name] = f; },
    registration: { showNotification: async (title, o) => { shown.push([title, o.body]); } },
    clients: { matchAll: async () => windows, openWindow: async (u) => { opened.push(u); } },
  };
  vm.runInContext(readFileSync(join(dir, "out/files/sw.js"), "utf8"), vm.createContext({ self, URL, caches: {}, location: { origin: "https://peek.example" } }));
  const fire = async (name, e = {}) => { on[name]({ waitUntil: (p) => { wait = p; }, ...e }); await wait; };
  await fire("push", { data: null });
  assert.deepEqual(shown, [["Budget", "A bill is due by tomorrow, the bills before the next paycheck are more than what is in the account, or a subscription went up. Open to see which."]]);
  assert.doesNotMatch(shown[0].join(" "), /\d|\$/, "no amounts on the lock screen");
  await fire("push", { data: { json: () => ({ title: "Shop Hub", body: "A return is due", tag: "shop-hub" }) } });
  assert.deepEqual(shown[1], ["Shop Hub", "A return is due"]);
  await fire("push", { data: { json: () => { throw new SyntaxError("not JSON"); } } });
  assert.deepEqual(shown[2], shown[0]);
  let closed = 0;
  const notification = { close: () => { closed++; } };
  await fire("notificationclick", { notification });
  assert.deepEqual(opened, ["/"]);
  windows = [{ focus: async () => { opened.push("focus"); } }];
  await fire("notificationclick", { notification });
  assert.deepEqual([opened, closed], [["/", "focus"], 2]);
});

test("the page is given the alert key only once alerts are on, and never the signing half", async () => {
  const home = join(dir, "alerts"), run = (...a) => execFileSync(exe, a, { env: { ...process.env, BUDGET_PEEK_HOME: home }, encoding: "utf8" });
  const c = vm.createContext({ crypto, atob, TextEncoder, TextDecoder, Uint8Array });
  vm.runInContext(readFileSync(join(dir, "out/files/hosted.js"), "utf8"), c);
  const open = () => { run("seal", "--out", join(home, "out")); c.s = JSON.parse(readFileSync(join(home, "out/files/budget.sealed.json"), "utf8")); c.k = run("key").trim(); return vm.runInContext("unseal(s, k)", c); };
  run("init");
  assert.equal((await open()).alert_key, null);
  run("alerts", "on");
  const v = await open(), signing = JSON.parse(readFileSync(join(home, "alerts.json"), "utf8")).key;
  assert.equal(Buffer.from(v.alert_key, "base64url").length, 65);
  assert.ok(!JSON.stringify(v).includes(signing));
  run("alerts", "off");
  assert.equal((await open()).alert_key, null);
});

test("a phone leaves its alert keys once, and the computer keeps them only for a phone on its list", async () => {
  const home = join(dir, "keys"), run = (...a) => execFileSync(exe, a, { env: { ...process.env, BUDGET_PEEK_HOME: home }, encoding: "utf8" });
  run("init"); run("alerts", "on"); run("sorting", "on", "--phone");
  const address = "https://web.push.apple.com/abcdefghijklmnopqrst", kept = new Map(), sent = [];
  const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
  const keys = { p256dh: Buffer.from(await crypto.subtle.exportKey("raw", pair.publicKey)).toString("base64url"), auth: Buffer.alloc(16, 7).toString("base64url") };
  let sub = null;
  const c = vm.createContext({ crypto, atob, btoa, TextEncoder, TextDecoder, Uint8Array, AbortSignal, Date, fetch: async (_, o) => { sent.push(o.body); return new Response("{}"); },
    navigator: { serviceWorker: { ready: Promise.resolve({ pushManager: { getSubscription: async () => sub } }) } }, localStorage: { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v) } });
  vm.runInContext(readFileSync(join(dir, "out/files/hosted.js"), "utf8"), c);
  const open = () => { run("seal", "--out", join(home, "out")); c.s = JSON.parse(readFileSync(join(home, "out/files/budget.sealed.json"), "utf8")); c.k = run("key").trim(); return vm.runInContext("unseal(s, k)", c); };
  c.known = (await open()).alert_phones;
  const leave = () => vm.runInContext("importKey(k).then((raw) => alertKeys(known, sender(raw, s.salt).send))", c);
  await leave();
  assert.equal(sent.length, 0, "alerts are off on this phone");
  sub = { endpoint: address, toJSON: () => ({ keys }) };
  await leave(); await leave();
  assert.equal(sent.length, 1);
  assert.ok(!sent[0].includes("abcdefghij"));
  const f = join(home, "in.json"), hand = () => { writeFileSync(f, JSON.stringify(sent)); return run("moves", f); };
  assert.match(hand(), /not on the list/);
  run("alerts", "add", address);
  kept.clear();
  await leave();
  assert.match(hand(), /their own words/);
  c.known = (await open()).alert_phones;
  kept.clear();
  await leave();
  assert.equal(sent.length, 2, "the computer has them");
});

test("a missed daily update is said at the top, and a normal day says nothing", () => {
  const c = vm.createContext({ Date });
  vm.runInContext(readFileSync(join(dir, "out/files/hosted.js"), "utf8"), c);
  const at = new Date(2027, 0, 5, 7, 0), after = (h) => { c.a = at.toISOString(); c.n = at.getTime() + h * 3600e3; return vm.runInContext("missed(a, n)", c); };
  assert.equal(after(1), "");
  assert.equal(after(29), "", "the next update is running late");
  assert.match(after(31), /^These numbers are from Tuesday, Jan 5\./);
});

/** A stand-in for the KV namespace. */
const shelf = () => {
  const m = new Map();
  return { m, list: async ({ limit }) => ({ keys: [...m.keys()].slice(0, limit).map((name) => ({ name })) }), get: async (n) => m.get(n) ?? null, put: async (n, v) => { m.set(n, v); } };
};

test("the page can leave a change only with the sign-in, from its own address and in its own shape", async () => {
  const MOVES = shelf(), jwt = await token(), good = JSON.stringify({ v: 1, salt: "AAAA", iv: "AAAA", data: "AAAA" }), own = { "X-Budget-Peek": "1", Origin: "https://peek.example" };
  const post = (body, headers = own, e = { ...env, MOVES }, who = jwt, method = "POST") => worker.default.fetch(new Request("https://peek.example/moves", { method, headers: { ...(who ? { "Cf-Access-Jwt-Assertion": who } : {}), ...headers }, ...(method === "GET" ? {} : { body }) }), e);
  const status = async (...a) => (await post(...a)).status;
  assert.equal(await status(good, own, env), 405, "without the namespace nothing can be written");
  assert.equal(await status(good, own, undefined, null), 403);
  assert.equal(await status(good, own, undefined, await token({ email: "you@example.com" })), 403);
  assert.equal(await status(good, { Origin: own.Origin }), 403);
  assert.equal(await status(good, { "X-Budget-Peek": "1" }), 403);
  assert.equal(await status(good, { ...own, Origin: "https://evil.example" }), 403);
  assert.equal(await status(null, { Origin: own.Origin }, undefined, jwt, "GET"), 403);
  for (const m of ["PUT", "DELETE"]) assert.equal(await status(good, own, undefined, jwt, m), 405, m);
  for (const bad of ["", "null", "[]", "x", '{"v":1}', JSON.stringify({ v: 1, salt: "AAAA", iv: "AAAA", data: "<b>" }), JSON.stringify({ v: 1, salt: "AAAA", iv: "AAAA", data: "AAAA", more: 1 }), JSON.stringify({ v: 1, salt: "AAAA", iv: "AAAA", data: "A".repeat(5000) })]) assert.equal(await status(bad), 400, bad.slice(0, 40));
  assert.equal(MOVES.m.size, 0);
  assert.equal(await status(good), 200);
  assert.deepEqual(await (await post(null, own, undefined, jwt, "GET")).json(), [good]);
  for (let i = 0; i < 99; i++) MOVES.m.set("k" + i, good);
  assert.equal(await status(good), 429, "a full shelf");
});

test("a change made on the phone reaches the budget, and one taken back does not", async () => {
  const home = join(dir, "phone"), run = (...a) => execFileSync(exe, a, { env: { ...process.env, BUDGET_PEEK_HOME: home }, encoding: "utf8" });
  run("init");
  const c = vm.createContext({ crypto, atob, btoa, TextEncoder, TextDecoder, Uint8Array, AbortSignal });
  vm.runInContext(readFileSync(join(dir, "out/files/hosted.js"), "utf8"), c);
  const open = () => { run("seal", "--out", join(home, "out")); c.s = JSON.parse(readFileSync(join(home, "out/files/budget.sealed.json"), "utf8")); c.k = run("key").trim(); return vm.runInContext("unseal(s, k)", c); };
  assert.equal((await open()).sorts, null, "off until it is turned on");
  run("sorting", "on", "--phone");
  let v = await open();
  const MOVES = shelf(), jwt = await token();
  c.fetch = (path, o) => worker.default.fetch(new Request("https://peek.example" + path, { method: o.method || "GET", body: o.body, headers: { ...o.headers, Origin: "https://peek.example", "Cf-Access-Jwt-Assertion": jwt } }), { ...env, MOVES });
  const phone = await vm.runInContext("importKey(k).then((raw) => sender(raw, s.salt))", c);
  const month = (x) => x.budget.spending.periods.flatMap((p) => p.purchases), [a, b] = month(v).filter((x, i, all) => all.findIndex((y) => y.name === x.name) === i);
  const other = (x) => v.sorts.find((n) => n !== x.category), to = (x) => ({ date: x.date, name: x.name, cents: x.cents, category: other(x), always: false });
  await phone.send({ move: to(a) });
  const wrong = await phone.send({ move: to(b) });
  assert.equal((await phone.waiting()).length, 2);
  await phone.send({ undo: wrong.id });
  assert.deepEqual([...(await phone.waiting())].filter((x) => x.move).map((x) => x.move.name), [a.name]);
  // The shopping list goes the same way: added on the phone, then checked off there.
  const soap = { id: "item-0001", name: "Quill soap", cents: 450, done: false, gone: false };
  await phone.send({ items: [soap] });
  await phone.send({ at: Date.now() + 5, items: [{ ...soap, done: true }] });
  assert.equal((await phone.waiting()).filter((x) => x.items).length, 2);
  // So does a price seen in a store.
  const seen = { item: soap.id, store: "Quill Corner", cents: 415, size: 12, unit: "oz", on: new Date().toLocaleDateString("en-CA") };
  await phone.send({ at: Date.now() + 6, price: seen });
  assert.deepEqual({ ...(await phone.waiting()).find((x) => x.price).price }, seen);
  const stored = [...MOVES.m.values()].join("");
  for (const word of [soap.name, seen.store, a.name, other(a), String(a.cents)]) assert.ok(!stored.includes(word), "Cloudflare holds nothing readable");
  // The computer collects them from a stand-in for Cloudflare's API.
  const real = globalThis.fetch, asked = [];
  let fail = false;
  globalThis.fetch = async (u, o) => {
    const path = new URL(u).pathname.split("/namespaces/ns")[1], name = decodeURIComponent(path.replace("/values/", ""));
    asked.push(`${o.method} ${o.headers.Authorization}`);
    if (path === "/keys") return Response.json({ result: [...MOVES.m.keys()].map((n) => ({ name: n })), result_info: { cursor: "" } });
    if (o.method === "DELETE") { if (fail) return Response.json({ errors: [{ message: "no" }] }, { status: 500 }); MOVES.m.delete(name); return Response.json({}); }
    return new Response(MOVES.m.get(name));
  };
  const said = [], go = () => collect({ token: "tok", account: "acc", namespace: "ns", apply: (texts) => { const f = join(home, "in.json"); writeFileSync(f, JSON.stringify(texts)); said.push(run("moves", f)); } });
  try {
    await assert.rejects(collect({ token: "tok", account: "acc", namespace: "ns", apply: () => { throw new Error("peek stopped"); } }), /peek stopped/);
    assert.equal(MOVES.m.size, 6, "kept when peek could not take them");
    fail = true;
    await assert.rejects(go(), /answered 500/);
    fail = false;
    assert.equal(await go(), 6, "handed over again");
    assert.equal(await go(), 0);
  } finally { globalThis.fetch = real; }
  assert.equal(MOVES.m.size, 0);
  assert.ok(asked.every((x) => x.endsWith("Bearer tok")));
  assert.match(said[0], new RegExp(`goes in ${other(a)}`));
  assert.match(said[1], /No changes/);
  v = await open();
  assert.deepEqual([...v.list].map((x) => [x.name, x.cents, x.done]), [["Quill soap", 450, true]]);
  assert.deepEqual([...v.prices[soap.id]].map((x) => [x.store, x.cents, x.typed]), [[seen.store, 415, true]]);
  assert.match(run("list"), /\[x\] Quill soap/);
  const now = (x) => month(v).find((y) => y.date === x.date && y.name === x.name && y.cents === x.cents).category;
  assert.deepEqual([now(a), now(b)], [to(a).category, b.category]);
  run("sorting", "off", "--phone");
  assert.equal((await open()).sorts, null);
});

test("a sort shows on the phone at once with the same numbers the computer gets to later", async () => {
  const home = join(dir, "same"), run = (...a) => execFileSync(exe, a, { env: { ...process.env, BUDGET_PEEK_HOME: home }, encoding: "utf8" });
  run("init");
  run("sorting", "on", "--phone");
  const sent = [], h = vm.createContext({ crypto, atob, btoa, TextEncoder, TextDecoder, Uint8Array, AbortSignal, fetch: async (_, o) => { sent.push(o.body); return new Response("{}"); } });
  vm.runInContext(readFileSync(join(dir, "out/files/hosted.js"), "utf8"), h);
  Object.assign(h, { k: run("key").trim(), salt: btoa("0123456789abcdef") });
  const phone = await vm.runInContext("importKey(k).then((raw) => sender(raw, salt))", h);
  const show = () => JSON.parse(run("show", "--json")), first = show(), bare = () => ({ hidden: false, dataset: {}, classList: { toggle() {}, add() {}, remove() {} }, style: { setProperty() {} }, addEventListener() {}, append() {}, replaceChildren() {}, setAttribute() {} });
  const c = vm.createContext({ Intl, document: { getElementById: bare, createElement: bare, addEventListener() {}, documentElement: bare() }, matchMedia: () => ({ matches: true }), localStorage: { getItem: () => null, setItem() {} } });
  for (const f of ["base", "top", "spend", "list", "trip", "app"]) vm.runInContext(readFileSync(join(import.meta.dirname, `../assets/${f}.js`), "utf8"), c);
  const buys = (b) => b.spending.periods[2].purchases.concat(b.spending.periods[3].purchases), covered = buys(first).find((x) => x.covered), daily = buys(first).filter((x) => !x.covered);
  const names = [...new Set(daily.map((x) => x.name))], often = names.sort((a, z) => daily.filter((x) => x.name === z).length - daily.filter((x) => x.name === a).length)[0];
  const x = daily.find((y) => y.name === often), one = daily.find((y) => y.name !== often), other = daily.find((y) => y.category !== x.category).category;
  // A number in place of true or false splits that much off. 0 puts the purchase back together.
  const cases = [[x, other, true], [one, covered.category, false], [covered, x.category, false],
    [x, covered.category, 300], [x, one.category, true], [one, x.category, 100], [one, "", 0], [covered, other, 200], [covered, other, 450]];
  c.S_ = { first, waiting: [], splits: [] };
  let at = 0;
  for (const [y, category, how] of cases) {
    const cut = typeof how === "number", m = { date: y.date, name: y.name, cents: y.cents, category, ...(cut ? { part: how } : { always: how }) }, body = cut ? { split: m } : { move: m };
    (cut ? c.S_.splits : c.S_.waiting).push({ id: String(++at), at, ...body });
    const page = (from) => { c.from = from; return JSON.parse(vm.runInContext("S.view = { sorts: ['Nothing'] }; S.waiting = S_.waiting; S.splits = S_.splits; JSON.stringify(sorted(from).spending)", c)); }, now = page(first);
    await phone.send(body);
    writeFileSync(join(home, "m.json"), JSON.stringify(sent.splice(0)));
    assert.match(run("moves", join(home, "m.json")), /goes in|is split|one piece/);
    const later = show().spending;
    assert.notDeepEqual(now, first.spending);
    assert.equal(later.periods[3].cents + later.periods[2].cents, first.spending.periods[3].cents + first.spending.periods[2].cents, "no money appears or goes");
    // The page still has the changes when the new numbers come, and counts them once.
    for (const mine of [now, page(show())]) for (const part of ["periods", "weeks"]) mine[part].forEach((p, i) => {
      const drop = (q) => JSON.parse(JSON.stringify({ ...q, before: q.before && { ...q.before, categories: Object.fromEntries(Object.entries(q.before.categories).filter(([, n]) => n).sort()) } }));
      assert.deepEqual(drop(p), drop(later[part][i]), `${part} ${i}, ${m.name} to ${category}`);
    });
  }
});
