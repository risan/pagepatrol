# Scheduled jobs

A job that never starts causes no error, so an error list does not show it. PagePatrol can watch for that: your job
reports each run that ended well, and you get an email when the next report is late.

## Report a run

You need the [error client](client.md). Call `checkIn` as the last step of the job, so that it only happens after a
good run. This job runs every 24 hours:

```js
import { checkIn } from "./vendor/pagepatrol/index.js";

await checkIn("nightly import", 24 * 60);
```

In a Cloudflare Worker, use the [client for Workers](client.md#cloudflare-workers):

```js
export default errors.watch({
  async scheduled(event, env, context) {
    await sendDigest(env);
    errors.checkIn("daily digest", 24 * 60, context);
  },
});
```

The number is the time between two runs in minutes, from 5 to 44,640 (31 days). Use the longest pause: a job that
runs only on workdays needs 3 days.

There is nothing to set up in the dashboard. The first report starts the watch, so PagePatrol does not know a job
that never ran. **Jobs** lists them with their last good run.

## When you get an email

- A report is late after a tenth of the time between two runs, but after 10 minutes at least and after an hour at
  most. So a daily job is late after 25 hours.
- You get one email for each job, and no other until it has reported again. PagePatrol needs a
  [mail server](setup.md#5-emails) for this. It checks every 5 minutes. A failed send is tried again later.
- When the job reports before the email is sent, there is no email: the job runs again.
- A job that throws an error reports no good run. The email about that error is a separate one.
- When a job has a new name, or is gone from your code, delete the old one under **Jobs**. Else you get one email
  about it.

## What to know

- Only environments that send emails are watched. A report from another environment is not stored, so a staging
  server cannot hide that the live job stopped. Choose the environments under **Sites**, in the settings of the app.
- An app has at most 20 jobs. A report of one more is refused.
- A report counts as one of the daily items of the app. When the app reaches its daily limit, PagePatrol refuses
  reports too. So it sends no email about late jobs on that day and the next one: they may have run.
- The client tries to report up to three times. When it cannot reach the server for longer, the job looks late.
- Everyone who has the public key can send a report. So for a job where somebody would gain from hiding a stop, use
  an app whose key is on no website.
