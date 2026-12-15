// Other sites' public numbers, copied once a day into `outside_results` (see schema.sql).
// Each source is read, checked and written on its own: one broken site never costs the others their rows.

const UA = "leek-reports (Leek Launcher community results)";

// ---- readers: text in, rows out ({ name, runs?, fps?, rating?, score?, crashes? }) ----

export function parseViceboard(text) {
  return JSON.parse(text).ports.map((p) => ({
    name: p.name, runs: p.runs, fps: p.avg_fps, rating: p.verdict, score: p.score, crashes: p.issues?.crash ?? 0,
  }));
}

export function parseBuildwatch(text) {
  const data = JSON.parse(text.slice(text.indexOf("{"), text.lastIndexOf("}") + 1));
  return data.projects.map((p) => ({ name: p.name, fps: parseFloat(p.metrics?.fps), score: p.score }));
}

// A port of the launcher's src/portwatch.rs `parse` (builds only): the same string scanning, no HTML library.
const between = (text, start, end) => {
  const from = text.indexOf(start);
  if (from < 0) return null;
  const rest = text.slice(from + start.length);
  const to = rest.indexOf(end);
  return to < 0 ? null : rest.slice(0, to);
};
const unescape = (t) => t.replaceAll("&#x27;", "'").replaceAll("&#039;", "'").replaceAll("&quot;", '"')
  .replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
const plain = (html) => unescape(html.replace(/<[^>]*>?/g, "").trim()); // the Rust drops from '<' to '>'
const attribute = (row, name) => { const v = between(row, `data-${name}="`, '"'); return v == null ? null : unescape(v); };
const number = (s) => (s != null && /^\+?(\d+\.?\d*|\.\d+)$/.test(s) ? Number(s) : null); // what Rust's f32/u32 parse accepts

function portwatchBuild(row) {
  const status = between(row, 'class="status ', "</span>"); // a row without its status badge is not a build row
  const name = between(row, 'class="pname">', "</span>");
  const about = between(row, 'class="ptype">', "</span>");
  const score = number(attribute(row, "score"));
  const fps = number(attribute(row, "fps"));
  const testers = number(attribute(row, "testers"));
  if (status == null || name == null || about == null || score == null || fps == null || testers == null) return null;
  return { name: plain(name), score, fps, runs: testers };
}

export function parsePortwatch(html) {
  return html.split('<tr id="row-').slice(1).map((row) => portwatchBuild(row.split("</tr>")[0])).filter(Boolean);
}

// ---- checking: nothing unchecked reaches the database ----

const num = (v, min, max, int) => (typeof v === "number" && Number.isFinite(v) && v >= min && v <= max && (!int || Number.isInteger(v)) ? v : null);
const label = (v) => {
  if (typeof v !== "string") return null;
  const s = v.replace(/[\u0000-\u001f\u007f-\u009f]/g, "").trim();
  return s && s.length < 80 ? s : null;
};

// Runners kept off the site for publishing numbers that do not hold up. Matched on the name key, so "Whiskey (v2)" is blocked too.
// Whiskey: https://gta6pcportstatus.com/projects/whiskey/
const BLOCKED = new Set(["whiskey"]);
const runnerKey = (name) => name.toLowerCase().replace(/\(.*?\)/g, "").replace(/[^a-z0-9]/g, "");

// Keeps only usable rows (a row with a bad name is dropped; a bad number becomes NULL), one per name.
export function clean(rows) {
  const out = new Map();
  for (const r of rows) {
    const name = label(r?.name);
    if (name && !BLOCKED.has(runnerKey(name))) out.set(name, {
      name, runs: num(r.runs, 0, 1e9, true), fps: num(r.fps, 0, 1000), rating: num(r.rating, 1, 5),
      score: num(r.score, 0, 100), crashes: num(r.crashes, 0, 1e9, true),
    });
  }
  return [...out.values()];
}

// ---- the daily job ----

const SOURCES = [
  ["viceboard", "https://vice.kirbybirdies.com/api/board", parseViceboard],
  ["buildwatch", "https://buildwatch.online/builds.js", parseBuildwatch],
  ["portwatch", "https://portwatch.online/", parsePortwatch],
];

// One statement per source (json_each) rather than one per row: D1's free plan allows 50 queries per run.
const UPSERT = `INSERT OR REPLACE INTO outside_results (source, day, name, runs, fps, rating, score, crashes)
  SELECT ?1, ?2, json_extract(value, '$.name'), json_extract(value, '$.runs'), json_extract(value, '$.fps'),
         json_extract(value, '$.rating'), json_extract(value, '$.score'), json_extract(value, '$.crashes')
  FROM json_each(?3)`;

export async function refreshOutside(db, now = new Date(), fetchText = async (url) => {
  const res = await fetch(url, { headers: { "user-agent": UA }, signal: AbortSignal.timeout(20000) });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.text();
}) {
  const day = now.toISOString().slice(0, 10);
  const statements = [];
  for (const [source, url, parse] of SOURCES) {
    try {
      const rows = clean(parse(await fetchText(url)));
      if (!rows.length) throw new Error("no usable rows"); // never overwrite a good day with nothing
      statements.push(db.prepare(UPSERT).bind(source, day, JSON.stringify(rows)));
      console.log(`outside_results ${source}: ${rows.length} rows`);
    } catch (e) {
      console.log(`outside_results ${source}: failed, kept what was there (${e.message})`);
    }
  }
  if (!statements.length) return;
  // only the retention: older days stay for 90 days
  const oldest = new Date(now.getTime() - 90 * 864e5).toISOString().slice(0, 10);
  statements.push(db.prepare("DELETE FROM outside_results WHERE day < ?1").bind(oldest));
  await db.batch(statements);
}
