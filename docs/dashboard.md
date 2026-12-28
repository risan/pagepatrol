# Dashboard

The dashboard is at `/dashboard` on your server. One password opens it, and it works on a computer and on a phone. It
has four pages: **Traffic**, **Errors**, **Jobs**, and **Sites**.

## Sites

**Sites** lists your websites, and also the apps without a website.

- **Add site** adds a website by its domain. It also gets a place for its errors.
- The code button of a row shows the setup: the script for your pages, and the [error client](client.md) for your app.
- The gear button opens the settings. For a website: its name, the [public statistics page](#public-statistics-page),
  the public list of popular pages, the links to ignore your own visits, and removal.
- A website without page views for more than 48 hours gets a warning.
- When you remove a website, its data stays. Add the domain again to bring it back.

## Traffic

The traffic report opens with the last seven days. [Metrics and privacy](metrics.md) explains every number.

### Choose a period

- The tabs show the last 24 hours, 7, 30, or 90 days, 12 months, or all time. The arrows move one period back or
  forward.
- Choose the dates to open the calendar. Pick the first and the last day, then **Apply**. A range can have up to
  366 days.
- One day shows hours. Longer periods show days. 12 months and all time show months.
- Each period is compared with the one before it. All time has no comparison.

### All your websites together

With two or more websites, choose **All projects** in the list of websites.

- **Projects** lists every website with its visitors, views, and change.
- Someone who visits two of your websites counts as two visitors. PagePatrol cannot know that it is one person, by
  design.

### Filter the report

Choose a row in **Pages**, **Traffic sources**, **Top countries**, **Top cities**, **Devices**, **Browsers**, or
**Operating systems**. Filters of different lists add up, and show above the report. Most rows also have a button that
leaves this value out.

The address of the page holds the website, the period, and the filters, so you can bookmark a report. **Saved
filters** keeps named sets of filters in your browser.

### Look closer

- **Find a page:** press `/` and type a part of its address.
- **Chart:** choose a point to see the top pages and sources of that hour, day, or month.
- **Chart notes:** mark a date, such as a release. Notes stay in your browser.
- **Insights:** short sentences about what changed, such as a rising page or a new source.
- **Quality** in **Traffic sources:** compare how well the visitors of each source read.
- **Campaigns** in **Traffic sources:** views by [campaign tag](tracking.md#campaigns).
- **Reading completion:** which pages people finish. **Below average** lists busy pages that people finish less often.
- **Button clicks:** clicks on the buttons that you [gave a name](tracking.md#button-clicks).
- **Missing pages:** broken links to your [404 page](tracking.md#missing-pages). Filters do not apply to this list.
- **Visitor map:** drag to turn the globe. City positions are approximate.

### Export

Where a chart or list has **View data**, choose it to see the rows, then **Download CSV**. The file holds totals only,
never single visits.

## Errors

The errors page shows the events of the last 7, 30, or 90 days, and the list of issues. An issue is a group of errors
that are the same. Choose a website or app in the list to see only its issues. Ooops! kept daily counts for 30 days, so
older days are empty after an import from it.

- The tabs show **Open**, **Resolved**, **Ignored**, and **All** issues. You can filter by level, bots, environment,
  and release, and search by text.
- Tick issues to resolve, ignore, or reopen them together.
- **Page visits** says in how many opened pages an issue happened, so one tab with a loop counts once. Errors of a
  server have none.

### An issue page

- **Stack trace:** where the error happened. With [source maps](client.md#source-maps), it shows your own files and
  lines.
- **What happened before:** the last steps, such as pages, clicks, and failed requests.
- **Event details:** browser, system, device, address, and the tags that your app sent.
- **Copy for AI:** copies a short prompt that names the issue. Paste it into an
  [assistant that is connected](mcp.md) to PagePatrol, which then reads the issue.
- **Linked fix:** paste the GitHub address of the pull request, issue, or commit that fixes it.

### Resolve and ignore

- **Resolve** an issue after its fix is live. It opens again when it happens again. A tab that was open before you
  resolved the issue runs old code, so it does not open the issue again.
- **Resolve in next release** is for a fix that is not live yet. Errors of the releases that PagePatrol knows now do
  not open it again. It needs a `release` in your [error client](client.md).
- **Ignore** an issue for good, for some days, or for a number of events. With a limit, it opens again with the first
  event after the days are over, or with the event that reaches the number.

You get an email when an issue opens again, but not for the level `info`, or for an
[environment without emails](#emails).

PagePatrol deletes an issue without events for 90 days. An ignored issue stays while its days run.

## Jobs

**Jobs** lists your [scheduled jobs](jobs.md), with their last good run. Late jobs are first.

## Emails

With a [mail server](setup.md#5-emails), PagePatrol writes to you:

- **New errors:** a new issue, an issue that opens again, or an open issue that grows quickly. It checks every 5 minutes,
  and sends at most one such email in 30 minutes. Errors of the level `info` send none.
- **Late jobs:** see [Scheduled jobs](jobs.md).
- **Weekly report:** views, visitors, likes, top pages, and top sources of each website. It comes on Monday, after
  08:00.
- **Much more traffic:** when a website has far more views in 24 hours than on a usual day.
- **PagePatrol itself needs you:** when the database is over its size limit, or an app is near or over its daily limit.

To get no error emails from a staging server, open the settings of the app and name your environments under **Send
emails for these environments**, such as `production`. The staging server must send its own `environment`: events
without one always send emails.

## Public statistics page

You can switch on a page that anyone can read. The settings of the website show its address. It holds totals only, for
7 days, 30 days, or 12 months:

- visitors, views, likes, pages, traffic sources, countries, and devices;
- up to 10 rows in each list, and only rows with at least 5 views. The rest is one row, "Other";
- a source has a name only if PagePatrol knows the website, such as Google. Other websites count as "Other websites",
  and some visits from [tagged links](tracking.md#campaigns) as "Campaigns".

Cities, campaign names and tags, clicks, missing pages, reading time, and live visitors are never on it. Days are in
UTC. The page is made again at most once an hour. Switching it off works at once. It asks search engines not to list it.
