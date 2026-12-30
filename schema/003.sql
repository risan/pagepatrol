-- Page speed, as the browser of the visitor measured it. Only for a view that loaded the page, and only what the
-- browser reports.

-- Until the largest text or picture showed.
ALTER TABLE events ADD COLUMN lcp_ms INTEGER;
-- The slowest answer to a click, a tap or a key.
ALTER TABLE events ADD COLUMN inp_ms INTEGER;
-- How much the page jumped, without a unit. Under 0.1 is good.
ALTER TABLE events ADD COLUMN cls REAL;
