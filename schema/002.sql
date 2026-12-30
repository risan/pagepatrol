-- Uptime: whether each website answers.

-- 1 when the owner wants it checked.
ALTER TABLE sites ADD COLUMN uptime INTEGER NOT NULL DEFAULT 0;
-- A path on the domain, or a full address. Empty: the home page.
ALTER TABLE sites ADD COLUMN uptime_address TEXT NOT NULL DEFAULT '';
-- When the last email that it is down was sent.
ALTER TABLE sites ADD COLUMN down_mailed_at INTEGER;

-- One row for each website that was checked. Deleted when its address changes or its checks are switched off.
CREATE TABLE monitors (
  site TEXT PRIMARY KEY,
  checked_at INTEGER NOT NULL,
  -- The last good check, and how long the answer took. NULL until the address answered once.
  good_at INTEGER,
  ms INTEGER,
  -- The failed checks since then, when they began, and why the last one failed.
  failures INTEGER NOT NULL DEFAULT 0,
  failing_since INTEGER,
  reason TEXT
) WITHOUT ROWID;

CREATE TABLE outages (
  id INTEGER PRIMARY KEY,
  site TEXT NOT NULL,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  reason TEXT NOT NULL,
  -- 0: no email yet, 1: the email that it is down was sent, 2: nothing more to send.
  told INTEGER NOT NULL DEFAULT 0,
  -- No email before this time, after one that failed.
  quiet_until INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX outages_site ON outages (site, started_at);
CREATE UNIQUE INDEX outages_open ON outages (site) WHERE ended_at IS NULL;
CREATE INDEX outages_untold ON outages (quiet_until) WHERE told < 2;

-- The checks of one UTC day. A failed check counts only when it belongs to an outage.
CREATE TABLE uptime_daily (
  site TEXT NOT NULL,
  day INTEGER NOT NULL,
  up INTEGER NOT NULL DEFAULT 0,
  down INTEGER NOT NULL DEFAULT 0,
  -- The time of all good checks together.
  up_ms INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (site, day)
) WITHOUT ROWID;
