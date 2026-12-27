/** Made-up data for one small website, "Paper Boat". All demos on the home page use it, so their numbers agree. */

export const site = { name: 'Paper Boat', domain: 'example.com' };

/** The pages that the patrol walks past, with the last 7 days. */
export const stops = [
  { path: '/', kind: 'home', visitors: 1204, trend: [42, 46, 48, 100, 62, 33, 35] },
  { path: '/pricing', kind: 'plans', visitors: 386, trend: [38, 44, 40, 92, 68, 40, 42] },
  { path: '/signup', kind: 'form', visitors: 143, trend: [30, 36, 34, 90, 62, 44, 48], errors: 14 },
  { path: '/blog/hello', kind: 'post', visitors: 912, trend: [24, 28, 30, 100, 64, 30, 28] },
  { path: '/docs', kind: 'docs', visitors: 268, trend: [52, 58, 62, 80, 66, 40, 46] },
];

/** The stop of the broken page. */
export const broken = stops.findIndex(({ errors }) => errors);

export const periods = [
  {
    id: '7d',
    range: 'Dec 15–21, 2026',
    // The values of each day, and the same days of the period before.
    days: [268, 291, 305, 622, 402, 214, 216],
    before: [220, 239, 250, 510, 330, 175, 177],
    dates: ['Tue 15', 'Wed 16', 'Thu 17', 'Fri 18', 'Sat 19', 'Sun 20', 'Mon 21'],
    peak: '622 · Fri 18',
    stats: [
      ['Visitors', '2,318', '↗15%', true],
      ['Page views', '3,905', '↗15%', true],
      ['Views per visitor', '1.7', '↘1%', false],
      ['Bounce rate', '58%', '↘3 pts', true],
      ['Time on page', '1m 12s', '↗9%', true],
      ['Likes', '41', '↗24%', true],
    ] as const,
    sources: [
      ['Search', 1240],
      ['Social', 1011],
      ['Direct', 902],
      ['AI assistants', 405],
      ['Other websites', 347],
    ] as const,
    pages: [
      ['/', 1512],
      ['/blog/hello', 1103],
      ['/docs', 601],
      ['/pricing', 498],
      ['/signup', 191],
    ] as const,
    buttons: [
      ['Start free trial', 96, 81],
      ['Subscribe', 44, 41],
    ] as const,
    missing: [
      ['/pricing-old', 'news.example.org', 23],
      ['/blog/helo', 'Direct', 6],
    ] as const,
  },
  {
    id: '30d',
    range: 'Nov 22 – Dec 21, 2026',
    days: [
      236, 214, 262, 281, 270, 248, 190, 204, 270, 296, 302, 288, 251, 198, 212, 280, 301, 322, 298, 262, 204, 226,
      284, 291, 305, 622, 402, 214, 216, 285,
    ],
    before: [
      201, 188, 226, 240, 236, 210, 166, 180, 232, 251, 255, 246, 214, 170, 182, 236, 252, 266, 250, 221, 172, 190,
      238, 244, 252, 300, 262, 184, 188, 240,
    ],
    dates: ['Nov 22', 'Nov 29', 'Dec 6', 'Dec 13', 'Dec 21'],
    peak: '622 · Dec 17',
    stats: [
      ['Visitors', '8,734', '↗18%', true],
      ['Page views', '14,310', '↗17%', true],
      ['Views per visitor', '1.6', '↘1%', false],
      ['Bounce rate', '61%', '↘2 pts', true],
      ['Time on page', '1m 5s', '↗4%', true],
      ['Likes', '152', '↗11%', true],
    ] as const,
    sources: [
      ['Search', 4820],
      ['Social', 3400],
      ['Direct', 3260],
      ['AI assistants', 1540],
      ['Other websites', 1290],
    ] as const,
    pages: [
      ['/', 5480],
      ['/blog/hello', 4210],
      ['/docs', 2160],
      ['/pricing', 1790],
      ['/signup', 670],
    ] as const,
    buttons: [
      ['Start free trial', 337, 288],
      ['Subscribe', 151, 139],
    ] as const,
    missing: [
      ['/pricing-old', 'news.example.org', 81],
      ['/blog/helo', 'Direct', 19],
    ] as const,
  },
];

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
      ['Navigation', '/pricing', '-12.4 s'],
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
    steps: [['Navigation', '/blog/hello', '-3.2 s']],
  },
];

/** A line through the values, scaled to the box. */
export function line(values: number[], width: number, height: number, max: number): string {
  const step = width / (values.length - 1);
  return values.map((value, at) => `${at ? 'L' : 'M'}${(at * step).toFixed(1)} ${(height - (value / max) * height).toFixed(1)}`).join('');
}
