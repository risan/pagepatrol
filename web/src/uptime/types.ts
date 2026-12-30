/** Times are in milliseconds. A day is the number of days since 1970 in UTC. */
export interface CheckedDay {
  day: number;
  up: number;
  down: number;
  /** The time of all good checks together. */
  up_ms: number;
}

export interface CheckedSite {
  id: string;
  name: string;
  domain: string;
  address: string;
  /** `waiting`: it did not answer yet, not even once. */
  status: 'up' | 'down' | 'waiting' | 'off';
  checked_at: number | null;
  down_since: number | null;
  reason: string | null;
  ms: number | null;
  ms_7d: number | null;
  uptime_7d: number | null;
  uptime_30d: number | null;
  uptime_90d: number | null;
  uptime_12mo: number | null;
  /** Oldest first, only days with checks. */
  days: CheckedDay[];
  /** The same for each of the last 52 weeks, with their first day. The last one ends today. */
  weeks: CheckedDay[];
}

export interface Outage {
  id: number;
  site: string;
  domain: string;
  started_at: number;
  ended_at: number | null;
  reason: string;
}

export interface Uptime {
  today: number;
  sites: CheckedSite[];
  outages: Outage[];
}
