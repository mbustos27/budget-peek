// budget-peek, hosted copy. Holds the sign-in check only; the page and the encrypted budget are files beside it.
// Cloudflare Access signs people in before this runs. This script checks that sign-in again by
// itself (signature, team, application, expiry, email) and refuses everything if a setting is missing.
// Settings: TEAM_DOMAIN (name.cloudflareaccess.com), POLICY_AUD, ALLOWED_EMAILS (comma-separated).
// MOVES, a KV namespace, is optional: with it the page can leave encrypted sorting changes for the computer that makes
// the budget to collect. This script cannot read them, and nothing else can be written.
// Files binding: ASSETS, with run_worker_first on, so no file is served without this check.

const FILES = {
  "/": ["/index.html", "text/html; charset=utf-8"],
  "/app.css": ["/app.css", "text/css; charset=utf-8"],
  "/base.js": ["/base.js", "text/javascript; charset=utf-8"],
  "/top.js": ["/top.js", "text/javascript; charset=utf-8"],
  "/spend.js": ["/spend.js", "text/javascript; charset=utf-8"],
  "/list.js": ["/list.js", "text/javascript; charset=utf-8"],
  "/trip.js": ["/trip.js", "text/javascript; charset=utf-8"],
  "/app.js": ["/app.js", "text/javascript; charset=utf-8"],
  "/sw.js": ["/sw.js", "text/javascript; charset=utf-8"],
  "/hosted.js": ["/hosted.js", "text/javascript; charset=utf-8"],
  "/manifest.webmanifest": ["/manifest.webmanifest", "application/manifest+json"],
  "/icon-180.png": ["/icon-180.png", "image/png"],
  "/icon-512.png": ["/icon-512.png", "image/png"],
  "/budget": ["/budget.sealed.json", "application/json; charset=utf-8"],
};

const HEADERS = {
  "Content-Security-Policy": "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types peek-offline",
  "Strict-Transport-Security": "max-age=63072000; includeSubDomains",
  "X-Content-Type-Options": "nosniff",
  "X-Frame-Options": "DENY",
  "Referrer-Policy": "no-referrer",
  "Cache-Control": "no-store",
  "X-Robots-Tag": "noindex, nofollow, noarchive",
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
  "Cross-Origin-Resource-Policy": "same-origin",
  "Permissions-Policy": "accelerometer=(), camera=(), clipboard-read=(), display-capture=(), geolocation=(), gyroscope=(), microphone=(), payment=(), usb=()",
};

const answer = (status, body, type = "text/plain; charset=utf-8") => new Response(body, { status, headers: { ...HEADERS, "Content-Type": type } });

const bytes = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const part = (s) => JSON.parse(new TextDecoder().decode(bytes(s)));

/** True only for a current Access token made for this application and one of the listed emails. */
export async function signedIn(token, env, now = Date.now() / 1000) {
  const people = (env.ALLOWED_EMAILS || "").toLowerCase().split(",").map((e) => e.trim()).filter(Boolean);
  if (!env.TEAM_DOMAIN || !env.POLICY_AUD || !people.length || !token) return false;
  try {
    const pieces = token.split(".");
    if (pieces.length !== 3) return false;
    const [head, claims] = [part(pieces[0]), part(pieces[1])];
    if (head.alg !== "RS256") return false;
    const issuer = `https://${env.TEAM_DOMAIN}`;
    const r = await fetch(`${issuer}/cdn-cgi/access/certs`, { cf: { cacheTtlByStatus: { "200-299": 300, "300-599": 0 }, cacheEverything: true } });
    if (!r.ok) return false;
    const jwk = (await r.json()).keys.find((k) => k.kid === head.kid);
    if (!jwk) return false;
    const key = await crypto.subtle.importKey("jwk", { kty: jwk.kty, n: jwk.n, e: jwk.e }, { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, ["verify"]);
    if (!(await crypto.subtle.verify("RSASSA-PKCS1-v1_5", key, bytes(pieces[2]), new TextEncoder().encode(`${pieces[0]}.${pieces[1]}`)))) return false;
    return claims.iss === issuer
      && [].concat(claims.aud).includes(env.POLICY_AUD)
      && typeof claims.exp === "number" && claims.exp > now
      && (claims.nbf === undefined || claims.nbf <= now + 30)
      && typeof claims.email === "string" && people.includes(claims.email.toLowerCase());
  } catch {
    return false;
  }
}

/** GET lists the changes that wait. POST adds one: the page's own encrypted text, and nothing that is not in that shape. */
async function moves(request, env, url) {
  if (request.headers.get("X-Budget-Peek") !== "1") return answer(403, "Refused.");
  const { keys } = await env.MOVES.list({ limit: 100 });
  if (request.method === "GET") {
    const all = await Promise.all(keys.map((k) => env.MOVES.get(k.name)));
    return answer(200, JSON.stringify(all.filter(Boolean)), "application/json; charset=utf-8");
  }
  // A browser always sends Origin with a POST, and only this page's own is taken.
  if (request.headers.get("Origin") !== url.origin) return answer(403, "Refused.");
  if (keys.length >= 100) return answer(429, "Too many changes are waiting.");
  const text = await request.text();
  let v = null;
  try { v = text.length <= 4096 ? JSON.parse(text) : null; } catch { /* Refused below. */ }
  const b64 = (s) => typeof s === "string" && /^[A-Za-z0-9+/]+=*$/.test(s);
  if (!v || v.v !== 1 || Object.keys(v).length !== 4 || ![v.salt, v.iv, v.data].every(b64)) return answer(400, "Not a change this page makes.");
  await env.MOVES.put(crypto.randomUUID(), text, { expirationTtl: 30 * 86400 });
  return answer(200, "{}", "application/json; charset=utf-8");
}

export default {
  async fetch(request, env) {
    if (!(await signedIn(request.headers.get("Cf-Access-Jwt-Assertion"), env))) return answer(403, "Not signed in.");
    const url = new URL(request.url), { pathname } = url;
    if (env.MOVES && pathname === "/moves" && ["GET", "POST"].includes(request.method)) return moves(request, env, url);
    if (request.method !== "GET") return answer(405, "Method not allowed.");
    if (!Object.hasOwn(FILES, pathname)) return answer(404, "Not found.");
    if (pathname === "/budget" && request.headers.get("X-Budget-Peek") !== "1") return answer(403, "Refused.");
    const [file, type] = FILES[pathname];
    const r = await env.ASSETS.fetch(new URL(file, request.url));
    return r.ok ? answer(200, r.body, type) : answer(404, "Not found.");
  },
};
