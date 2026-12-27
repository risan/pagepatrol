<script setup lang="ts">
import { computed, defineAsyncComponent, ref } from 'vue';
import {
  BotIcon,
  CircleDotIcon,
  CodeXmlIcon,
  CompassIcon,
  FootprintsIcon,
  InfoIcon,
  MousePointerClickIcon,
  NetworkIcon,
  TerminalIcon,
  WrapTextIcon,
} from '@lucide/vue';
import CopyButton from '../components/CopyButton.vue';
import { capitalize, formatTime } from '../format';
import type { Sample } from './types';

const SourceMaps = defineAsyncComponent(() => import('./SourceMaps.vue'));

const props = defineProps<{ sample: Sample; projectId: number }>();
const stack = typeof props.sample.data?.stack === 'string' ? props.sample.data.stack : '';
const trace = ref(stack);
const wrapped = ref(true);

const lines = computed(() =>
  trace.value.split('\n').map((text) => {
    // Finds the file and its line, to show them stronger.
    const match = /([^\s()/:]{1,256}:\d{1,16}:\d{1,16})(\)?.*)$/.exec(text);

    return match ? { text: text.slice(0, match.index), location: match[1], rest: match[2] } : { text };
  }),
);

const stepIcons = new Map([
  ['navigation', CompassIcon],
  ['click', MousePointerClickIcon],
  ['fetch', NetworkIcon],
  ['console', TerminalIcon],
]);

const names = {
  browser: 'Browser',
  os: 'System',
  device: 'Device',
  viewport: 'Window',
  screen: 'Screen',
} as const;
const visitor = computed(() =>
  Object.entries(names).flatMap(([key, name]) => {
    const value = props.sample.context?.[key as keyof typeof names];

    return value ? [{ name, value }] : [];
  }),
);
const details = computed(() =>
  Object.entries(props.sample.data ?? {})
    .filter(([key]) => !['stack', 'breadcrumbs', 'display'].includes(key))
    .map(([key, value]) => ({ key, text: typeof value === 'string' ? value : JSON.stringify(value, null, 2) })),
);

function offset(time: number): string {
  const seconds = (time - props.sample.ts) / 1000;

  if (Math.abs(seconds) < 1) {
    return `${Math.round(seconds * 1000)} ms`;
  }

  return `${seconds > 0 ? '+' : ''}${seconds.toFixed(1)} s`;
}
</script>

<template>
  <p class="facts">
    <span>{{ formatTime(sample.ts) }}</span>
    <span>{{ sample.environment || 'No environment' }}</span>
    <span>
      <template v-if="sample.release">Release <code>{{ sample.release }}</code></template>
      <template v-else>No release</template>
    </span>
    <span v-if="sample.context?.bot" class="bot"
      ><BotIcon :size="14" aria-hidden="true" />Likely bot: {{ sample.context.bot }}</span
    >
  </p>

  <section class="panel" aria-labelledby="stack-title">
    <header class="chart-heading">
      <h2 id="stack-title" class="section-title"><CodeXmlIcon aria-hidden="true" />Stack trace</h2>
      <div v-if="stack" class="flex gap-1.5">
        <button class="btn wrap" type="button" :aria-pressed="wrapped" @click="wrapped = !wrapped">
          <WrapTextIcon :size="14" aria-hidden="true" />Wrap
        </button>
        <CopyButton :text="trace" what="stack trace" />
      </div>
    </header>
    <template v-if="stack">
      <div class="stack" :class="{ wrapped }" tabindex="0" role="region" aria-label="Stack trace">
        <div
          v-for="(line, index) in lines"
          :key="index"
          class="line"
          :class="{ title: index === 0 || line.text.startsWith('Caused by: ') }"
        >
          <span class="number" aria-hidden="true">{{ index + 1 }}</span>
          <code>{{ line.text }}<span class="location">{{ line.location }}</span>{{ line.rest }}</code>
        </div>
      </div>
      <SourceMaps
        v-if="sample.release && lines.some(({ location }) => location)"
        :project-id="projectId"
        :release="sample.release"
        :stack="stack"
        @trace="trace = $event"
      />
      <p v-else-if="!sample.release" class="hint">Source maps need a release name in the error client.</p>
    </template>
    <p v-else class="hint">This event came without a stack trace.</p>
  </section>

  <section v-if="sample.breadcrumbs?.length" class="panel" aria-labelledby="steps-title">
    <header class="chart-heading">
      <h2 id="steps-title" class="section-title"><FootprintsIcon aria-hidden="true" />What happened before</h2>
      <span class="muted text-xs">Time from the event</span>
    </header>
    <ol class="steps">
      <li v-for="(step, index) in sample.breadcrumbs" :key="index">
        <component :is="stepIcons.get(step.category) ?? CircleDotIcon" :size="15" aria-hidden="true" />
        <span class="category">{{ capitalize(step.category) }}</span>
        <code>{{ step.message }}</code>
        <span class="offset tabular-nums" :title="formatTime(step.ts)">{{ offset(step.ts) }}</span>
      </li>
    </ol>
  </section>

  <section class="panel" aria-labelledby="context-title">
    <h2 id="context-title" class="section-title"><InfoIcon aria-hidden="true" />Event details</h2>
    <dl v-if="visitor.length" class="visitor">
      <div v-for="{ name, value } in visitor" :key="name">
        <dt>{{ name }}</dt>
        <dd>{{ value }}</dd>
      </div>
    </dl>
    <dl v-if="details.length" class="details">
      <div v-for="{ key, text } in details" :key="key">
        <dt>{{ key }}</dt>
        <dd>{{ text }}</dd>
      </div>
    </dl>
    <p v-if="!visitor.length && !details.length" class="hint">This event came without other details.</p>
  </section>
</template>

<style scoped>
.facts {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  color: var(--muted);
  font-size: 12px;
  overflow-wrap: anywhere;
}
.bot {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--ink);
  font-weight: 600;
}
.wrap {
  min-height: 30px;
  padding: 4px 9px;
}
.wrap[aria-pressed='true'] {
  border-color: var(--accent);
  background: var(--accent-wash);
  color: var(--accent-dark);
}
.stack {
  max-height: 32rem;
  margin-top: 10px;
  padding: 8px 0;
  overflow: auto;
  border: 1px solid #dbe3ec;
  border-radius: 8px;
  background: #f8fafc;
  font-family: var(--mono);
  font-size: 12px;
  line-height: 1.6;
}
.line {
  display: flex;
  gap: 12px;
  width: max-content;
  min-width: 100%;
  padding: 1px 12px 1px 0;
}
.line:hover {
  background: #eef2f7;
}
.line code {
  white-space: pre;
}
.wrapped .line {
  width: auto;
}
.wrapped .line code {
  min-width: 0;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
.line.title {
  color: #a92424;
  font-weight: 600;
}
.number {
  flex: none;
  width: 34px;
  color: var(--subtle);
  text-align: right;
  user-select: none;
}
.location {
  color: var(--accent-dark);
  font-weight: 600;
}
.hint {
  margin-top: 10px;
  color: var(--muted);
  font-size: 12px;
}
.steps {
  margin-top: 6px;
  font-size: 12px;
}
.steps li {
  display: grid;
  grid-template-columns: auto 5.5rem minmax(0, 1fr) auto;
  align-items: baseline;
  gap: 8px;
  padding: 6px 0;
  border-bottom: 1px solid var(--line);
}
.steps li:last-child {
  border-bottom: 0;
}
.steps svg {
  align-self: center;
  color: var(--muted);
}
.steps code {
  overflow-wrap: anywhere;
}
.category {
  overflow: hidden;
  font-weight: 600;
  text-overflow: ellipsis;
}
.offset {
  color: var(--muted);
  white-space: nowrap;
}
.visitor {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(8.5rem, 1fr));
  gap: 10px 16px;
  margin-top: 12px;
}
.visitor dt,
.details dt {
  color: var(--muted);
  font-size: 12px;
}
.visitor dd {
  font-weight: 600;
  overflow-wrap: anywhere;
}
.details {
  margin-top: 12px;
}
.details > div {
  display: grid;
  grid-template-columns: 8rem minmax(0, 1fr);
  gap: 4px 12px;
  padding: 7px 0;
  border-top: 1px solid var(--line);
}
.details dt {
  overflow-wrap: anywhere;
}
.details dd {
  font-family: var(--mono);
  font-size: 12px;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
@media (max-width: 560px) {
  .steps li {
    grid-template-columns: auto minmax(0, 1fr) auto;
  }
  .steps code {
    grid-row: 2;
    grid-column: 2 / -1;
  }
  .details > div {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
