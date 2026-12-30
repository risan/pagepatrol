# AI assistants

Connect Claude, ChatGPT, or another assistant to your PagePatrol, and ask about your websites and errors in your own
words. It uses the [Model Context Protocol (MCP)](https://modelcontextprotocol.io), a standard way to give tools to an
assistant.

## Turn it on

The server needs to know its own public address. Set `PAGEPATROL_PUBLIC_URL`, such as `https://stats.example.com`,
and restart. Without it, `/mcp` is off. See [Server setup](setup.md#4-make-it-reachable).

There is no key to copy. When you connect, your PagePatrol opens a page in the browser. Type your dashboard password
there, and allow the connection.

> [!WARNING]
> Type your password only on that page. Never give it to the assistant itself.

## Connect an assistant

The address is `https://stats.example.com/mcp`, with your own host name. In the dashboard, **Sites**, then
**AI assistants**, shows it with the steps for each assistant.

- **Claude:** open Settings, then Connectors. Add a custom connector with this address.
- **ChatGPT:** open Settings, then Apps. Turn on developer mode and create an app with this address.
- **Claude Code:** run this command, then run `/mcp` and choose `pagepatrol`.

  ```bash
  claude mcp add --transport http --scope user pagepatrol https://stats.example.com/mcp
  ```

- **Codex:** run this command. If Codex does not open the browser, run `codex mcp login pagepatrol`.

  ```bash
  codex mcp add pagepatrol --url https://stats.example.com/mcp
  ```

- **Cursor:** add this to `~/.cursor/mcp.json`. Then open MCP in the settings of Cursor and connect `pagepatrol`.

  ```json
  { "mcpServers": { "pagepatrol": { "url": "https://stats.example.com/mcp" } } }
  ```

Then ask, for example:

- "How did my websites do this week, compared with the week before?"
- "Was one of my websites down this week, and why?"
- "Which sources brought the visitors who read the longest this month?"
- "List the five most frequent open errors without bots, by project."
- "Look into the newest open error and suggest a fix. Ask me before you resolve it."

## Tools

| Tool | What it does |
| :--- | :--- |
| `list_sites` | Lists your websites |
| `get_report` | Reads the traffic report of one website or all of them |
| `compare_sources` | Compares how well the visitors from each source read |
| `search_pages` | Finds pages by a part of their address |
| `get_live_visitors` | Counts the visitors of the last 5 minutes |
| `get_uptime` | Shows which websites are up, their uptime, and the last outages |
| `add_site` | Adds a website, and gives its script tag |
| `list_projects` | Lists the projects that report errors, with their keys |
| `create_project` | Makes a project for an app without a website |
| `list_issues` | Finds issues by project, status, level, or text |
| `get_issue` | Reads an issue with its stored events |
| `get_mapped_stack` | Shows a stack trace with your own files |
| `get_breadcrumbs` | Shows what happened before an error |
| `get_issue_trend` | Counts the events of an issue per UTC day |
| `get_regressions` | Finds open issues that came back |
| `get_release` | Finds issues whose first or latest release matches |
| `list_jobs` | Lists scheduled jobs, and which are late |
| `link_fix` | Links a commit or pull request to an issue |
| `resolve_issue` | Resolves an issue |
| `ignore_issue` | Ignores an issue |

An assistant cannot rename or remove a website, delete data, make numbers public, or get an upload token. It can read the
public key of every app, and a program with that key can send errors and job reports.

## Good to know

- The company behind the assistant receives the answers of the tools: your totals, page addresses, traffic sources,
  and the errors that it reads.
- Anyone can put text into a page address, a campaign tag, or an error message. Connect only assistants that you trust,
  and let your assistant ask you before it changes something.
- In traffic reports, days start at midnight in `PAGEPATROL_TZ`, unless you name another time zone. The days of an
  issue are UTC days.

## Disconnect

Run this as root on the server to disconnect every assistant:

```sh
. /etc/conf.d/pagepatrol
/usr/local/bin/pagepatrol revoke-tokens
```

A new password (`pagepatrol set-password`) does the same, and also ends every dashboard session.
