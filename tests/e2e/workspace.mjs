// End-to-end test of the interface against the real core through the
// development server.
//
//   node tests/e2e/workspace.mjs <screenshot directory>
//
// Requires a built interface (apps/desktop/dist), a built dev-server binary and
// the Playwright package (resolved from NODE_PATH or a local install).

import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
const { chromium } = require("playwright");

const root = resolve(import.meta.dirname, "../..");
const shots = resolve(process.argv[2] ?? join(tmpdir(), "floorconvert-e2e"));
mkdirSync(shots, { recursive: true });
const data = mkdtempSync(join(tmpdir(), "floorconvert-data-"));
const port = 4831;
const exe = process.platform === "win32" ? ".exe" : "";
const server = spawn(
  join(root, `target/release/dev-server${exe}`),
  [join(root, "apps/desktop/dist"), data, String(port)],
  { stdio: ["ignore", "pipe", "inherit"] },
);
await new Promise((ok, fail) => {
  server.stdout.once("data", ok);
  server.once("exit", (code) => fail(new Error(`dev-server exited with ${code}`)));
});

const browser = await chromium.launch({ args: ["--use-gl=swiftshader", "--enable-webgl", "--ignore-gpu-blocklist"] });
const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, acceptDownloads: true });
const problems = [];
page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
page.on("pageerror", (e) => problems.push(String(e)));

const state = () =>
  page.evaluate(async () => {
    const r = await fetch("/api/state", { method: "POST", headers: { "x-floorconvert-args": "%7B%7D" } });
    return r.json();
  });
const count = async (kind) => (await state()).document.entities.filter((e) => e.kind === kind).length;
const shot = (name) => page.screenshot({ path: join(shots, `${name}.png`) });

/** Screen position of a plan coordinate, from the camera the canvas reports. */
async function screenOf(point) {
  const canvas = page.getByTestId("canvas");
  const [zoom, x, y] = (await canvas.getAttribute("data-camera")).split(",").map(Number);
  const height = Number(await canvas.getAttribute("data-sheet-height"));
  const box = await canvas.boundingBox();
  return [box.x + point.x * zoom + x, box.y + (height - point.y) * zoom + y];
}
const clickPlan = async (point) => page.mouse.click(...(await screenOf(point)));
async function until(check, what) {
  for (let i = 0; i < 100; i++) {
    if (await check()) return;
    await page.waitForTimeout(50);
  }
  throw new Error(`timed out waiting for ${what}`);
}

try {
  await page.goto(`http://127.0.0.1:${port}/`);
  await page.locator(".app[data-ready=true]").waitFor();
  await shot("01-welcome");

  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Import floor plan" }).last().click();
  await (await chooser).setFiles(join(root, "tests/fixtures/synthetic-plan.png"));
  await page.locator(".preview img").waitFor();
  await shot("02-prepare");
  await page.getByRole("button", { name: "Convert to geometry" }).click();
  await page.getByTestId("canvas").waitFor();
  await until(async () => (await state()).document != null, "conversion");
  await page.waitForTimeout(600);
  assert.ok((await count("wall")) >= 8, "walls were reconstructed");
  assert.ok((await count("door")) >= 5, "doors were recognised");
  await shot("03-workspace");

  // Calibrate on the longest horizontal wall: the drawing dimensions this facade as 15000 mm.
  const walls = (await state()).document.entities.filter((e) => e.data.kind === "wall" && e.data.axis.type === "line");
  const horizontal = walls
    .map((w) => w.data.axis)
    .filter((s) => Math.abs(s.a.y - s.b.y) < 1)
    .sort((a, b) => Math.abs(b.a.x - b.b.x) - Math.abs(a.a.x - a.b.x))[0];
  await page.keyboard.press("k");
  await clickPlan(horizontal.a);
  await clickPlan(horizontal.b);
  await page.getByTestId("calibrate-distance").fill("15000");
  await page.getByRole("button", { name: "Apply scale" }).click();
  await until(async () => (await state()).document.mm_per_unit != null, "calibration");
  const scale = (await state()).document.mm_per_unit;
  assert.ok(Math.abs(Math.abs(horizontal.a.x - horizontal.b.x) * scale - 15000) < 1, "picked points snapped to the wall ends");

  // Draw a wall outside the plan, put a door in it, then undo both.
  const top = Math.max(...walls.flatMap((w) => [w.data.axis.a.y, w.data.axis.b.y]));
  const before = { wall: await count("wall"), door: await count("door") };
  const left = Math.min(horizontal.a.x, horizontal.b.x);
  const a = { x: left, y: top + 60 };
  const b = { x: left + 400, y: top + 60 };
  await page.keyboard.press("w");
  await clickPlan(a);
  await clickPlan(b);
  await page.keyboard.press("Escape");
  await until(async () => (await count("wall")) === before.wall + 1, "new wall");
  await page.keyboard.press("d");
  await clickPlan({ x: (a.x + b.x) / 2, y: a.y });
  await until(async () => (await count("door")) === before.door + 1, "new door");
  await shot("04-edited");
  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+z");
  await until(async () => (await count("door")) === before.door && (await count("wall")) === before.wall, "undo");

  // Selecting a wall shows its properties; typing a thickness applies it.
  await page.keyboard.press("v");
  await clickPlan({ x: (horizontal.a.x + horizontal.b.x) / 2 + 3, y: horizontal.a.y });
  await page.getByTestId("properties").waitFor();
  await page.getByLabel("Thickness").first().fill("300");
  await page.keyboard.press("Enter");
  await until(
    async () => (await state()).document.entities.some((e) => e.data.kind === "wall" && Math.abs(e.data.thickness * scale - 300) < 0.5),
    "thickness edit",
  );
  await shot("05-selected");

  await page.getByRole("button", { name: "Show source and geometry side by side" }).click();
  await page.waitForTimeout(500);
  await shot("06-split");
  await page.getByRole("button", { name: "Use light theme" }).click();
  await page.waitForTimeout(500);
  await shot("07-light");
  await page.getByRole("button", { name: "Overlay source and geometry" }).click();
  await page.getByRole("button", { name: "Use dark theme" }).click();

  await page.getByRole("button", { name: "Export", exact: true }).click();
  await page.getByRole("button", { name: "Export DXF" }).waitFor();
  await shot("08-export");
  let download = page.waitForEvent("download");
  await page.getByRole("button", { name: "Export DXF" }).click();
  const dxf = join(shots, "export.dxf");
  await (await download).saveAs(dxf);
  assert.match(readFileSync(dxf, "utf8"), /A-WALL[\s\S]*LWPOLYLINE|LWPOLYLINE[\s\S]*A-WALL/);

  download = page.waitForEvent("download");
  await page.keyboard.press("Control+s");
  const project = join(shots, "plan.fcproj");
  await (await download).saveAs(project);
  assert.ok(statSync(project).size > 1000);
  await until(async () => !(await state()).document.dirty, "saved state");

  assert.deepEqual(problems, [], "no console errors");
  console.log(`PASS  screenshots in ${shots}`);
} catch (error) {
  await shot("failure").catch(() => {});
  console.error(problems.join("\n"));
  throw error;
} finally {
  await browser.close();
  server.kill();
}
