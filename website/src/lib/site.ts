import type { IconName } from '../components/Icon.astro';

export const REPO = 'https://github.com/risan/pagepatrol';

export interface Guide {
  id: string;
  /** The address below /docs/. */
  slug?: string;
  /** The box in the list of guides. */
  group: 'Start' | 'Collect' | 'Use' | 'Look up';
  icon: IconName;
  /** The color, as in windows.css. */
  tone: 'traffic' | 'errors' | 'yours';
  name: string;
  title: string;
  description: string;
  source: string;
}

/** In the order in which they are read. */
export const GUIDES: Guide[] = [
  {
    id: 'start',
    group: 'Start',
    icon: 'program',
    tone: 'traffic',
    name: 'Get started',
    title: 'Start with PagePatrol',
    description: 'Build PagePatrol, run it on your own server, add your first website, and report the errors of your app.',
    source: 'README.md',
  },
  {
    id: 'setup',
    slug: 'setup',
    group: 'Start',
    icon: 'database',
    tone: 'yours',
    name: 'Server setup',
    title: 'Server setup',
    description: 'Install PagePatrol on your own server, set the emails, update it, and back it up.',
    source: 'docs/setup.md',
  },
  {
    id: 'tracking',
    slug: 'tracking',
    group: 'Collect',
    icon: 'visitors',
    tone: 'traffic',
    name: 'Tracking',
    title: 'Tracking: script, clicks, and likes',
    description:
      'The PagePatrol script: button clicks, missing pages, campaigns, your own visits, and view and like counters.',
    source: 'docs/tracking.md',
  },
  {
    id: 'client',
    slug: 'client',
    group: 'Collect',
    icon: 'issues',
    tone: 'errors',
    name: 'Errors in apps',
    title: 'Errors in apps',
    description:
      'Send the errors of a website, a Node.js program, or a Cloudflare Worker to PagePatrol, with source maps.',
    source: 'docs/client.md',
  },
  {
    id: 'jobs',
    slug: 'jobs',
    group: 'Collect',
    icon: 'clock',
    tone: 'errors',
    name: 'Scheduled jobs',
    title: 'Scheduled jobs',
    description: 'Get an email when a backup, a cron job, or another scheduled job does not run.',
    source: 'docs/jobs.md',
  },
  {
    id: 'uptime',
    slug: 'uptime',
    group: 'Use',
    icon: 'health',
    tone: 'errors',
    name: 'Uptime',
    title: 'Uptime: know when a website is down',
    description: 'PagePatrol checks the websites that you choose once a minute, and sends an email when one is down.',
    source: 'docs/uptime.md',
  },
  {
    id: 'dashboard',
    slug: 'dashboard',
    group: 'Use',
    icon: 'chart',
    tone: 'traffic',
    name: 'Dashboard',
    title: 'How to use the dashboard',
    description: 'Read the traffic report, filter it, work through error issues, and choose which emails you get.',
    source: 'docs/dashboard.md',
  },
  {
    id: 'mcp',
    slug: 'mcp',
    group: 'Use',
    icon: 'assistant',
    tone: 'yours',
    name: 'AI assistants',
    title: 'Connect Claude, ChatGPT, and other AI assistants',
    description:
      'Ask Claude, ChatGPT, or another AI assistant about your visitors and your errors, with the MCP server of PagePatrol.',
    source: 'docs/mcp.md',
  },
  {
    id: 'metrics',
    slug: 'metrics',
    group: 'Look up',
    icon: 'cookie',
    tone: 'yours',
    name: 'Metrics and privacy',
    title: 'Metrics and privacy',
    description: 'What PagePatrol stores for a visit and for an error, and how each number is counted.',
    source: 'docs/metrics.md',
  },
  {
    id: 'api',
    slug: 'api',
    group: 'Look up',
    icon: 'code',
    tone: 'traffic',
    name: 'HTTP API',
    title: 'HTTP API',
    description: 'Read view counts, or send views, likes, errors, and source maps from your own code.',
    source: 'docs/api.md',
  },
  {
    id: 'architecture',
    slug: 'architecture',
    group: 'Look up',
    icon: 'steps',
    tone: 'yours',
    name: 'How it is built',
    title: 'How it is built',
    description: 'The parts of PagePatrol, and how its memory stays small.',
    source: 'docs/architecture.md',
  },
];

export function guidePath({ slug }: Guide): string {
  return slug ? `/docs/${slug}/` : '/docs/';
}
