import { check, aggregate } from "./reports.js";
import { refreshOutside } from "./sources.js";

const json = (body, status = 200, extra = {}) =>
  new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", "access-control-allow-origin": "*", ...extra } });

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    // The public list, rebuilt at most hourly: the edge caches it.
    if (request.method === "GET" && pathname === "/v1/aggregates.json") {
      const since = new Date(Date.now() - 60 * 864e5).toISOString().slice(0, 10);
      const { results } = await env.DB.prepare(
        "SELECT runtime, gpu, fps_avg, fps_low, outcome FROM reports WHERE day >= ? LIMIT 50000").bind(since).all();
      // other sites' public numbers: each source's newest snapshot, credited by `source`
      const outside = (await env.DB.prepare(
        `SELECT source, day, name, runs, fps, rating, score, crashes FROM outside_results o
         WHERE day = (SELECT max(day) FROM outside_results WHERE source = o.source) ORDER BY source, score DESC`).all()).results;
      return json({ ...aggregate(results), outside }, 200, { "cache-control": "public, max-age=3600" });
    }
    if (request.method === "POST" && pathname === "/v1/report") {
      if (Number(request.headers.get("content-length") ?? 0) > 2048) return json({ error: "too large" }, 413);
      const row = check(await request.json().catch(() => null), new Date().toISOString().slice(0, 10));
      if (!row) return json({ error: "not a Leek Launcher report" }, 400);
      // no IP address and no identifier is read, kept or logged here
      await env.DB.prepare(
        `INSERT INTO reports (day, runtime, runtime_version, os, gpu, driver, cpu, ram_gb, proton, upscaler, frame_generator, fps_avg, fps_low, minutes, outcome)
         VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)`).bind(
        row.day, row.runtime, row.runtime_version, row.os, row.gpu, row.driver, row.cpu, row.ram_gb,
        row.proton ?? null, row.upscaler ?? null, row.frame_generator ?? null,
        row.fps_avg ?? null, row.fps_low ?? null, row.minutes, row.outcome).run();
      return json({ ok: true }, 201);
    }
    return json({ error: "not found" }, 404);
  },
  // once a day (wrangler.toml): copy other sites' public numbers into outside_results
  async scheduled(event, env, ctx) {
    ctx.waitUntil(refreshOutside(env.DB));
  },
};
