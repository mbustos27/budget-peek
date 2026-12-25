// Collects what was sorted on the phone, makes those changes with `peek moves`, and removes them from Cloudflare.
//   node tools/moves.mjs
// Needs CLOUDFLARE_API_TOKEN (Workers KV Storage: Edit), CLOUDFLARE_ACCOUNT_ID and BUDGET_MOVES (the KV namespace's id).
// PEEK is the program to run, if it is not target/release/peek. The changes are encrypted; only peek can read them.
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export async function collect({ token, account, namespace, apply }) {
  const base = `https://api.cloudflare.com/client/v4/accounts/${account}/storage/kv/namespaces/${namespace}`;
  const ask = async (method, path) => {
    const r = await fetch(base + path, { method, headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(20000) });
    if (r.status === 404 && path.startsWith("/values/")) return null;
    if (!r.ok) {
      const v = await r.json().catch(() => ({}));
      throw new Error(`Cloudflare answered ${r.status} when asked for the phone's changes. ${(v.errors || []).map((e) => e.message).join(" ")}`.trim());
    }
    return r;
  };
  const names = [];
  for (let cursor = ""; ;) {
    const v = await (await ask("GET", `/keys?limit=1000${cursor && `&cursor=${encodeURIComponent(cursor)}`}`)).json();
    names.push(...v.result.map((k) => k.name));
    cursor = v.result_info?.cursor || "";
    if (!cursor) break;
  }
  const path = (n) => `/values/${encodeURIComponent(n)}`, texts = [];
  for (const n of names) { const r = await ask("GET", path(n)); if (r) texts.push(await r.text()); }
  if (!texts.length) return 0;
  // Removed only after peek has them. Handed over twice, a change is still made once.
  await apply(texts);
  for (const n of names) await ask("DELETE", path(n));
  return texts.length;
}

function peek(texts) {
  const dir = mkdtempSync(join(tmpdir(), "peek-")), exe = process.env.PEEK || join(dirname(fileURLToPath(import.meta.url)), "..", "target", "release", process.platform === "win32" ? "peek.exe" : "peek");
  try {
    writeFileSync(join(dir, "moves.json"), JSON.stringify(texts), { mode: 0o600 });
    process.stdout.write(execFileSync(exe, ["moves", join(dir, "moves.json")], { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }));
  } finally { rmSync(dir, { recursive: true }); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const env = process.env, need = ["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID", "BUDGET_MOVES"].filter((k) => !env[k]);
  if (need.length) { console.error(`Not set: ${need.join(", ")}.`); process.exit(1); }
  try {
    if (!await collect({ token: env.CLOUDFLARE_API_TOKEN, account: env.CLOUDFLARE_ACCOUNT_ID, namespace: env.BUDGET_MOVES, apply: peek })) console.log("No changes from the phone.");
  } catch (e) { console.error(e.status ? "peek stopped, so the phone's changes wait for the next time." : e.message); process.exit(1); }
}
