export type Level = 'error' | 'warning' | 'info';
export type Status = 'open' | 'resolved' | 'ignored';
export type IssueSort = 'last_seen' | 'count' | 'visits';

/** Times are in milliseconds. A day is the number of days since 1970 in UTC. */
export interface Project {
  id: number;
  name: string;
  address: string;
  site_id: string | null;
  public_key: string;
  daily_item_cap: number;
  daily_new_issue_cap: number;
  max_issues: number;
  created_at: number;
  /** Empty: every environment sends emails. */
  alert_environments: string[];
  has_upload_token: boolean;
}

export interface ListedProject extends Project {
  today_items: number;
  today_dropped: number;
  has_releases: boolean;
  /** The newest version of the error client that sent something lately. */
  client: string | null;
  client_outdated: boolean;
}

/** `upload_token` is only in the answer that made the token. */
export type ChangedProject = Project & { upload_token?: string };

export interface IssueBase {
  id: number;
  project_id: number;
  project_name: string;
  level: Level;
  type: string | null;
  message: string;
  status: Status;
  count: number;
  first_seen: number;
  last_seen: number;
  first_release: string | null;
  last_release: string | null;
  regressed_at: number | null;
  grown_at: number | null;
  fix_ref: string | null;
  environments: string[];
  ignore_until: number | null;
  ignore_count: number | null;
  visits: number | null;
  visits_since: number | null;
  resolved_after: string | null;
}

export interface ListedIssue extends IssueBase {
  /** 1: only bots, 2: no known bot, 3: both. */
  traffic: 1 | 2 | 3;
}

export interface IssueList {
  issues: ListedIssue[];
  total: number;
  counts: Record<Status, number>;
  environments: string[];
  releases: string[];
}

export interface Breadcrumb {
  ts: number;
  category: string;
  message: string;
}

export interface Sample {
  slot: number;
  ts: number;
  release: string | null;
  environment: string | null;
  /** What the app sent: `stack`, `url`, `tags`, `extra` and more, all of it untrusted. */
  data: Record<string, unknown> | null;
  context?: Partial<Record<'bot' | 'browser' | 'os' | 'device' | 'viewport' | 'screen', string>>;
  breadcrumbs?: Breadcrumb[];
}

export interface DayCount {
  day: number;
  count: number;
}

export interface IssueDetails {
  issue: IssueBase & { fingerprint: string; ignore_ended_at: number | null; has_releases: boolean };
  samples: Sample[];
  daily: DayCount[];
  today: number;
}

export interface ErrorAnalytics {
  today: number;
  days: number;
  totals: { events: number; active_issues: number; open_issues: number; new_issues: number };
  daily: DayCount[];
  levels: Record<Level, number>;
  top_issues: (Pick<IssueBase, 'id' | 'project_id' | 'project_name' | 'message' | 'type' | 'level' | 'status'> & {
    events: number;
  })[];
}

export interface Job {
  project_id: number;
  project_name: string;
  name: string;
  /** Minutes between two runs. */
  every: number;
  last_at: number;
  due_at: number;
  late: boolean;
  /** False when the project no longer sends emails about the environment of the job. */
  watched?: boolean;
}

export interface Usage {
  day: number;
  db_bytes: number;
  max_db_bytes: number;
}
