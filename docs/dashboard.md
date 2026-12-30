# Dashboard

The dashboard is at `/dashboard` on your server. One password opens it, on a computer and on a phone. It has five parts:
**Traffic**, **Errors**, **Uptime**, **Jobs** and **Sites**. The menu is at the side, and on a phone at the bottom.

The list of websites at the top is for **Traffic** and **Errors**. **Uptime**, **Jobs** and **Sites** always
show everything.

## Sites

**Sites** lists your websites, and the apps that only report errors.

- **Add site** adds a website by its domain, or an app without a website.
- The **code button** of a row shows the setup: the script for your pages, and the [error client](client.md).
- The **gear button** opens the settings: the name, the [public page](#public-statistics-page), the links to
  [ignore your own visits](tracking.md#ignore-your-own-visits), the [uptime checks](uptime.md), the limits for errors, and
  removal.
- A website gets a warning when its last page view is more than 48 hours ago.
- When you remove a website, its data stays. Add the domain again to bring it back.

## Traffic

The report opens with the last 7 days. [Metrics and privacy](metrics.md) explains every number.

It has six pages. The website, the period and the filters stay when you go from one to another:

| Page | What it shows |
| :--- | :--- |
| Overview | The main numbers with their chart, what stands out, your websites, and the top pages and sources |
| Pages | All pages, the pages where visits begin and end, moves from page to page, and missing pages |
| Engagement | Time on page, scroll depth, reading completion, button clicks and outbound links |
| Sources | Channels, websites and apps, and campaigns |
| Visitors | The map, countries, cities, devices, browsers, systems, and the busy hours |
| Speed | How fast your pages are for your visitors, the slowest pages, and phones next to computers |

**Choose a period** with the button next to the title. **Custom dates** opens a calendar, for up to 366 days. The arrows
move one period back or forward. Each period is compared with the one before it, except all time.

**See all your websites together** with **All sites** in the list of websites. Someone who visits two of them counts as two
visitors: PagePatrol cannot know that it is one person, by design.

**Filter** by choosing a row in a list of pages, sources, places or devices. Filters of different lists add up. Most rows
also have a button that leaves that value out. The address of the page holds the website, the period and the filters, so
you can bookmark a report. **Saved filters** keeps named sets of filters in your browser.

**Look closer:**

| Part | What it does |
| :--- | :--- |
| Find page | Press `/`, and type a part of the address of a page |
| Main numbers | Choose one to see it in the chart |
| Chart | Choose a point to see the top pages and sources of that hour, day or month |
| Chart notes | Mark a date, such as a release. Notes stay in your browser |
| What stands out | Says what is unusual, such as a rising page or a new source. Choose a note about a page to open that page |
| Slowest pages, on Speed | Sort by any of the [three numbers](metrics.md#speed). Google uses the same three |
| Quality, on Sources | Compares how well the visitors of each source read |
| Campaigns | Counts your [tagged links](tracking.md#campaigns) |
| Reading completion | Which pages people finish. **Below average** lists busy pages that fewer people finish |
| Button clicks | Clicks on the buttons that you [gave a name](tracking.md#button-clicks) |
| Missing pages | Broken links to your [404 page](tracking.md#missing-pages). Filters do not apply here |
| Visitor map | Drag to turn the globe. The place of a city is approximate |

**Export** a chart or a list with **View data**, then **Download CSV**. The file holds totals only, never single visits.

## Errors

An issue is a group of errors that are the same. The page shows your issues, and the events of the last 7, 30 or 90 days.
You can filter by website or app, status, level, bots, environment and release, and search in the text.

- **Page visits** says in how many opened pages an issue happened, so one tab with a loop counts once. Errors of a server
  have none.
- Tick issues to resolve, ignore or reopen them together.

### An issue

- **Stack trace:** where it happened. With [source maps](client.md#source-maps), it shows your own files and lines.
- **What happened before:** the last steps, such as opened pages, clicks and failed requests.
- **Event details:** the browser, system, device and address, and the tags that your app sent.
- **Copy for AI:** a short prompt for an [assistant that is connected](mcp.md) to PagePatrol.
- **Linked fix:** the GitHub address of the pull request, issue or commit that fixes it.

### Resolve and ignore

| Choose | When | It opens again |
| :--- | :--- | :--- |
| **Resolve** | The fix is live | When it happens again. A tab that was open before runs old code, and does not count |
| **Resolve in next release** | The fix is not live yet | When it happens in a release that PagePatrol does not know yet. Your app must send its [`release`](client.md#options-of-init) |
| **Ignore** | You will not fix it | Never, or after some days, or at a number of events: you choose |

PagePatrol deletes an issue without events for 90 days. An ignored issue stays while its days run.

## Uptime

**Uptime** shows which websites are up, and when they were down. See [Uptime](uptime.md).

## Jobs

**Jobs** lists your [scheduled jobs](jobs.md) with their last good run. Late jobs are first.

## Emails

With a [mail server](setup.md#5-emails), PagePatrol writes to you about:

- **Errors:** a new issue, one that opens again, or one that grows quickly. It checks every 5 minutes, and sends at most one
  such email in 30 minutes. The level `info` sends none.
- **Downtime:** a website is down, or up again. See [Uptime](uptime.md#emails).
- **Late jobs:** see [Scheduled jobs](jobs.md).
- **The week:** views, visitors, likes, top pages and top sources of each website, on Monday after 08:00. It also names
  pages that [became slower](metrics.md#speed).
- **Much more traffic:** when a website has far more views in 24 hours than on a usual day.
- **PagePatrol itself:** when the database is over its size limit, or an app is near its daily limit.

> [!NOTE]
> For no emails from a staging server, name the others in the settings of the app, under **Send emails for these
> environments**. Staging must send its own `environment`: events without one always send emails.

## Public statistics page

You can switch on a page that anyone can read, for 7 days, 30 days or 12 months. Its address is in the settings of the
website. It shows only totals:

- visitors, views, likes, pages, sources, countries and devices;
- up to 10 rows in each list, and only rows with at least 5 views. The rest is one row, "Other";
- the names of known sources, such as Google. All others count as "Other websites" or "Campaigns".

Cities, campaigns, clicks, missing pages, reading time, speed and live visitors are never on it. Its days are in UTC. It is made
again at most once an hour, and switching it off works at once. It asks search engines not to list it.
