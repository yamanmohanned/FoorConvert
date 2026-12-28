// Smoke test of the packaged desktop application through WebDriver.
//
//   tauri-driver &
//   node tests/e2e/desktop-smoke.mjs <application binary> [screenshot directory]
//
// Verifies what the browser test cannot: the real webview, the content security
// policy and the Tauri commands. Native file dialogs are not driven; the plan is
// passed on the command line.

import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const driver = "http://127.0.0.1:4444";
const application = resolve(process.argv[2]);
const shots = resolve(process.argv[3] ?? join(tmpdir(), "floorconvert-desktop"));
const plan = resolve(import.meta.dirname, "../fixtures/synthetic-plan.png");
mkdirSync(shots, { recursive: true });

async function call(method, path, body) {
  const response = await fetch(`${driver}${path}`, {
    method,
    headers: { "content-type": "application/json" },
    body: body && JSON.stringify(body),
  });
  const json = await response.json();
  if (!response.ok) throw new Error(`${path}: ${json.value?.message ?? response.status}`);
  return json.value;
}

const { sessionId } = await call("POST", "/session", {
  capabilities: { alwaysMatch: { "tauri:options": { application, args: [plan] } } },
});
const session = `/session/${sessionId}`;
const run = (script, ...args) => call("POST", `${session}/execute/sync`, { script, args });
const runAsync = (script, ...args) => call("POST", `${session}/execute/async`, { script, args });
const shot = async (name) =>
  writeFileSync(join(shots, `${name}.png`), Buffer.from(await call("GET", `${session}/screenshot`), "base64"));
async function until(script, what) {
  for (let i = 0; i < 200; i++) {
    if (await run(script)) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`timed out waiting for ${what}`);
}
const invoke = (command, args) =>
  runAsync(
    `const [command, args, done] = arguments;
     window.__TAURI_INTERNALS__.invoke(command, args).then(
       (v) => done({ ok: v instanceof ArrayBuffer ? Array.from(new Uint8Array(v.slice(0, 4000))) : v }),
       (e) => done({ error: String(e) }));`,
    command,
    args,
  );

try {
  await until("return !!document.querySelector('.app[data-ready=true]')", "start");
  await run(`window.__violations = [];
    addEventListener("securitypolicyviolation", (e) => window.__violations.push(e.violatedDirective + " " + e.blockedURI));`);
  await until("return !!document.querySelector('.preview img')?.complete", "the preview of the plan given at start");
  await shot("01-prepare");
  await run("[...document.querySelectorAll('button')].find((b) => b.textContent === 'Convert to geometry').click()");
  await until("return !!document.querySelector('[data-testid=canvas] canvas')", "the workspace");
  await new Promise((r) => setTimeout(r, 1500));
  await shot("02-workspace");

  const state = (await invoke("api", { op: "state", args: {} })).ok;
  const kinds = state.document.entities.map((e) => e.kind);
  assert.ok(kinds.filter((k) => k === "wall").length >= 8, "walls reconstructed in the desktop app");
  assert.ok(kinds.includes("door") && kinds.includes("window"));
  const dxf = (await invoke("api_bytes", { op: "export", args: { format: "dxf" } })).ok;
  assert.match(Buffer.from(dxf).toString("latin1"), /SECTION[\s\S]*HEADER/);
  const denied = await invoke("plugin:dialog|open", { options: {} });
  assert.ok(denied.error, "the interface must not be able to open file dialogs itself");
  assert.deepEqual(await run("return window.__violations"), [], "no content security violations");
  console.log(`PASS  version ${state.version}, ${kinds.length} entities; screenshots in ${shots}`);
} finally {
  await call("DELETE", session).catch(() => {});
}
