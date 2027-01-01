# Scheduled jobs

A job that never starts causes no error, so nobody notices. Let your job report each good run, and PagePatrol sends you an
email when the next report is late.

## Report a run

You need the [error client](client.md). Call `init` first, and `checkIn` as the last step, so that it only happens after a
good run. This job runs once a day:

```js
import { checkIn, init } from "./vendor/pagepatrol/index.js";

init({
  endpoint: "https://stats.example.com/api/ingest",
  key: "<public key>",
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

- **The name** has 1 to 100 characters.
- **The number** is the time between two runs in minutes: from 5 to 44,640, which is 31 days. Use the longest pause. A job
  that runs only on workdays needs 3 days.

There is nothing to set up in the dashboard: the first report starts the watch. After the first run, check that the job is
under **Jobs**.

## When you get an email

A job is late after its time and a tenth more: at least 10 minutes, at most an hour. So a daily job is late after 25 hours.
PagePatrol checks every 5 minutes, and needs a [mail server](setup.md#5-emails) to write to you.

- You get one email about a late job, until it reports again. One email can name several jobs.
- A job that throws an error reports no good run. The error itself is an issue, with [its own emails](dashboard.md#emails).
- When you rename or remove a job, delete the old one under **Jobs**. Otherwise you get one email about it.

## Good to know

- **Environments:** a job is known by its app and its name. When staging runs it too, give each place its own
  `environment`, and choose under **Sites** which ones send emails. A report from the others is not stored, and a job that
  already had one shows **Not watched**. A report without an `environment` always counts.
- **Limits:** an app has at most 20 jobs. A report counts as one of the daily items of the app. When the app reaches its
  daily limit, reports are refused too, so there is no email about late jobs on that day and the next one.
- **Bad connection:** the client tries up to three times. When it cannot reach the server for longer, the job looks late.

> [!WARNING]
> Whoever has the public key of an app can report a run, and hide that a job stopped. For an important job, use an app
> whose key is on no website. Connected [AI assistants](mcp.md) can read every key too.
