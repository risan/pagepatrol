import { onScopeDispose, ref, shallowRef, watch } from 'vue';
import { api, errorText } from './api';
import { createRequestSequence } from './dashboard-data';

/** The last answers, so that a page that is opened again is complete at once, and Back finds the old place. */
const answers = new Map<string, unknown>();
const KEPT_ANSWERS = 10;

function keep(url: string, answer: unknown): void {
  answers.delete(url);
  answers.set(url, answer);

  if (answers.size > KEPT_ANSWERS) {
    answers.delete(answers.keys().next().value!);
  }
}

const STALE_MS = 5 * 60 * 1000;

/** New numbers that nobody asked for can change or close a dialog. */
export const dialogIsOpen = () => document.querySelector('dialog[open]') !== null;

/** Calls `refresh` when the tab is shown again with numbers that are older than five minutes. */
export function refreshWhenStale(loadedAt: () => number | null, refresh: () => void): void {
  function check(): void {
    const time = loadedAt();
    const stale = time !== null && Date.now() - time > STALE_MS;

    if (stale && document.visibilityState === 'visible' && !dialogIsOpen()) {
      refresh();
    }
  }

  document.addEventListener('visibilitychange', check);
  onScopeDispose(() => document.removeEventListener('visibilitychange', check));
}

/** For the end of a login. */
export function forgetAnswers(): void {
  answers.clear();
}

/**
 * Reads an address of the API now, and again when the address changes. Without an address it reads nothing.
 * The answer to another address goes away at once, because a change could reach the wrong thing. A refresh keeps it,
 * and the kept answer to the same address shows until the new one is there.
 */
export function useResource<T>(url: () => string | null) {
  const data = shallowRef<T | null>(null);
  const error = ref('');
  const loading = ref(false);
  /** Whether `data` is a kept answer that the server did not confirm yet. Nobody should act on it. */
  const kept = ref(false);
  const requests = createRequestSequence();
  let shown: string | null = null;
  let loadedAt: number | null = null;
  let disposed = false;
  let reading = new AbortController();

  /** A quiet read changes nothing on the page until a new answer is there. */
  async function read(quiet: boolean): Promise<void> {
    if (disposed) {
      return;
    }

    const request = requests.begin();
    const target = url();
    // The server makes one report at a time, so it must stop with one that nobody waits for.
    reading.abort();
    reading = new AbortController();

    if (!quiet) {
      error.value = '';
      loading.value = target !== null;
    }

    if (target !== shown) {
      data.value = (answers.get(target ?? '') as T | undefined) ?? null;
      kept.value = data.value !== null;
      shown = target;
      loadedAt = null;
    }

    if (target === null) {
      return;
    }

    try {
      const answer = await api<T>(target, { signal: reading.signal });

      if (requests.isCurrent(request) && !(quiet && dialogIsOpen())) {
        kept.value = false;
        data.value = answer;
        error.value = '';
        loadedAt = Date.now();
        keep(target, answer);
      }
    } catch (cause) {
      if (requests.isCurrent(request) && !quiet) {
        error.value = errorText(cause);
      }
    } finally {
      if (requests.isCurrent(request)) {
        loading.value = false;
      }
    }
  }

  /** Shows a change that the server confirmed. An answer that is still on its way was made before it. */
  function change(value: T): void {
    // After a log out, nothing may bring the answers back.
    if (disposed) {
      return;
    }

    requests.invalidate();
    loading.value = false;
    data.value = value;
    keep(shown!, value);
  }

  /** After what it shows is deleted. */
  function forget(): void {
    requests.invalidate();
    answers.delete(shown!);
  }

  const refresh = () => read(false);

  watch(url, refresh, { immediate: true });
  onScopeDispose(() => {
    disposed = true;
    requests.invalidate();
    reading.abort();
  });
  refreshWhenStale(
    () => (loading.value ? null : loadedAt),
    () => void read(true),
  );

  return { data, error, loading, kept, refresh, change, forget };
}
