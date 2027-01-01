# Metrics and privacy

What each number means, how it is counted, and what is stored. All data is in one SQLite file on your own server.

## What is stored for a page view

- the page, the time, and the website or campaign that the visitor came from;
- the country and city, the browser, the operating system, and the type of device;
- the time on the page, and how far the visitor scrolled;
- the [speed](#speed) of the page, as the browser measured it;
- a visitor hash that changes every day.

It also stores:

- **Clicks on buttons that you named, and likes:** the name or the number, with the page, the place, the browser, and
  the visitor hash. A click also keeps the source and the campaign tags of its view.
- **Clicks on links to other websites:** the hostname, and for GitHub also the owner and the repository. With the page,
  the source, the place and the browser of the view, but no visitor hash.
- **Visits to missing pages:** the address, and the page or website that linked there. Nothing about the visitor.

It does not store the IP address or the full browser name (user agent) of a visitor, and it sets no cookies. Views stay
until you delete the database.

**The visitor hash** is made from a random daily value, the website, the IP address, and the browser name. Each UTC day
has a new random value, and the server then deletes the old one from its database. So the same person has another hash
each day. A [backup](setup.md#backups) can hold the value of the day it was made.

**Keep personal data out of your addresses.** PagePatrol removes the part after `?`, but stores the path, the campaign
tags, and the website that a visitor came from. A page such as `/invite/jane@example.com` would be in your reports.
[Imported data](setup.md#bring-over-the-data-of-pagepulse-or-ooops) stays as the old app stored it, so very old
addresses there can still have the part after `?`.

> [!NOTE]
> This page explains the technology. Whether you need consent or a privacy notice depends on the rules of your country.

## What is stored for an error

The [error client](client.md) sends errors, and no page views. For each issue, PagePatrol keeps the type, the message,
the level, how often it happened, and when. It also keeps up to 3 examples of an issue, with:

- the stack trace, and the address of the page;
- the full browser name, and the size of the window and screen;
- the last steps, such as pages, clicks on a kind of element, and failed requests;
- the `tags` and `extra` that your app adds.

The error client removes the part after `?` or `#` from the address of the page. Messages, stack traces, steps, `tags`
and `extra` can still hold personal data, such as what a visitor typed. [`redact`](client.md#private-text) hides private
text in messages, stack traces and paths, but not in `tags` and `extra`. What another program sends to the
[API](api.md#send-errors) is stored as it is. PagePatrol does not add the IP address of the sender to an error.

## What is stored for uptime

Only for the websites that you chose, for each day: how many checks were good, how many failed during downtime, and the time of the answers. For
each downtime: its begin, its end, and the reason. All of it stays for 12 months. The last check of each website is stored too, until the
next one. See [Uptime](uptime.md).

The address to check is a setting, so it stays, also when you switch the checks off or remove the website, and it is in the
backups. When it holds a secret, such as `/health?key=…`, empty it before you switch the checks off or remove the website, and save.

## What leaves your server

Your data leaves the server in emails, in what a connected [AI assistant](mcp.md) reads, and in what you make public:
the view and like counters, the popular list, and the [public statistics page](dashboard.md#public-statistics-page).

The [uptime checks](uptime.md) open your websites from your server. Only when one fails, they also open `one.one.one.one`
or `dns.google`, to see whether the server has internet. They send nothing about you or your websites there.

## Main numbers

| Number | Meaning |
| :--- | :--- |
| **Visitors** | Different people per day. Someone who visits on 3 days of a week counts as 3 visitors. |
| **Page views** | Pages opened, also inside single-page apps. Prefetched links and known bots do not count. A bot that looks like a normal browser still counts. |
| **Views per visitor** | The average number of page views of one visitor. |
| **Bounce rate** | The share of visitors with exactly one page view on the website, within the period. |
| **Time on page** | How long the page was open and visible, on average. At most 30 minutes per view. |
| **Likes** | All likes given. One visitor can add up to 10 likes per page and day. A like has no source, so it is left out when you filter by a source or a campaign. |
| **Live** | Visitors with a page view in the last 5 minutes. |

Days and hours use the time zone of your browser. The visitor hash changes at midnight UTC, so one person can count
twice on one of your days.

## Reading

- **Scroll depth:** the farthest point that the reader reached, from 0 to 100%.
- **Reading completion:** the share of views that reached at least 90% of the page and lasted at least 10 seconds. A
  short page can fit on one screen, so this is an estimate.
- Not every view reports time and depth, such as a page of a single-page app that nobody scrolled. Each number counts only
  the views that do.
- Going back to a page that the browser kept open is no new view: its time goes on.

## Speed

The browser of each visitor measures three numbers while it loads and shows a page. PagePatrol only reads them. Google
calls them Core Web Vitals, and uses them in its search results.

| Number | Meaning | Good | Poor | Name at Google |
| :--- | :--- | :--- | :--- | :--- |
| **Main content** | The time until the largest text or picture shows | up to 2.5&nbsp;s | over 4&nbsp;s | LCP |
| **Click response** | The time until the page reacts to a click, a tap or a key. The slowest one of the visit counts, but on a page with many clicks one in 50 is left out | up to 200&nbsp;ms | over 500&nbsp;ms | INP |
| **Page jumps** | How much the page moves by itself, such as when a picture loads late | up to 0.1 | over 0.25 | CLS |

- **The value** is the one that three of four views reach or beat. So a few very slow visits do not change it. It needs at
  least 5 measured views.
- **Not every view has all three.** Safari and Firefox do not measure page jumps, and old browsers measure nothing.
  Without a click there is no click response. A page that loads in a background tab has no time for the main content, and
  no page jumps.
- **In a single-page app,** only the page that the browser loaded is measured, not the next ones that the app opens.
- **The weekly email** names up to three pages of each website that became slower: a number is not good now, and at least a
  quarter worse than in the week before. Both weeks need 20 views that measured it.

## Ways through a website

- **Page transitions:** two different pages that the same visitor opened one after the other, within 30 minutes and on
  the same UTC day.
- **Entry pages:** views that came directly or from another website.
- **Exit pages:** pages after which the visitor opened no other page for 30 minutes. The newest views, and those just
  before midnight UTC, are left out.
- **Outbound links:** clicks on links to other websites.
- **Button clicks:** clicks on the buttons that you [gave a name](tracking.md#button-clicks). **Visitors** counts each
  person once a day for each button.

Several open tabs or a shared network can mix up these estimates.

## Public counters

`pagePatrol.stats()` and `/api/v1/stats` give totals that stay:

- **Views** count each visitor once per page and UTC day, so a reload does not raise them.
- **Likes** count every like, up to 10 per visitor, page, and UTC day.

## Errors

- **Events:** how often an error happened. One tab with a loop can add many.
- **Page visits:** in how many opened pages it happened. It counts pages, not people.
- An issue can **grow** when it has at least 100 events on one day, and at least 5 times as many as on its busiest day
  of the 7 days before. An issue that is new, or opened again less than a day ago, does not count.

## Limits

- Each app can send 5,000 reports a day, make 200 new issues a day, and keep 2,000 issues. You can change these in its
  settings, under **Sites**. The same error many times in one send is one report.
- When the database is larger than `PAGEPATROL_MAX_DB_MB`, errors are only counted: no new issues and no details. Page
  views are always kept.
- An issue without events for 90 days is deleted. An ignored issue stays while its days run.
- A view gets no more time or scroll depth after midnight UTC, or after the IP address of the visitor changes.
- The traffic report uses one time-zone offset for a whole period. Where clocks change for summer time, older views can
  be one hour off.
