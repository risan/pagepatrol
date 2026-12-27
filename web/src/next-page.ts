import type { LocationQueryValue } from 'vue-router';

/** The page that the login opens. Only one of the dashboard, because anybody can write a link to the login. */
export function nextPage(next: LocationQueryValue | LocationQueryValue[]): string {
  return typeof next === 'string' && /^\/dashboard(?:[/?#]|$)/.test(next) ? next : '/dashboard';
}
