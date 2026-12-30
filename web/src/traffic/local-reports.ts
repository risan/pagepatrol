import { ref, shallowRef, onBeforeUnmount, onMounted } from 'vue';
import { dateRangeError } from '../shared/report-dates';

export interface Note {
  date: string;
  text: string;
}

export interface RecentPage {
  slug: string;
  path: string;
}

export function validPage(value: unknown): value is RecentPage {
  const page = value as RecentPage | null;
  return typeof page?.slug === 'string' && !!page.slug && typeof page.path === 'string' && page.path.includes('/');
}

export function validNote(value: unknown): value is Note {
  const note = value as Note | null;
  return (
    typeof note?.date === 'string' &&
    !dateRangeError({ from: note.date, to: note.date }, '9999-12-31') &&
    typeof note.text === 'string' &&
    !!note.text.trim() &&
    note.text.length <= 120
  );
}

export type SaveList<T> = (change: (current: T[]) => T[] | null) => Promise<boolean>;

export function useLocalList<T>(kind: 'notes' | 'recent', site: string, valid: (value: unknown) => value is T) {
  const key = 'pagepatrol:' + kind + ':v1:' + JSON.stringify([site]);
  const items = shallowRef<T[]>([]);
  const error = ref('');
  let snapshot: string | null | undefined;

  /** Drops what cannot be used, so that one bad entry does not block the list for good. */
  function stored(raw: string | null): T[] {
    let parsed: unknown;

    try {
      parsed = JSON.parse(raw ?? '[]');
    } catch {
      return [];
    }

    const entries = Array.isArray(parsed) ? parsed.filter(valid) : [];

    if (kind !== 'recent') {
      return entries;
    }

    // The history holds each page once, and at most eight of them.
    const slugs = entries.map((entry) => (entry as RecentPage).slug);
    return entries.filter((_, index) => slugs.indexOf(slugs[index]) === index).slice(0, 8);
  }

  function read() {
    const raw = localStorage.getItem(key);

    if (snapshot !== raw) {
      snapshot = raw;
      items.value = stored(raw);
    }

    return items.value;
  }

  function load() {
    try {
      read();
      error.value = '';
    } catch {
      snapshot = undefined;
      items.value = [];
      error.value = 'This list could not be read. Check browser storage.';
    }
  }

  async function save(change: Parameters<SaveList<T>>[0] | null) {
    try {
      const write = () => {
        const next = change ? change(read()) : [];
        if (!next) {
          return false;
        }

        const raw = next.length ? JSON.stringify(next) : null;
        if (raw === null) {
          localStorage.removeItem(key);
        } else {
          localStorage.setItem(key, raw);
        }

        snapshot = raw;
        items.value = next;
        error.value = '';
        return true;
      };

      // Storage events alone cannot serialize a read followed by a write in two tabs.
      // A page on plain http, such as one in a home network, has no locks.
      return await (navigator.locks ? navigator.locks.request(key, write) : write());
    } catch {
      error.value = 'Could not save in this browser. Check browser storage and try again.';
      return false;
    }
  }

  function sync(event: StorageEvent) {
    if (event.key === key || event.key === null) {
      load();
    }
  }

  load();
  onMounted(() => window.addEventListener('storage', sync));
  onBeforeUnmount(() => window.removeEventListener('storage', sync));
  return { items, error, save };
}
