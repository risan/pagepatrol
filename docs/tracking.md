# Tracking

One script tag counts your visitors. Everything else on this page is optional.

## The script tag

Add it to the `<head>` of every page:

```html
<script defer src="https://stats.example.com/script.js" data-site="example.com"></script>
```

It counts page views, how long a page is visible, how far people scroll, [how fast it is](metrics.md#speed), and clicks
on links to other websites. Of such a link it sends only the hostname, and for GitHub also the owner and the repository.

The script is less than 3 KB (compressed), and a normal visit sends two small requests. It sets no cookies, and stores
nothing in the browser of a normal reader. It does nothing on `localhost` and `*.local` addresses, and in automated browsers.

| Attribute | What it does |
| :--- | :--- |
| `data-site` | The domain that you added under **Sites**. Required. |
| `data-auto="false"` | Does not count page views by itself. Call `pagePatrol.pageview()` in your code. |
| `data-outbound="false"` | Does not count clicks on links to other websites. |
| `data-missing` | Marks your 404 page. See [Missing pages](#missing-pages). |

## Single-page apps

The script counts a new path that your app opens with `history.pushState`, and the back button. It does not count
`replaceState`, or a change of only the query or the `#hash`. Call `pagePatrol.pageview()` for those.

> [!NOTE]
> Do you set your own [page IDs](#page-ids), and does your app change them some time after the path? Then use
> `data-auto="false"`, and call `pagePatrol.pageview()` when the new page is ready. Otherwise a view can count for the page
> before it.

## Button clicks

Give a name to each button or link that matters to you. Add the attribute `data-pagepatrol-click`:

```html
<button data-pagepatrol-click="Sign up">Create your account</button>
<a href="/guide.pdf" data-pagepatrol-click="Download guide">Get the guide</a>
```

The dashboard shows them under **Button clicks**: the clicks, how many visitors clicked, and their share of all
visitors. Use the same name on several pages to count them together. A name has at most 64 characters. Do not put personal
data in it.

A click on "Send" does not tell you that the form was sent. To count something else than a click, call this from your
code:

```js
window.pagePatrol?.click('Form sent');
```

A click counts only after the page view was counted. With `data-auto="false"`, call `pagePatrol.pageview()` first.

## Missing pages

Find broken links. On your 404 page, use this tag in place of the normal one:

```html
<script defer src="https://stats.example.com/script.js" data-site="example.com" data-missing></script>
```

The dashboard then lists the broken links that people use most: the missing address, and the page or website that
they came from, if the browser tells. These visits do not count as page views.

## Ignore your own visits

Open your website once with `?pagepatrol=ignore` at the end of the address:

```text
https://example.com/?pagepatrol=ignore
```

This browser is then not counted on this website: no page views, reading time, clicks, or likes. Your page still shows its
counters. To count the browser again, use `?pagepatrol=count`. Both links are also in the dashboard, under **Sites**, then
the gear button.

Do it in each browser that you use, and again after you clear the data of the website. If your website also opens with
`www.`, do it there too.

If your own code calls the [HTTP API](api.md), check `localStorage.getItem('pagepulse') === 'ignore'` first. The entry
keeps this older name.

## Campaigns

Add tags to the links that you share, for example in a newsletter:

```text
https://example.com/hello/?utm_source=newsletter&utm_medium=email&utm_campaign=december
```

The dashboard shows them on the page **Sources**, under **Campaigns**. PagePatrol reads `utm_source`,
`utm_medium`, `utm_campaign`, and `ref`.

A visit with `utm_source` or `ref` counts in the **Campaigns** channel when the browser names no page that it came
from. AI assistants such as `chatgpt.com` tag their links themselves, and count as **AI assistants**.

## Show views and likes

`window.pagePatrol` reads and changes the counters of a page.

```html
<p><span id="views"></span> views</p>
<button id="like">Like <span id="likes"></span></button>

<script>
  document.addEventListener('pagepatrol:pageview', (event) => {
    if (event.detail) {
      document.querySelector('#views').textContent = event.detail.views;
      document.querySelector('#likes').textContent = event.detail.likes;
    }
  });

  document.querySelector('#like').addEventListener('click', async () => {
    const result = await window.pagePatrol?.like();
    if (result) {
      document.querySelector('#likes').textContent = result.likes;
    }
  });
</script>
```

| Call | Result |
| :--- | :--- |
| `pagePatrol.last` | A promise with the latest page view: `{ ok, id, views, likes }` |
| `pagePatrol.pageview()` | Counts a page view. Same result as `last` |
| `pagePatrol.like(count, options)` | Adds 1 to 10 likes: `{ ok, views, likes }`. Options: `slug`, `keepalive` |
| `pagePatrol.click(name)` | Counts a click with this name. Gives no result. See [Button clicks](#button-clicks) |
| `pagePatrol.stats(slug)` | Reads the counters of this page or another one: `{ site, slug, views, likes }` |

These promises never fail. They give `null` when a request does not work, or where the script does nothing, such as
on `localhost`. When you ignore your own visits, you get the current numbers with `id: null`. One visitor can add up
to 10 likes per page and UTC day.

The event `pagepatrol:pageview` fires after each page view. Its `detail` is `{ slug, views, likes }`, or `null`.

## Page IDs

Counters belong to a page ID, also called slug. It comes from the address: `/blog/hello/` becomes `blog/hello`, and
`/` becomes `index`. You can choose it yourself, for example to keep the counts after you move a page:

```html
<meta name="pagepatrol:slug" content="hello">
```

A page ID is lowercase and at most 128 characters long. It keeps letters, digits, and
`/ _ - . ~ + @ ! $ & ' ( ) * ; =`. Commas and colons are removed, and percent-encoded characters lose their `%`.

## Coming from PagePulse

Change only the host name in your script tag. The old names still work: `cfAnalytics`, the event `cf-analytics:pageview`,
`data-pagepulse-click`, `?pagepulse=ignore`, and `<meta name="cf-analytics:slug">`.

To run both scripts on one page for a while, add `data-legacy="false"` to the tag of PagePatrol. Then `cfAnalytics` and
the old event stay with PagePulse, and your page keeps showing its counts.
