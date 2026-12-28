// Times snapping and picking on large synthetic entity lists:
//   node --experimental-strip-types tests/benchmarks/pick_snap.mjs
import { pick, snap } from "../../apps/desktop/src/lib/snap.ts";

const settings = { endpoint: true, midpoint: true, intersection: true, nearest: true, grid: false, gridSize: 0 };
for (const n of [1000, 5000, 20000]) {
  const side = Math.ceil(Math.sqrt(n));
  const entities = Array.from({ length: n }, (_, id) => {
    const a = { x: (id % side) * 120, y: Math.floor(id / side) * 120 };
    const b = { x: a.x + 100, y: a.y };
    return {
      id, kind: "wall", bbox: { min: a, max: b },
      data: { kind: "wall", axis: { type: "line", a, b }, thickness: 10 },
      shapes: [{ t: "line", a, b }],
    };
  });
  const times = (f) => {
    const out = [];
    for (let i = 0; i < 200; i++) {
      const p = { x: (i * 37) % (side * 120), y: (i * 91) % (side * 120) };
      const start = performance.now();
      f(p);
      out.push(performance.now() - start);
    }
    out.sort((x, y) => x - y);
    return `median ${out[100].toFixed(2)} ms, p95 ${out[190].toFixed(2)} ms`;
  };
  console.log(n, "snap", times((p) => snap(p, entities, 8, settings)), "| pick", times((p) => pick(p, entities, 6)));
}
