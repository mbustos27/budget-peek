// Uploads a sealed page to a Worker that is already set up (README, "A private web copy").
//   node tools/upload.mjs [FOLDER, default hosted]
// Needs CLOUDFLARE_API_TOKEN (Workers Scripts: Edit), CLOUDFLARE_ACCOUNT_ID, BUDGET_WORKER (the Worker's name)
// and BUDGET_URL (its address). The page, the numbers and the Worker's code are replaced; its sign-in and settings are not.
import { readFileSync, readdirSync } from "node:fs";
import { createHash } from "node:crypto";
import { extname, join } from "node:path";
import { pathToFileURL } from "node:url";

const TYPES = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".png": "image/png", ".json": "application/json", ".webmanifest": "application/manifest+json" };

export async function upload({ folder, token, account, worker, url }) {
  const dir = join(folder, "files");
  const files = readdirSync(dir).map((name) => {
    const body = readFileSync(join(dir, name)), b64 = body.toString("base64"), ext = extname(name);
    return { name, b64, size: body.length, type: TYPES[ext], hash: createHash("sha256").update(b64 + ext.slice(1)).digest("hex").slice(0, 32) };
  });
  const api = async (method, path, body, headers = {}) => {
    const form = body instanceof FormData;
    const r = await fetch(`https://api.cloudflare.com/client/v4/accounts/${account}${path}`, {
      method, headers: { Authorization: `Bearer ${token}`, ...(form ? {} : { "Content-Type": "application/json" }), ...headers }, body: body && (form ? body : JSON.stringify(body)),
    });
    const v = await r.json().catch(() => ({}));
    if (!r.ok || v.success === false) throw new Error(`Cloudflare answered ${r.status} to ${method} ${path}: ${(v.errors || []).map((e) => e.message).join(" ")}`);
    return v.result;
  };
  // The page must be behind the sign-in before anything new goes up.
  await locked(url);
  const { id } = await api("GET", `/workers/workers/${worker}`);
  const manifest = Object.fromEntries(files.map((f) => [`/${f.name}`, { hash: f.hash, size: f.size }]));
  let { jwt, buckets } = await api("POST", `/workers/scripts/${worker}/assets-upload-session`, { manifest });
  const pass = { Authorization: `Bearer ${jwt}` };
  for (const bucket of buckets || []) {
    const form = new FormData();
    for (const hash of bucket) {
      const f = files.find((x) => x.hash === hash);
      form.append(hash, new Blob([f.b64], { type: f.type }), hash);
    }
    jwt = (await api("POST", "/workers/assets/upload?base64=true", form, pass)).jwt || jwt;
  }
  await api("PATCH", `/workers/workers/${id}/versions/latest?deploy=true`,
    { modules: [{ name: "worker.js", content_type: "application/javascript+module", content_base64: readFileSync(join(folder, "worker.js")).toString("base64") }], assets: { jwt, config: { run_worker_first: true, html_handling: "none", not_found_handling: "none" } } }, { "Content-Type": "application/merge-patch+json" });
  await locked(url);
}

/** Every path must send a visitor who is not signed in to the sign-in page, or refuse. */
async function locked(url) {
  for (const path of ["/", "/budget", "/budget.sealed.json"]) {
    const r = await fetch(new URL(path, url), { redirect: "manual", headers: { "X-Budget-Peek": "1" } });
    const there = r.headers.get("location") || "";
    if (r.status !== 403 && !(r.status === 302 && new URL(there).hostname.endsWith(".cloudflareaccess.com"))) {
      throw new Error(`${path} answered ${r.status} without a sign-in. Turn the Worker's address off and check its Access application.`);
    }
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const env = process.env, need = ["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID", "BUDGET_WORKER", "BUDGET_URL"].filter((k) => !env[k]);
  if (need.length) { console.error(`Not set: ${need.join(", ")}.`); process.exit(1); }
  try {
    await upload({ folder: process.argv[2] || "hosted", token: env.CLOUDFLARE_API_TOKEN, account: env.CLOUDFLARE_ACCOUNT_ID, worker: env.BUDGET_WORKER, url: env.BUDGET_URL });
    console.log("Uploaded. Visitors without a sign-in are refused.");
  } catch (e) { console.error(e.message); process.exit(1); }
}
