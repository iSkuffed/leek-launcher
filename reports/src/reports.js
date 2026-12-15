// Pure functions: what a report may contain, and how reports become the public list.
export const RUNTIMES = ["larp", "vodka"];
export const OUTCOMES = ["clean", "crashed", "did_not_start", "stopped"];
// A group shown publicly needs at least this many runs, so no one stands out.
export const MIN_RUNS = 5;

const text = (v, max) => typeof v === "string" && v.length > 0 && v.length <= max && !/[\u0000-\u001f]/.test(v);
const maybe = (v, max) => v == null || text(v, max);
const num = (v, lo, hi) => v == null || (typeof v === "number" && Number.isFinite(v) && v >= lo && v <= hi);

/** The row to store, or null when the report is not exactly what the launcher sends. */
export function check(r, today) {
  if (!r || typeof r !== "object" || r.v !== 1) return null;
  const ok =
    RUNTIMES.includes(r.runtime) && OUTCOMES.includes(r.outcome) &&
    text(r.runtime_version, 40) && text(r.os, 60) && text(r.gpu, 80) && text(r.driver, 40) && text(r.cpu, 80) &&
    Number.isInteger(r.ram_gb) && r.ram_gb >= 1 && r.ram_gb <= 2048 &&
    Number.isInteger(r.minutes) && r.minutes >= 0 && r.minutes <= 1440 &&
    maybe(r.proton, 60) && maybe(r.upscaler, 40) && maybe(r.frame_generator, 40) &&
    num(r.fps_avg, 0, 1000) && num(r.fps_low, 0, 1000);
  // the day is the server's, so a client cannot back-date or flood one day's numbers
  return ok ? { ...r, day: today } : null;
}

/** "NVIDIA GeForce RTX 4070 Laptop GPU" -> "RTX 4070" and so on; unknown names stay as given. */
export function family(gpu) {
  const m = gpu.match(/\b(RTX|GTX|RX|Arc)\s?-?(\d{3,4})(\s?(Ti|XTX|XT|Super))?/i);
  return m ? `${m[1].toUpperCase() === "ARC" ? "Arc" : m[1].toUpperCase()} ${m[2]}${m[3] ? " " + m[3].trim() : ""}` : gpu;
}

const median = (xs) => {
  if (!xs.length) return null;
  const s = [...xs].sort((a, b) => a - b), h = s.length >> 1;
  return s.length % 2 ? s[h] : (s[h - 1] + s[h]) / 2;
};

/** Rows -> the public list: per runtime and graphics card, only groups with enough runs. */
export function aggregate(rows, now = new Date()) {
  const groups = new Map();
  for (const r of rows) {
    const key = `${r.runtime}\u0000${family(r.gpu)}`;
    (groups.get(key) ?? groups.set(key, []).get(key)).push(r);
  }
  const results = [];
  for (const [key, g] of groups) {
    if (g.length < MIN_RUNS) continue;
    const [runtime, gpu] = key.split("\u0000");
    const fps = g.map((r) => r.fps_avg).filter((x) => x != null);
    const low = g.map((r) => r.fps_low).filter((x) => x != null);
    results.push({
      runtime, gpu, runs: g.length,
      fps_median: median(fps) && +median(fps).toFixed(1),
      fps_low_median: median(low) && +median(low).toFixed(1),
      crash_rate: +(g.filter((r) => r.outcome === "crashed" || r.outcome === "did_not_start").length / g.length).toFixed(2),
    });
  }
  results.sort((a, b) => b.runs - a.runs);
  return { v: 1, updated: now.toISOString(), min_runs: MIN_RUNS, results };
}
