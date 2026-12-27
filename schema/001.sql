-- Traffic: one row in `sites` for each website, and one in `events` for each view, like, click or missing page.

CREATE TABLE sites (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  domain TEXT NOT NULL,
  created_at TEXT NOT NULL,
  -- 1 when anyone may read the list of the site's most viewed pages.
  popular INTEGER NOT NULL DEFAULT 0,
  -- Set when the owner removed the site. Its data stays, and adding the domain again brings it back.
  removed_at TEXT,
  -- 1 when anyone may open the site's statistics page at /public/<id>.
  public_stats INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE page_stats (
  site TEXT NOT NULL,
  slug TEXT NOT NULL,
  views INTEGER NOT NULL DEFAULT 0,
  likes INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (site, slug)
);

CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site TEXT NOT NULL,
  type TEXT NOT NULL,
  slug TEXT NOT NULL,
  path TEXT NOT NULL,
  referrer TEXT,
  source_group TEXT NOT NULL,
  country TEXT,
  city TEXT,
  browser TEXT,
  os TEXT,
  device TEXT,
  created_at TEXT NOT NULL,
  value INTEGER NOT NULL DEFAULT 1,
  visitor_hash TEXT,
  engaged_ms INTEGER,
  utm_source TEXT,
  utm_medium TEXT,
  utm_campaign TEXT,
  scroll_depth INTEGER
);

CREATE INDEX idx_events_site_time ON events(site, created_at DESC);
CREATE INDEX idx_events_site_slug_time ON events(site, slug, created_at DESC);
CREATE INDEX idx_events_visitor ON events(visitor_hash, slug);

-- One random salt per UTC day for the cookieless visitor hash; old days are deleted.
CREATE TABLE salts (
  day TEXT PRIMARY KEY,
  salt TEXT NOT NULL
);

-- One row per email: kind "weekly" with an empty site, or "spike" for each site.
CREATE TABLE notifications (
  site TEXT NOT NULL,
  kind TEXT NOT NULL,
  sent_period TEXT,
  sent_at TEXT,
  -- Set while the email is on its way.
  claimed_at TEXT,
  PRIMARY KEY (site, kind)
);

-- The last numbers of each public statistics page, so many readers cause few reads. Safe to empty.
CREATE TABLE public_reports (
  site TEXT NOT NULL,
  period TEXT NOT NULL,
  report TEXT,
  refresh_at TEXT NOT NULL,
  PRIMARY KEY (site, period)
);

-- Errors: one project for each app that reports, one row in `issues` for each different error.

CREATE TABLE projects (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE,
  address TEXT NOT NULL DEFAULT '',
  -- The website of the same app. NULL for an app without one, such as a script or a worker.
  site_id TEXT UNIQUE REFERENCES sites(id),
  public_key TEXT NOT NULL UNIQUE,
  upload_token_hash TEXT,
  daily_item_cap INTEGER NOT NULL DEFAULT 5000,
  daily_new_issue_cap INTEGER NOT NULL DEFAULT 200,
  max_issues INTEGER NOT NULL DEFAULT 2000,
  issue_count INTEGER NOT NULL DEFAULT 0,
  -- JSON list of names. Empty: every environment sends emails.
  alert_environments TEXT NOT NULL DEFAULT '[]',
  -- JSON list of [name, first seen], oldest first.
  releases TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL
);

CREATE TABLE issues (
  -- Never used again: an old email or tab must not change another issue.
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  project_id INTEGER NOT NULL,
  fingerprint TEXT NOT NULL,
  level TEXT NOT NULL,
  type TEXT,
  message TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'open',
  count INTEGER NOT NULL,
  first_seen INTEGER NOT NULL,
  last_seen INTEGER NOT NULL,
  first_release TEXT,
  last_release TEXT,
  sample_seq INTEGER NOT NULL DEFAULT 0,
  last_sample_at INTEGER NOT NULL DEFAULT 0,
  bot_count INTEGER NOT NULL DEFAULT 0,
  traffic INTEGER GENERATED ALWAYS AS
    (CASE WHEN bot_count = 0 THEN 2 WHEN bot_count = count THEN 1 ELSE 3 END) VIRTUAL,
  regressed_at INTEGER,
  fix_ref TEXT,
  resolved_at INTEGER,
  resolved_releases TEXT,
  -- A random mark while an email about this issue is due.
  alert TEXT,
  grown_at INTEGER,
  grown_from INTEGER,
  environments TEXT NOT NULL DEFAULT '[]',
  ignore_until INTEGER,
  ignore_count INTEGER,
  ignore_ended_at INTEGER,
  -- 1 while only environments that send no emails have seen it.
  quiet INTEGER NOT NULL DEFAULT 0,
  visits INTEGER,
  visits_since INTEGER,
  visit_events INTEGER NOT NULL DEFAULT 0,
  UNIQUE (project_id, fingerprint)
);

CREATE INDEX issues_alert ON issues (alert) WHERE alert IS NOT NULL;

CREATE TABLE samples (
  issue_id INTEGER NOT NULL,
  slot INTEGER NOT NULL,
  ts INTEGER NOT NULL,
  release TEXT,
  environment TEXT,
  data TEXT NOT NULL,
  PRIMARY KEY (issue_id, slot)
) WITHOUT ROWID;

CREATE TABLE issue_daily (
  issue_id INTEGER NOT NULL,
  day INTEGER NOT NULL,
  count INTEGER NOT NULL,
  PRIMARY KEY (issue_id, day)
) WITHOUT ROWID;

CREATE TABLE usage_daily (
  day INTEGER NOT NULL,
  project_id INTEGER NOT NULL,
  items INTEGER NOT NULL DEFAULT 0,
  dropped INTEGER NOT NULL DEFAULT 0,
  new_issues INTEGER NOT NULL DEFAULT 0,
  -- The newest client version, 1.2.3 as 1002003.
  client INTEGER,
  PRIMARY KEY (day, project_id)
) WITHOUT ROWID;

CREATE TABLE source_maps (
  project_id INTEGER NOT NULL,
  release TEXT NOT NULL,
  asset TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  bytes INTEGER NOT NULL,
  payload TEXT NOT NULL,
  PRIMARY KEY (project_id, release, asset)
) WITHOUT ROWID;

CREATE TABLE jobs (
  project_id INTEGER NOT NULL,
  name TEXT NOT NULL,
  environment TEXT,
  every INTEGER NOT NULL,
  last_at INTEGER NOT NULL,
  due_at INTEGER NOT NULL,
  quiet_until INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (project_id, name)
) WITHOUT ROWID;

-- What the scheduled work remembers between runs.
CREATE TABLE state (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) WITHOUT ROWID;
