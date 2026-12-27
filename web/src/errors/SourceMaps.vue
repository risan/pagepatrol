<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue';
import { api, errorText } from '../api';
import { forgetMap, forgetRelease, readMap, storeMap } from './map-store';
import { checkMapAsset, frameAssets, MAX_MAP_BYTES, parseMap, publishedMaps, renderTrace, stackFrames } from './trace';
import type { Maps } from './trace';

const props = defineProps<{ projectId: number; release: string; stack: string }>();
const emit = defineEmits<{ trace: [text: string] }>();

const scope = { projectId: props.projectId, release: props.release };
const frames = stackFrames(props.stack);
const assets = frameAssets(frames);
const asset = ref(assets[0]);
const local = shallowRef<Maps>(new Map());
const published = shallowRef<Maps>(new Map());
const raw = ref(false);
const busy = ref(false);
const status = ref('Looking for source maps…');
const fileInput = ref<HTMLInputElement>();

const mapped = computed(() => {
  // The owner's own files have no limit. Published maps come from builds.
  const usesPublished = frames.some(
    ({ position }) => position && published.value.has(position.asset) && !local.value.has(position.asset),
  );

  return renderTrace(frames, new Map([...published.value, ...local.value]), usesPublished ? undefined : Infinity);
});
const isMapped = computed(() => mapped.value !== null && mapped.value !== props.stack);

watch(
  () => (raw.value ? props.stack : (mapped.value ?? props.stack)),
  (text) => emit('trace', text),
);

async function load(): Promise<void> {
  const signal = AbortSignal.timeout(5000);
  const lookup = publishedMaps(frames, async (path) => {
    const { map } = await api<{ map: string | null }>('/dashboard/api/errors/source-maps', {
      method: 'POST',
      json: { project_id: props.projectId, release: props.release, asset: path },
      signal,
    });

    return map;
  });
  const stored: Maps = new Map();
  let failed = false;

  for (const path of assets) {
    try {
      const text = await readMap(scope, path);

      if (text) {
        const trace = parseMap(text);
        checkMapAsset(trace, path);
        stored.set(path, trace);
      }
    } catch {
      failed = true;
    }
  }

  // The owner can choose a file while the maps still load, and that file is the newer one.
  local.value = new Map([...stored, ...local.value]);
  const remote = await lookup;
  published.value = remote.maps;

  if (failed || remote.failed) {
    status.value = 'Some source maps could not be read. Their frames keep the location in the built file.';
  } else if (isMapped.value) {
    status.value = 'The trace shows the original files.';
  } else {
    status.value = 'No source map for this release yet. Upload maps in your build, or choose a file here.';
  }
}

async function change(action: () => Promise<string>): Promise<void> {
  busy.value = true;

  try {
    status.value = await action();
  } catch (error) {
    status.value = errorText(error);
  } finally {
    busy.value = false;
  }
}

function chooseMap(): Promise<void> {
  return change(async () => {
    const file = fileInput.value?.files?.[0];
    const path = asset.value;

    if (!file) {
      return status.value;
    }

    // Cleared, so that the same file can be chosen again after it was corrected.
    try {
      if (file.size > MAX_MAP_BYTES) {
        throw new Error('Choose a source map smaller than 10 MB.');
      }

      const text = await file.text();
      const trace = parseMap(text);
      checkMapAsset(trace, path);
      await storeMap(scope, path, text);
      local.value = new Map([...local.value, [path, trace]]);
      raw.value = false;

      return `Saved in this browser for ${path}.`;
    } finally {
      fileInput.value!.value = '';
    }
  });
}

function forgetOne(): Promise<void> {
  return change(async () => {
    await forgetMap(scope, asset.value);
    const rest = new Map(local.value);
    rest.delete(asset.value);
    local.value = rest;

    return 'Removed the file from this browser.';
  });
}

function forgetAll(): Promise<void> {
  return change(async () => {
    await forgetRelease(scope);
    local.value = new Map();

    return `Removed all files of release ${props.release} from this browser.`;
  });
}

void load();
</script>

<template>
  <div class="maps">
    <p class="maps-status">
      <span role="status">{{
        mapped === null ? 'The trace is too long to show with source maps. This is the original one.' : status
      }}</span>
      <button v-if="isMapped" class="btn" type="button" :aria-pressed="raw" @click="raw = !raw">
        {{ raw ? 'Show original files' : 'Show built files' }}
      </button>
    </p>
    <details>
      <summary>Use a source map from this computer</summary>
      <p class="muted">The file stays in this browser, and comes before a map that your build uploaded.</p>
      <div class="maps-form">
        <label>
          Built file
          <select v-model="asset" :disabled="busy">
            <option v-for="path in assets" :key="path">{{ path }}</option>
          </select>
        </label>
        <label>
          Source map
          <input ref="fileInput" type="file" accept=".map,application/json" :disabled="busy" @change="chooseMap" />
        </label>
      </div>
      <div class="flex flex-wrap gap-2">
        <button class="btn" type="button" :disabled="busy || !local.has(asset)" @click="forgetOne">
          Remove this file
        </button>
        <button class="btn" type="button" :disabled="busy" @click="forgetAll">Remove all of this release</button>
      </div>
    </details>
  </div>
</template>

<style scoped>
.maps {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 8px;
  margin-top: 10px;
  font-size: 12px;
}
.maps-status {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  color: var(--muted);
}
.btn {
  flex: none;
  min-height: 30px;
  padding: 4px 9px;
}
summary {
  width: fit-content;
  color: var(--accent);
  font-weight: 600;
  cursor: pointer;
}
details[open] {
  display: grid;
  gap: 8px;
}
.maps-form {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
  gap: 10px;
  margin: 8px 0;
}
.maps-form label {
  display: grid;
  gap: 4px;
  min-width: 0;
  font-weight: 600;
}
.maps-form :is(select, input) {
  width: 100%;
  min-width: 0;
  min-height: 34px;
  padding: 5px 8px;
  border: 1px solid var(--line-strong);
  border-radius: 6px;
  background: var(--panel);
  font-weight: 400;
}
</style>
