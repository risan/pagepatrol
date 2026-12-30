<script setup lang="ts">
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import { ExternalLinkIcon, GlobeIcon } from '@lucide/vue';
import Github from '@iconify-icons/logos/github-icon';
import Gitlab from '@iconify-icons/logos/gitlab';
import Npm from '@iconify-icons/logos/npm-icon';
import Youtube from '@iconify-icons/logos/youtube-icon';
import Google from '@iconify-icons/logos/google-icon';
import Linkedin from '@iconify-icons/logos/linkedin-icon';
import StackOverflow from '@iconify-icons/logos/stackoverflow-icon';
import { brandImage } from '../brand-image';
import { formatNumber } from '../format';
import type { Breakdown } from '../shared/types';
import ReaderCard from './ReaderCard.vue';
import Tip from '../components/Tip.vue';
import type { GridColumn } from '../components/data-grid';

defineProps<{ data: Breakdown }>();
const route = useRoute();
const tagged = computed(() => Boolean(route.query.utm_source || route.query.utm_medium || route.query.utm_campaign));
const icons = new Map([
  ['github.com', brandImage(Github)],
  ['gitlab.com', brandImage(Gitlab)],
  ['npmjs.com', brandImage(Npm)],
  ['youtube.com', brandImage(Youtube)],
  ['youtu.be', brandImage(Youtube)],
  ['google.com', brandImage(Google)],
  ['linkedin.com', brandImage(Linkedin)],
  ['stackoverflow.com', brandImage(StackOverflow)],
]);

const outboundColumns: GridColumn<Breakdown['outbound'][number]>[] = [
  { id: 'destination', label: 'Destination', value: (row) => row.destination, width: '1fr' },
  { id: 'slug', label: 'From page (slug)', value: (row) => row.slug, width: '1fr' },
  { id: 'clicks', label: 'Clicks', value: (row) => row.clicks, align: 'end', width: '6rem' },
];
</script>

<template>
  <ReaderCard
    id="outbound-links"
    :unavailable="tagged"
    title="Outbound links"
    :icon="ExternalLinkIcon"
    :headline="tagged ? '—' : formatNumber(data.reader_totals.clicks)"
    :caption="data.reader_totals.clicks === 1 ? 'external click' : 'external clicks'"
    help="External link clicks by destination and originating page slug. GitHub project links include the owner and repository. Other links show the hostname."
    :rows="data.outbound"
    :columns="outboundColumns"
    sort="clicks"
    :period="data.period"
    :empty="
      tagged
        ? 'Outbound clicks have no campaign tags. Clear UTM filters to see clicks.'
        : 'No external link clicks recorded in this period.'
    "
  >
    <template #head>
      <div class="line pair headings">
        <span>Destination<span class="small-only"> · From page</span></span
        ><span></span><span>From page</span><span>Clicks</span>
      </div>
    </template>
    <template #default="{ row }">
      <div class="line pair">
        <div class="destination">
          <img
            v-if="icons.has(row.destination.split('/')[0])"
            :src="icons.get(row.destination.split('/')[0])"
            width="15"
            height="15"
            alt=""
          />
          <GlobeIcon v-else :size="15" aria-hidden="true" />
          <Tip :text="row.destination"><span class="path">{{ row.destination }}</span></Tip>
        </div>
        <span />
        <Tip :text="row.slug"><span class="path">{{ row.slug }}</span></Tip>
        <strong>{{ formatNumber(row.clicks) }}</strong>
        <div class="track"><div :style="{ width: `${(row.clicks / data.outbound[0].clicks) * 100}%` }" /></div>
      </div>
    </template>
  </ReaderCard>
</template>

<style scoped src="./reader-lines.css"></style>
