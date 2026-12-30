/** Made-up data for one small website, "Paper Boat". All demos on the home page use it, so their numbers agree. */

export const site = { name: 'Paper Boat', domain: 'example.com' };

export const number = (value: number) => value.toLocaleString('en-US');

// The visitors of each day from Oct 23 to Dec 21, 2026, which is today in the demo.
const daily = [
  201, 188, 226, 240, 236, 210, 166, 180, 232, 251, 255, 246, 214, 170, 182, 236, 252, 266, 250, 221, 172, 190, 238, 244,
  252, 300, 262, 184, 188, 240,
  // Nov 22
  236, 214, 262, 281, 270, 248, 190, 204, 270, 296, 302, 288, 251, 198, 212, 280,
  // Dec 8
  281, 296, 312, 338, 301, 238, 250,
  // Dec 15
  268, 291, 305, 622, 402, 214, 216,
];
// The week of the weekly report, Dec 14 to 20, has its own page views.
const reportViews = [371, 489, 513, 476, 1045, 420, 288];
const views = daily.map((visitors, at) => reportViews[at - 52] ?? Math.round(visitors * 1.6));
const likes = daily.map((visitors) => Math.round(visitors / 56));

const sum = (values: number[]) => values.reduce((total, value) => total + value, 0);

/** The total of `length` days up to the record `end`, the same total of the days before, and the change. */
function total(values: number[], end: number, length: number) {
  const now = sum(values.slice(end - length, end));
  const before = sum(values.slice(end - 2 * length, end - length));

  return { now, change: percent(now, before) };
}

const percent = (now: number, before: number) => Math.round((now / before - 1) * 100);
const arrow = (change: number) => `${change > 0 ? '↗' : '↘'}${Math.abs(change)}%`;

/** The share of each page in the page views and in the visitors of a week. */
const pageShares = [
  ['/', 0.38, 0.5194],
  ['/blog/hello', 0.28, 0.3934],
  ['/docs', 0.15, 0.1156],
  ['/pricing', 0.125, 0.1665],
  ['/signup', 0.048, 0.0617],
] as const;
const sourceShares = [
  ['Search', 0.318],
  ['Social', 0.259],
  ['Direct', 0.231],
  ['AI assistants', 0.104],
  ['Other websites', 0.088],
] as const;

function period(id: string, range: string, dates: string[], bounce: [string, string], time: [string, string]) {
  const length = id === '7d' ? 7 : 30;
  const days = daily.slice(-length);
  const visitors = total(daily, daily.length, length);
  const seen = total(views, daily.length, length);
  const liked = total(likes, daily.length, length);
  const perVisitor = seen.now / visitors.now;
  const perVisitorChange = percent((100 + seen.change) / 100, (100 + visitors.change) / 100);
  const busiest = daily.indexOf(Math.max(...days), daily.length - length);
  const date = new Date(Date.UTC(2026, 9, 23 + busiest));
  const format: Intl.DateTimeFormatOptions = id === '7d' ? { weekday: 'short' } : { month: 'short' };
  const share = (of: number, part: number) => Math.round(of * part);

  return {
    id,
    range,
    days,
    before: daily.slice(-2 * length, -length),
    dates,
    peak: `${daily[busiest]} · ${date.toLocaleDateString('en-US', { ...format, timeZone: 'UTC' })} ${date.getUTCDate()}`,
    stats: [
      ['Visitors', number(visitors.now), arrow(visitors.change), visitors.change > 0],
      ['Page views', number(seen.now), arrow(seen.change), seen.change > 0],
      ['Views per visitor', perVisitor.toFixed(1), arrow(perVisitorChange), perVisitorChange > 0],
      ['Bounce rate', bounce[0], bounce[1], true],
      ['Time on page', time[0], time[1], true],
      ['Likes', number(liked.now), arrow(liked.change), liked.change > 0],
    ] as const,
    sources: sourceShares.map(([name, part]) => [name, share(seen.now, part)] as const),
    pages: pageShares.map(([path, part]) => [path, share(seen.now, part)] as const),
    buttons: [
      ['Start free trial', share(visitors.now, 0.0414), share(visitors.now, 0.035)],
      ['Subscribe', share(visitors.now, 0.019), share(visitors.now, 0.0177)],
      ['Copy the pattern', share(visitors.now, 0.0125), share(visitors.now, 0.0112)],
    ] as const,
    missing: [
      ['/pricing-old', 'news.example.org', share(visitors.now, 0.0099)],
      ['/blog/helo', 'Unknown', share(visitors.now, 0.0026)],
    ] as const,
  };
}

export const periods = [
  period(
    '7d',
    'Dec 15–21, 2026',
    ['Tue 15', 'Wed 16', 'Thu 17', 'Fri 18', 'Sat 19', 'Sun 20', 'Mon 21'],
    ['58%', '↘3 pts'],
    ['1m 12s', '↗9%'],
  ),
  period(
    '30d',
    'Nov 22 – Dec 21, 2026',
    ['Nov 22', 'Nov 29', 'Dec 6', 'Dec 13', 'Dec 21'],
    ['61%', '↘2 pts'],
    ['1m 5s', '↗4%'],
  ),
];

// The weekly report comes on Monday, so it ends the day before today.
const lastWeek = daily.length - 1;
const weekViews = total(views, lastWeek, 7);

export const report = {
  range: 'Dec 14 – Dec 20',
  views: weekViews,
  visitors: total(daily, lastWeek, 7),
  likes: total(likes, lastWeek, 7),
  days: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'].map((day, at) => [day, reportViews[at]] as const),
  pages: ['Home page', '/blog/hello', '/docs'].map(
    (name, at) => [name, Math.round(weekViews.now * pageShares[at][1])] as const,
  ),
  sources: [
    ['Google', Math.round(weekViews.now * 0.28)],
    ['Hacker News', Math.round(weekViews.now * 0.192)],
    ['ChatGPT', Math.round(weekViews.now * 0.073)],
  ] as const,
};

export const issues = [
  {
    id: 31,
    type: 'TypeError',
    level: 'Error',
    message: "Cannot read properties of undefined (reading 'email')",
    events: 14,
    visits: 9,
    first: '3h ago',
    last: '12m ago',
    seen: ['Dec 21, 11:44', 'Dec 21, 14:32'],
    event: 'Dec 21, 2026, 14:32',
    regressed: false,
    built: [
      'at n (https://example.com/assets/index-4f9a1c.js:1:48211)',
      'at HTMLButtonElement.o (https://example.com/assets/index-4f9a1c.js:1:9377)',
    ],
    original: [
      ['at n (', 'src/pages/Signup.vue:48:27', ') [submit]'],
      ['at HTMLButtonElement.o (', 'src/components/Button.vue:17:5', ') [onClick]'],
    ],
    steps: [
      ['Navigation', '/signup', '-8.1 s'],
      ['Click', 'button', '-1.2 s'],
      ['Fetch', 'POST /api/signup · 500', '-300 ms'],
    ],
  },
  {
    id: 27,
    type: 'ApiError',
    level: 'Error',
    message: 'Payment service answered 502',
    events: 6,
    visits: 6,
    first: '9d ago',
    last: '5h ago',
    seen: ['Dec 12, 16:05', 'Dec 21, 09:41'],
    event: 'Dec 21, 2026, 09:41',
    regressed: true,
    built: ['at r (https://example.com/assets/index-4f9a1c.js:1:30544)'],
    original: [['at r (', 'src/lib/pay.ts:22:11', ') [charge]']],
    steps: [
      ['Navigation', '/checkout', '-12.4 s'],
      ['Click', 'button', '-2.0 s'],
      ['Fetch', 'POST /api/pay · 502', '-40 ms'],
    ],
  },
  {
    id: 19,
    type: 'RangeError',
    level: 'Warning',
    message: 'Invalid time value',
    events: 2,
    visits: 2,
    first: '4d ago',
    last: '1d ago',
    seen: ['Dec 17, 08:12', 'Dec 20, 18:30'],
    event: 'Dec 20, 2026, 18:30',
    regressed: false,
    built: ['at i (https://example.com/assets/index-4f9a1c.js:1:12089)'],
    original: [['at i (', 'src/lib/dates.ts:9:18', ') [formatDay]']],
    steps: [['Navigation', '/account', '-3.2 s']],
  },
];

/** A line through the values, scaled to the box. */
export function line(values: number[], width: number, height: number, max: number): string {
  const step = width / (values.length - 1);
  return values.map((value, at) => `${at ? 'L' : 'M'}${(at * step).toFixed(1)} ${(height - (value / max) * height).toFixed(1)}`).join('');
}

/** Made-up visitors of the first screen: a city with its country, a website that they come from, and a page. */
export const places = [
  ['Tokyo', 'jp'], ['Osaka', 'jp'], ['Bandung', 'id'], ['Jakarta', 'id'], ['Berlin', 'de'], ['Lagos', 'ng'],
  ['São Paulo', 'br'], ['Toronto', 'ca'], ['Seoul', 'kr'], ['Mumbai', 'in'], ['Oslo', 'no'], ['Nairobi', 'ke'],
  ['Chicago', 'us'], ['Austin', 'us'], ['London', 'gb'], ['Paris', 'fr'], ['Madrid', 'es'], ['Utrecht', 'nl'],
  ['Sydney', 'au'], ['Mexico City', 'mx'], ['Kraków', 'pl'], ['Malmö', 'se'], ['Cape Town', 'za'], ['Hanoi', 'vn'],
  ['Istanbul', 'tr'], ['Rosario', 'ar'], ['Cairo', 'eg'], ['Porto', 'pt'], ['Bangkok', 'th'],
];
export const origins = [
  'from Google', 'from Google', 'direct', 'from Hacker News', 'from ChatGPT', 'from Reddit', 'from GitHub', 'from Claude',
  'from DuckDuckGo', 'from a newsletter', 'from YouTube',
];
export const visitedPages = ['/', '/', '/pricing', '/blog/hello', '/docs', '/signup', '/about'];

/** The one time that the website was down in the last days, for the email and the assistant. There is a check each minute. */
const down = 17;
export const outage = {
  from: '02:14',
  day: '21 Dec',
  minutes: down,
  reason: 'Answered with error 503',
  // Rounded down, as in the dashboard.
  week: `${(Math.floor((1 - down / (7 * 24 * 60)) * 10_000) / 100).toFixed(2)}%`,
};

/** The websites of the street, with the visitors of today, the time of an answer, and the error that Patch finds there. */
export const websites = [
  { domain: 'example.com', visitors: 216, answer: 178, error: 'ChunkLoadError', file: 'src/main.ts:12' },
  { domain: 'shop.example.com', visitors: 142, answer: 243, error: 'RangeError', file: 'src/lib/price.ts:9' },
  { domain: 'app.example.com', visitors: 88, answer: 131, error: 'TypeError', file: 'src/pages/Signup.vue:48' },
  { domain: 'blog.example.com', visitors: 164, answer: 96, error: 'SyntaxError', file: 'src/lib/post.ts:31' },
  { domain: 'docs.example.com', visitors: 57, answer: 112, error: 'ReferenceError', file: 'src/pages/Search.vue:22' },
];
