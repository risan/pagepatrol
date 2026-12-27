export const REPO = 'https://github.com/risan/pagepatrol';

export interface Guide {
  id: string;
  /** The address below /docs/. */
  slug?: string;
  name: string;
  title: string;
  description: string;
  source: string;
  /** Shows the description, for a guide without its own first sentence. */
  intro?: boolean;
}

export const GUIDES: Guide[] = [
  {
    id: 'start',
    name: 'Get started',
    title: 'Start with PagePatrol',
    description: 'Build PagePatrol, run it on your own server, add your first website, and report the errors of your app.',
    source: 'README.md',
  },
  {
    id: 'tracking',
    slug: 'tracking',
    name: 'Tracking',
    title: 'Tracking: script, clicks, and likes',
    description:
      'The PagePatrol script: button clicks, missing pages, campaigns, your own visits, and view and like counters.',
    source: 'docs/tracking.md',
  },
  {
    id: 'client',
    slug: 'client',
    name: 'Errors in apps',
    title: 'Errors in apps',
    description:
      'Send the errors of a website, a Node.js program, or a Cloudflare Worker to PagePatrol, with source maps.',
    source: 'docs/client.md',
  },
  {
    id: 'jobs',
    slug: 'jobs',
    name: 'Scheduled jobs',
    title: 'Scheduled jobs',
    description: 'Get an email when a backup, a cron job, or another scheduled job does not run.',
    source: 'docs/jobs.md',
  },
  {
    id: 'dashboard',
    slug: 'dashboard',
    name: 'Dashboard',
    title: 'How to use the dashboard',
    description: 'Read the traffic report, filter it, work through error issues, and choose which emails you get.',
    source: 'docs/dashboard.md',
  },
  {
    id: 'mcp',
    slug: 'mcp',
    name: 'AI assistants',
    title: 'Connect Claude, ChatGPT, and other AI assistants',
    description:
      'Ask Claude, ChatGPT, or another AI assistant about your visitors and your errors, with the MCP server of PagePatrol.',
    source: 'docs/mcp.md',
  },
  {
    id: 'metrics',
    slug: 'metrics',
    name: 'Metrics and privacy',
    title: 'Metrics and privacy',
    description: 'What PagePatrol stores for a visit and for an error, and how each number is counted.',
    source: 'docs/metrics.md',
  },
  {
    id: 'api',
    slug: 'api',
    name: 'HTTP API',
    title: 'HTTP API',
    description: 'Read view counts, or send views, likes, errors, and source maps from your own code.',
    source: 'docs/api.md',
  },
  {
    id: 'setup',
    slug: 'setup',
    name: 'Server setup',
    title: 'Server setup',
    description: 'Install PagePatrol on your own server, set the emails, update it, and back it up.',
    source: 'docs/setup.md',
  },
  {
    id: 'architecture',
    slug: 'architecture',
    name: 'How it is built',
    title: 'How it is built',
    description: 'The parts of PagePatrol, and how its memory stays small.',
    source: 'docs/architecture.md',
  },
];

export function guidePath({ slug }: Guide): string {
  return slug ? `/docs/${slug}/` : '/docs/';
}
