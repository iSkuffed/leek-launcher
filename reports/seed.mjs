// Copies today's public numbers from ViceBoard, BuildWatch and PortWatch into `outside_results`.
// usage: node seed.mjs <portwatch.json from the launcher's config folder> > seed.sql
//        npx wrangler d1 execute leek-reports --remote --file seed.sql
import { readFileSync } from "node:fs";
const get = async (u) => (await fetch(u, { headers: { "user-agent": "leek-launcher-seed" } })).text();
const day = new Date().toISOString().slice(0, 10);
const q = (v) => (v == null || Number.isNaN(v) ? "NULL" : typeof v === "number" ? v : `'${String(v).replace(/'/g, "''")}'`);
const rows = [];
const add = (source, name, o) => rows.push(`INSERT OR REPLACE INTO outside_results VALUES (${[source, day, name, o.runs, o.fps, o.rating, o.score, o.crashes].map(q).join(",")});`);

const board = JSON.parse(await get("https://vice.kirbybirdies.com/api/board"));
for (const p of board.ports) add("viceboard", p.name, { runs: p.runs, fps: p.avg_fps, rating: p.verdict, score: p.score, crashes: p.issues?.crash ?? 0 });

const bw = await get("https://buildwatch.online/builds.js");
for (const p of JSON.parse(bw.slice(bw.indexOf("{"), bw.lastIndexOf("}") + 1)).projects)
  add("buildwatch", p.name, { fps: parseFloat(p.metrics?.fps), score: p.score });

for (const b of JSON.parse(readFileSync(process.argv[2], "utf8")).builds) add("portwatch", b.name, { runs: b.testers, fps: b.fps, score: b.score });

console.log(rows.join("\n"));
