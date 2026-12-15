import test from "node:test";
import assert from "node:assert/strict";
import { check, family, aggregate, MIN_RUNS } from "./reports.js";

const good = { v: 1, runtime: "larp", runtime_version: "1.3.1", os: "Fedora Linux 44", gpu: "NVIDIA GeForce RTX 4070 Laptop GPU",
  driver: "570.1", cpu: "Ryzen 7 7700X", ram_gb: 32, fps_avg: 41.5, fps_low: 28, minutes: 55, outcome: "clean" };

test("a launcher report passes and gets the server's day", () => {
  assert.equal(check(good, "2026-12-15").day, "2026-12-15");
});
test("anything else is refused", () => {
  assert.equal(check({ ...good, v: 2 }, "d"), null);
  assert.equal(check({ ...good, runtime: "x" }, "d"), null);
  assert.equal(check({ ...good, fps_avg: 99999 }, "d"), null);
  assert.equal(check({ ...good, gpu: "a".repeat(200) }, "d"), null);
  assert.equal(check(null, "d"), null);
});
test("graphics cards group by model", () => {
  assert.equal(family("NVIDIA GeForce RTX 4070 Laptop GPU"), "RTX 4070");
  assert.equal(family("AMD Radeon RX 7900 XTX"), "RX 7900 XTX");
  assert.equal(family("Weird Card"), "Weird Card");
});
test("small groups stay private; big ones get medians and a crash rate", () => {
  const rows = Array.from({ length: MIN_RUNS }, (_, i) => ({ runtime: "larp", gpu: "RTX 4070", fps_avg: 30 + i, fps_low: 20, outcome: i === 0 ? "crashed" : "clean" }));
  rows.push({ runtime: "vodka", gpu: "RTX 4070", fps_avg: 99, fps_low: 90, outcome: "clean" });
  const { results } = aggregate(rows);
  assert.equal(results.length, 1);
  assert.deepEqual([results[0].runs, results[0].fps_median, results[0].crash_rate], [MIN_RUNS, 32, 0.2]);
});
