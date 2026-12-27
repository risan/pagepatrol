# Scheduled jobs

A job that never starts causes no error, so an error list does not show it. PagePatrol can watch for that: your job
reports each run that ended well, and you get an email when the next report is late.

## Report a run

You need the [error client](client.md). Call `init` first, in the same process as the job: without it, `checkIn` does
nothing. Call `checkIn` as the last step, so that it only happens after a good run. This Node.js job runs every 24 hours:

```js
import { checkIn, init } from "./vendor/pagepatrol/index.js";

init({
  endpoint: "https://stats.example.com/api/ingest",
  key: "<project public key>",
  environment: "production",
});

await runImport(); // your job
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

There is nothing to set up in the dashboard: the first report starts the watch. So PagePatrol does not know a job that
never ran. After the first run, check that the job is under **Jobs**, with its last good run.

## When you get an email

- A report is late after a tenth of the time between two runs, but after 10 minutes at least and after an hour at
  most. So a daily job is late after 25 hours.
- A late job is in one email only, until it reports again. One email can name several jobs. PagePatrol needs a
  [mail server](setup.md#5-emails) for this. It checks every 5 minutes. A failed send is tried again later.
- A job that reports again before PagePatrol writes the email is left out.
- A job that throws an error reports no good run. The email about that error is a separate one.
- When a job has a new name, or is gone from your code, delete the old one under **Jobs**. Else you get one email
  about it.

## What to know

- You can name the environments that send emails under **Sites**, in the settings of the app. Then a report from
  another environment is not stored. But a report without an `environment` always counts, and a job is known only by its
  app and name. So give every deployment its own `environment`, such as `production` and `staging`. For watches that must
  not touch each other, use separate apps.
- An app has at most 20 jobs. A report of one more is refused.
- A report counts as one of the daily items of the app. When the app reaches its daily limit, PagePatrol refuses
  reports too. So it sends no email about late jobs on that day and the next one: they may have run.
- The client tries to report up to three times. When it cannot reach the server for longer, the job looks late.
- Everyone who has the public key can send a report, and so move the next deadline. Connected
  [AI assistants](mcp.md) can read every key. So for a job where somebody would gain from hiding a stop, use an app whose
  key is on no website, and think about which assistants you connect.
