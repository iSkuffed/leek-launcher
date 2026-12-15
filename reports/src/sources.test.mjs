import test from "node:test";
import assert from "node:assert/strict";
import { parsePortwatch, parseBuildwatch, parseViceboard, clean, refreshOutside } from "./sources.js";

// the same sample as the launcher's src/portwatch.rs tests (plus one row that cannot be read)
const PAGE = `<tbody><tr id="row-vodka" data-tags="lab" data-score="93.8" data-testers="637" data-fps="33" data-name="vodka"><td class="rank">01</td><td><div class="project-id"><div><span class="pname"><a href="https://github.com/skuza-oss/vodka" target="_blank" rel="noopener">vodka</a></span><span class="ptype">RT off · AMD/NVIDIA · skuza-oss/vodka</span></div></div></td><td><span class="status tracked">Lab Active</span></td></tr>
<tr id="row-gimmzy" data-score="85.3" data-testers="86" data-fps="24.5"><td><span class="pname">Gimmzy &amp; co</span><span class="ptype">RT off · NVIDIA</span></td><td><span class="status private">Private</span></td></tr>
<tr id="row-broken" data-score="x" data-testers="1" data-fps="2"><td><span class="pname">Broken</span><span class="ptype">-</span></td><td><span class="status private">Private</span></td></tr></tbody>`;

test("PortWatch rows: name, score, fps, testers; a row it cannot read is skipped", () => {
  assert.deepEqual(parsePortwatch(PAGE), [
    { name: "vodka", score: 93.8, fps: 33, runs: 637 },
    { name: "Gimmzy & co", score: 85.3, fps: 24.5, runs: 86 },
  ]);
  assert.deepEqual(parsePortwatch("<html>new design</html>"), []);
});

test("BuildWatch rows come out of the JS file", () => {
  const js = `// header\nwindow.BUILDWATCH_DATA = {"projects":[{"name":"a","score":96,"metrics":{"fps":"27.3"}},{"name":"b","score":50}]};\n`;
  const [a, b] = parseBuildwatch(js);
  assert.deepEqual(a, { name: "a", fps: 27.3, score: 96 });
  assert.ok(Number.isNaN(b.fps));
});

test("ViceBoard rows map rating, runs and crashes", () => {
  const board = JSON.stringify({ ports: [{ name: "G", runs: 9, avg_fps: 22.4, verdict: 3.7, score: 93, issues: { crash: 4 } }, { name: "H" }] });
  assert.deepEqual(parseViceboard(board)[0], { name: "G", runs: 9, fps: 22.4, rating: 3.7, score: 93, crashes: 4 });
  assert.equal(parseViceboard(board)[1].crashes, 0);
});

test("clean drops bad names, nulls bad numbers, strips control characters, keeps one row per name", () => {
  const rows = clean([
    { name: "ok\u0007\n", fps: Infinity, score: 101, rating: 6, runs: 1.5, crashes: -1 },
    { name: "ok", score: 50 },
    { name: "" }, { name: "x".repeat(80) }, { name: 5 }, null,
    { name: "fine", fps: 30, score: 99, rating: 4.5, runs: 10, crashes: 0 },
  ]);
  assert.deepEqual(rows, [
    { name: "ok", runs: null, fps: null, rating: null, score: 50, crashes: null },
    { name: "fine", runs: 10, fps: 30, rating: 4.5, score: 99, crashes: 0 },
  ]);
});

// a tiny D1: remembers what was bound and batched
const fakeDb = () => {
  const db = { batches: [], prepare: (sql) => ({ bind: (...args) => ({ sql, args }) }), batch: async (s) => { db.batches.push(s); } };
  return db;
};
const NOW = new Date("2026-12-15T04:17:00Z");
const vice = (ports) => JSON.stringify({ ports });
const site = (viceText, portText = PAGE, broken = []) => async (url) => {
  const key = ["vice", "buildwatch", "portwatch"].find((k) => url.includes(k));
  if (broken.includes(key)) throw new Error("down");
  return { vice: viceText, buildwatch: 'window.X = {"projects":[{"name":"b","score":1,"metrics":{"fps":"2"}}]}', portwatch: portText }[key];
};
const G = [{ name: "G", runs: 1, avg_fps: 20, verdict: 4, score: 90, issues: {} }];
const sources = (db) => db.batches[0].slice(0, -1).map((s) => s.args[0]);

test("all three sources are written in one batch, plus the 90-day retention", async () => {
  const db = fakeDb();
  await refreshOutside(db, NOW, site(vice(G)));
  const [batch] = db.batches;
  assert.equal(batch.length, 4);
  assert.deepEqual(batch.slice(0, 3).map((s) => [s.args[0], s.args[1], JSON.parse(s.args[2]).length]),
    [["viceboard", "2026-12-15", 1], ["buildwatch", "2026-12-15", 1], ["portwatch", "2026-12-15", 2]]);
  assert.match(batch[3].sql, /DELETE FROM outside_results WHERE day < /);
  assert.deepEqual(batch[3].args, ["2026-09-16"]);
});

test("a failing source is left alone and the others still land", async () => {
  const db = fakeDb();
  await refreshOutside(db, NOW, site(vice(G), PAGE, ["buildwatch"]));
  assert.deepEqual(sources(db), ["viceboard", "portwatch"]);
});

test("zero rows never overwrite or delete anything", async () => {
  // an empty source is skipped, the rest still land
  const one = fakeDb();
  await refreshOutside(one, NOW, site(vice([])));
  assert.deepEqual(sources(one), ["buildwatch", "portwatch"]);
  // every source empty or down: no write, and not even the retention delete
  const none = fakeDb();
  await refreshOutside(none, NOW, site(vice([]), "<html>redesigned</html>", ["buildwatch"]));
  assert.equal(none.batches.length, 0);
});

test("blocked runners never reach the table, under any casing or suffix", () => {
  const rows = clean([{ name: "Whiskey", runs: 131, fps: 60 }, { name: "whiskey (v2)", runs: 4 }, { name: "Whiskeys", runs: 3 }, { name: "VODKA", runs: 5 }]);
  assert.deepEqual(rows.map((r) => r.name), ["Whiskeys", "VODKA"]);
});
