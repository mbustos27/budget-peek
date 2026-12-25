// The upload against a stand-in for Cloudflare: nothing leaves this computer.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { upload } from "../tools/upload.mjs";

const folder = mkdtempSync(join(tmpdir(), "peek-up-"));
mkdirSync(join(folder, "files"));
writeFileSync(join(folder, "files/index.html"), "<p>page");
writeFileSync(join(folder, "worker.js"), "export default 1");
writeFileSync(join(folder, "files/budget.sealed.json"), "{}");
const args = { folder, token: "tok", account: "acc", worker: "w", url: "https://w.example.workers.dev" };

function cloudflare({ open = false } = {}) {
  const calls = [];
  globalThis.fetch = async (u, o = {}) => {
    u = new URL(u);
    if (u.hostname === "w.example.workers.dev") return open ? new Response("numbers") : new Response(null, { status: 302, headers: { location: "https://team.cloudflareaccess.com/login" } });
    assert.equal(u.hostname, "api.cloudflare.com");
    const path = u.pathname.replace("/client/v4/accounts/acc", "");
    calls.push([o.method, path, o.headers.Authorization, o.body]);
    const ok = (result) => Response.json({ success: true, result });
    if (path === "/workers/workers/w") return ok({ id: "id1" });
    if (path.endsWith("assets-upload-session")) return ok({ jwt: "up", buckets: Object.values(JSON.parse(o.body).manifest).map((f) => [f.hash]) });
    if (path === "/workers/assets/upload") return ok(calls.filter((c) => c[1] === path).length === 2 ? { jwt: "done" } : {});
    return ok({});
  };
  return calls;
}

test("sends every file, then attaches them with the code and leaves the rest of the Worker alone", async () => {
  const calls = cloudflare();
  await upload(args);
  assert.deepEqual(calls.map((c) => `${c[0]} ${c[1]} ${c[2]}`), [
    "GET /workers/workers/w Bearer tok",
    "POST /workers/scripts/w/assets-upload-session Bearer tok",
    "POST /workers/assets/upload Bearer up",
    "POST /workers/assets/upload Bearer up",
    "PATCH /workers/workers/id1/versions/latest Bearer tok",
  ]);
  const patch = JSON.parse(calls[4][3]);
  assert.deepEqual(Object.keys(patch), ["modules", "assets"], "bindings and settings are not sent, so they stay");
  assert.deepEqual(patch.modules.map((m) => [m.name, atob(m.content_base64)]), [["worker.js", "export default 1"]]);
  assert.equal(patch.assets.jwt, "done");
  assert.equal(patch.assets.config.run_worker_first, true);
});

test("uploads nothing when the address answers without a sign-in", async () => {
  const calls = cloudflare({ open: true });
  await assert.rejects(upload(args), /without a sign-in/);
  assert.equal(calls.length, 0);
});
