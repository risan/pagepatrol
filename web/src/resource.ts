import { onScopeDispose, ref, shallowRef, watch } from 'vue';
import { api, errorText } from './api';
import { createRequestSequence } from './dashboard-data';

/** Reads an address of the API now, and again when the address changes. Without an address it reads nothing. */
export function useResource<T>(url: () => string | null) {
  const data = shallowRef<T | null>(null);
  const error = ref('');
  const loading = ref(false);
  const requests = createRequestSequence();
  let shown: string | null = null;

  async function refresh(): Promise<void> {
    const request = requests.begin();
    const target = url();
    error.value = '';
    loading.value = target !== null;

    if (target === null) {
      data.value = null;
      return;
    }

    try {
      const answer = await api<T>(target);

      if (requests.isCurrent(request)) {
        data.value = answer;
        shown = target;
      }
    } catch (cause) {
      if (requests.isCurrent(request)) {
        error.value = errorText(cause);

        // The answer to another question would be wrong here, but a failed refresh can keep the one it has.
        if (shown !== target) {
          data.value = null;
        }
      }
    } finally {
      if (requests.isCurrent(request)) {
        loading.value = false;
      }
    }
  }

  watch(url, refresh, { immediate: true });
  onScopeDispose(requests.invalidate);

  return { data, error, loading, refresh };
}
