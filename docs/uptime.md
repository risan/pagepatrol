# Uptime

When a website is down, its pages do not load, so they send no views and no errors. That is why PagePatrol can also open your
websites once a minute, and send you an email when one does not answer.

There is nothing to install. No website is checked until you choose it: open **Uptime**, and press the button with its
name. A website that runs on your own server, or needs a database, gains the most. Static pages at a large host are rarely
down.

## What counts as down

PagePatrol opens the home page, such as `https://example.com/`. A check fails when:

- the domain name is not found, or the server does not take the connection;
- the certificate has expired, or is not valid;
- there is no answer within 10 seconds;
- the answer is an error, which is a status from 400 up.

After **three failed checks in a row** the website is down, so you know it within about three minutes. One good check, and
it is up again. One or two failed checks alone count for nothing.

PagePatrol follows a redirect on the same website, also to or from `www.`. A redirect to another website is a good answer.

A website that never answered shows **No answer yet**, and sends no email. So you can add a website before it is online.

## Choose the address

The settings of a website are behind the gear button, under **Uptime** and under **Sites**:

- **Check that this site is up** switches the checks on or off.
- **Address to check** takes a path, such as `/health`, or a full address, such as `https://api.example.com/health`. Leave
  it empty for the home page.

A good address also asks what your website needs, such as its database, and answers with status 500 when that fails. After
you change the address, it must answer once before it can be down.

> [!NOTE]
> The checks are normal requests. They run no scripts, so they are not in your traffic report. Your host can count them:
> one website gets 1,440 requests a day, and more when its address redirects.

## Emails

You need a [mail server](setup.md#5-emails). PagePatrol sends:

- one email when a website is down, with the reason;
- one email when it is up again, with how long it was down.

When a website goes down again and again, there are at least 30 minutes between two emails that it is down.

## Read the numbers

- **90 days** and **12 months:** one mark for each day in UTC, or for each week. Green is without downtime, yellow with
  some, and red with more than an hour. Point at a mark to read its numbers.
- **Up:** the share of good checks. It is rounded down, so 100% means no downtime at all.
- **Answer time:** the average of 7 days. It is the time until the first part of the answer, with the lookup of the name and
  the secure connection.
- **Downtime:** when a website went down, for how long, and why. It stays for 12 months, like all these numbers, and the page lists the newest 200.

[AI assistants](mcp.md) can read the current state, the numbers and the 20 newest downtimes too. They do not see the
address that is checked, because it can hold a secret.

## Who watches PagePatrol?

PagePatrol sees your websites from one place, its own server.

- **When its server has no internet,** all your websites would look down. So when a website fails,
  PagePatrol also opens `one.one.one.one`, and `dns.google` when that fails too. When neither answers, it records
  nothing.
- **When PagePatrol itself is down,** it cannot write to you. Let a free service from outside, such as
  [UptimeRobot](https://uptimerobot.com), check `https://stats.example.com/api/health`.
