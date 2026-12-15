-- One row per shared run. Nothing here names a person, a machine or a file.
CREATE TABLE IF NOT EXISTS reports (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  day TEXT NOT NULL,            -- the date only, YYYY-MM-DD
  runtime TEXT NOT NULL,        -- larp or vodka
  runtime_version TEXT NOT NULL,
  os TEXT NOT NULL,
  gpu TEXT NOT NULL,
  driver TEXT NOT NULL,
  cpu TEXT NOT NULL,
  ram_gb INTEGER NOT NULL,
  proton TEXT,
  upscaler TEXT,
  frame_generator TEXT,
  fps_avg REAL,
  fps_low REAL,
  minutes INTEGER NOT NULL,
  outcome TEXT NOT NULL         -- clean, crashed, did_not_start or stopped
);
CREATE INDEX IF NOT EXISTS reports_day ON reports (day);

-- Public numbers from other sites, one snapshot per source per day, copied by the Worker's daily cron (src/sources.js). Never mixed into `reports`.
CREATE TABLE IF NOT EXISTS outside_results (
  source TEXT NOT NULL,   -- viceboard | buildwatch | portwatch
  day TEXT NOT NULL,
  name TEXT NOT NULL,
  runs INTEGER,           -- runs or testers the source counted
  fps REAL,
  rating REAL,            -- 1 to 5, ViceBoard review average
  score REAL,             -- 0 to 100, the source's own score
  crashes INTEGER,        -- reviews that mention a crash
  PRIMARY KEY (source, day, name)
);
