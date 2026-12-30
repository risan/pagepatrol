type Assistant = 'claude' | 'chatgpt' | 'claude-code' | 'codex' | 'cursor';

export const assistantTabs: { key: Assistant; label: string; short?: string }[] = [
  { key: 'claude', label: 'Claude' },
  { key: 'chatgpt', label: 'ChatGPT', short: 'GPT' },
  { key: 'claude-code', label: 'Claude Code', short: 'Code' },
  { key: 'codex', label: 'Codex' },
  { key: 'cursor', label: 'Cursor' },
];

interface AssistantSetup {
  title: string;
  code: string;
  steps: string[];
}

export function assistantSetup(assistant: Assistant, endpoint: string): AssistantSetup {
  const setups: Record<Assistant, AssistantSetup> = {
    claude: {
      title: 'Server address',
      code: endpoint,
      steps: ['In Claude, open Settings, then Connectors. Add a custom connector with this address.'],
    },
    chatgpt: {
      title: 'Server address',
      code: endpoint,
      steps: ['In ChatGPT, open Settings, then Apps. Turn on developer mode and create an app with this address.'],
    },
    'claude-code': {
      title: 'Command',
      code: `claude mcp add --transport http --scope user pagepatrol ${endpoint}`,
      steps: ['Run this command in your terminal.', 'In Claude Code, run /mcp and choose pagepatrol.'],
    },
    codex: {
      title: 'Command',
      code: `codex mcp add pagepatrol --url ${endpoint}`,
      steps: ['Run this command in your terminal. If Codex does not open the browser, run codex mcp login pagepatrol.'],
    },
    cursor: {
      title: 'Configuration',
      code: JSON.stringify({ mcpServers: { pagepatrol: { url: endpoint } } }, null, 2),
      steps: ['Add this to ~/.cursor/mcp.json.', 'In the settings of Cursor, open MCP and connect pagepatrol.'],
    },
  };

  return setups[assistant];
}

export const prompts = [
  'How did my websites do this week, compared with the week before?',
  'Which sources brought the visitors who read the longest this month?',
  'List the five most frequent open errors without bots, by project.',
  'Which errors came back after they were resolved? Show the release of each.',
  'Look into the newest open error and suggest a fix. Ask me before you resolve it.',
];

export const toolGroups: { title: string; tools: [name: string, text: string][] }[] = [
  {
    title: 'Read traffic',
    tools: [
      ['list_sites', 'Lists your websites.'],
      ['get_report', 'Reads the traffic report of a site for a period.'],
      ['compare_sources', 'Compares the visitors from each source.'],
      ['search_pages', 'Finds pages by title or address.'],
      ['get_live_visitors', 'Counts the visitors of the last five minutes.'],
      ['get_uptime', 'Shows which websites are up, and the last outages.'],
    ],
  },
  {
    title: 'Read errors',
    tools: [
      ['list_projects', 'Lists the projects that report errors.'],
      ['list_issues', 'Finds issues by project, status, level or text.'],
      ['get_issue', 'Reads an issue with its stored events.'],
      ['get_mapped_stack', 'Shows a stack trace with your own files.'],
      ['get_breadcrumbs', 'Shows what happened before an event.'],
      ['get_issue_trend', 'Counts the events of an issue per day.'],
      ['get_regressions', 'Finds issues that came back.'],
      ['get_release', 'Finds the issues of a release.'],
      ['list_jobs', 'Shows scheduled jobs, and which are late.'],
    ],
  },
  {
    title: 'Make changes',
    tools: [
      ['add_site', 'Adds a website.'],
      ['create_project', 'Adds an app that reports errors.'],
      ['link_fix', 'Links a commit or a pull request to an issue.'],
      ['resolve_issue', 'Resolves an issue, now or in the next release.'],
      ['ignore_issue', 'Ignores an issue, for some time or for good.'],
    ],
  },
];
