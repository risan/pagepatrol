# Metrics and privacy

What each number means, how it is counted, and what is stored. All data is in one SQLite file on your own server.

## What is stored for a page view

- The page, the time, and the website or campaign that the visitor came from.
- The country and city, the browser, the operating system, and the type of device.
- The time on the page and how far the visitor scrolled.
- A visitor hash that changes every day.

For a click on a button that you named, it stores the name with the same details.

It does not store the IP address or the full browser name (user agent) of a visitor, and it sets no cookies. Views stay
until you delete the database.

**The visitor hash** is made from a random daily value, the website, the IP address, and the browser name. The random
value changes at midnight UTC, and the old one is deleted. From then on, nobody can make the same hash again. So the
same person has another hash each day.

**Keep personal data out of your addresses.** PagePatrol removes the part after `?`, but stores the path, the campaign
tags, and the website that a visitor came from. A page such as `/invite/jane@example.com` would be in your reports.

This page explains the technology. Whether you need consent or a privacy notice depends on your country, so check your
own rules.

## What is stored for an error

The [error client](client.md) sends errors, and no page views. For each issue, PagePatrol keeps the type, the message,
the level, how often it happened, and when. It also keeps up to 3 examples of an issue, with:

- the stack trace, and the address of the page without the part after `?` or `#`;
- the full browser name, and the size of the window and screen;
- the last steps, such as pages, clicks on a kind of element, and failed requests;
- the `tags` and `extra` that your app adds.

An error message can hold what a visitor typed. Turn on [`redact`](client.md#private-text) to hide private text before
it leaves the browser. PagePatrol does not store the IP address of an error.

## Main numbers

| Number | Meaning |
| :--- | :--- |
| **Visitors** | Different people per day. Someone who visits on 3 days of a week counts as 3 visitors. |
| **Page views** | Pages opened, also inside single-page apps. Prefetched links and known bots do not count. A bot that looks like a normal browser still counts. |
| **Views per visitor** | Page views divided by visitors. |
| **Bounce rate** | The share of visitors with exactly one page view on the website, within the period. |
| **Time on page** | How long the page was open and visible, on average. At most 30 minutes per view. |
| **Likes** | All likes given. One visitor can add up to 10 likes per page and day. |
| **Live** | Visitors with a page view in the last 5 minutes. |

Days and hours use the time zone of your browser. The visitor hash changes at midnight UTC, so one person can count
twice on one of your days.

## Reading

- **Scroll depth:** the farthest point that the reader reached, from 0 to 100%.
- **Reading completion:** the share of views that reached at least 90% of the page and lasted at least 10 seconds. A
  short page can fit on one screen, so this is an estimate.
- Not every view reports time and depth. Each report counts only those that do.

## Ways through a website

- **Page transitions:** two different pages that the same visitor opened one after the other, within 30 minutes and on
  the same UTC day.
- **Entry pages:** views that came directly or from another website.
- **Exit pages:** the last page of a visit, after 30 minutes without another view.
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
- An issue **grows** when it has at least 100 events on one day, and at least 5 times as many as on its busiest day of
  the 7 days before.

## Limits

- Each app can send 5,000 reports a day, make 200 new issues a day, and keep 2,000 issues. You can change these under
  **Sites**, in the settings of the app. A report is one issue in a batch, with all its events there.
- When the database is larger than `PAGEPATROL_MAX_DB_MB`, errors are only counted: no new issues and no details. Page
  views are always kept.
- An issue without events for 90 days is deleted.
- Time on page is lost when a visit goes past midnight UTC, or when the IP address of the visitor changes.
- The traffic report uses one time-zone offset for a whole period. Where clocks change for summer time, older views can
  be one hour off.
