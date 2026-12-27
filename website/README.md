# Website

The website of PagePatrol, at `pagepatrol.risanb.com`. It is a static [Astro](https://astro.build) site on its own
Cloudflare Worker, separate from the program in the main folder.

Run these commands in this folder:

```bash
npm ci
npm run dev      # http://localhost:4321
npm run build    # checks types, links and dates, and builds into dist/
npm run deploy   # publishes it
```

- The docs pages come from `README.md` (from "Start" to "Guides") and `docs/*.md`. Change the text there. A new guide
  also needs an entry in `src/lib/site.ts`.
- The sitemap takes its dates from git, so commit before you build, and build with the full history.
- The demos on the home page are small copies of the dashboard with made-up data, in `src/lib/demo.ts`.
- PagePatrol counts the visits of this website. The script tag is in `src/layouts/Page.astro`, and only in the built
  pages, not in `npm run dev`.
