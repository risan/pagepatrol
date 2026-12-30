<script setup lang="ts">
import { computed, ref } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import { ArrowLeftIcon, MessageSquareTextIcon, ShieldCheckIcon, SparklesIcon, WrenchIcon } from '@lucide/vue';
import CopyButton from '../components/CopyButton.vue';
import CopyExample from '../components/CopyExample.vue';
import TabList from '../components/TabList.vue';
import { publicUrl } from '../workspace';
import { assistantSetup, assistantTabs, prompts, toolGroups } from './assistants';

const route = useRoute();
const assistant = ref(assistantTabs[0].key);
const setup = computed(() => assistantSetup(assistant.value, `${publicUrl.value}/mcp`));
</script>

<template>
  <nav class="crumbs" aria-label="Breadcrumb">
    <RouterLink :to="{ name: 'sites', query: route.query }"
      ><ArrowLeftIcon :size="15" aria-hidden="true" />Sites</RouterLink
    >
  </nav>
  <div v-if="!publicUrl" class="message-panel">
    <SparklesIcon class="section-title-icon icon-22" aria-hidden="true" />
    <h1 class="message-title">AI assistants cannot connect yet</h1>
    <p class="message-copy">
      Set <code>PAGEPATROL_PUBLIC_URL</code> to the public address of this server, such as https://stats.example.com,
      and restart PagePatrol.
    </p>
  </div>
  <div v-else class="assistants">
    <div class="dashboard-stack">
      <section class="panel" aria-labelledby="connect-title">
        <h1 id="connect-title" class="section-title"><SparklesIcon aria-hidden="true" />Connect an AI assistant</h1>
        <p class="intro">Ask your assistant about your visitors and errors, in your own words.</p>
        <TabList
          id="assistant"
          v-model="assistant"
          panel="assistant-steps"
          label="Your assistant"
          :tabs="assistantTabs"
        />
        <div id="assistant-steps" class="steps" role="tabpanel" :aria-labelledby="`assistant-${assistant}`">
          <CopyExample :key="assistant" :title="setup.title" :code="setup.code" />
          <ol>
            <li v-for="step in setup.steps" :key="step">{{ step }}</li>
            <li>Log in with the password of this dashboard when the browser opens, and allow the connection.</li>
            <li>Start a new chat and ask: “Which sites are in PagePatrol?”</li>
          </ol>
        </div>
      </section>
      <section class="panel" aria-labelledby="prompts-title">
        <h2 id="prompts-title" class="section-title"><MessageSquareTextIcon aria-hidden="true" />Questions to try</h2>
        <ul class="prompts">
          <li v-for="prompt in prompts" :key="prompt">
            <span>{{ prompt }}</span>
            <CopyButton :text="prompt" what="question" />
          </li>
        </ul>
      </section>
    </div>
    <section class="panel" aria-labelledby="tools-title">
      <h2 id="tools-title" class="section-title"><WrenchIcon aria-hidden="true" />What an assistant can do</h2>
      <template v-for="group in toolGroups" :key="group.title">
        <h3>{{ group.title }}</h3>
        <dl>
          <div v-for="[name, text] in group.tools" :key="name">
            <dt>{{ name }}</dt>
            <dd>{{ text }}</dd>
          </div>
        </dl>
      </template>
      <p class="trust">
        <ShieldCheckIcon :size="16" aria-hidden="true" />
        Connect only assistants that you trust. Error texts come from outside, so let your assistant ask you before it
        changes something.
      </p>
    </section>
  </div>
</template>

<style scoped>
.crumbs {
  margin-bottom: 12px;
  color: var(--muted);
  font-size: 13px;
}
.crumbs a {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-weight: 600;
  text-decoration: none;
}
.crumbs a:hover {
  color: var(--accent);
}
.assistants {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-items: start;
  gap: 12px;
}
.dashboard-stack {
  grid-template-columns: minmax(0, 1fr);
}
.intro {
  margin: 6px 0 12px;
  color: var(--muted);
  font-size: 13px;
}
.steps {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 12px;
  margin-top: 14px;
}
.steps ol {
  display: grid;
  gap: 6px;
  padding-left: 20px;
  list-style: decimal;
  font-size: 13px;
}
.prompts {
  margin-top: 6px;
  font-size: 13px;
}
.prompts li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 9px 0;
  border-bottom: 1px solid var(--line);
}
.prompts li:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}
h3 {
  margin: 14px 0 0;
  padding-bottom: 5px;
  border-bottom: 1px solid var(--line);
  color: var(--muted);
  font-size: 12px;
  font-weight: 650;
}
dl > div {
  display: grid;
  grid-template-columns: 11rem minmax(0, 1fr);
  gap: 2px 12px;
  padding: 6px 0;
  border-bottom: 1px solid var(--line);
  font-size: 12px;
}
dt {
  font-family: var(--mono);
  font-weight: 600;
}
dd {
  color: var(--muted);
}
.trust {
  display: flex;
  gap: 9px;
  margin-top: 14px;
  color: var(--muted);
  font-size: 12px;
}
.trust svg {
  flex: none;
  margin-top: 1px;
  color: var(--accent);
}
@media (min-width: 1180px) {
  .assistants {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (max-width: 480px) {
  dl > div {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
