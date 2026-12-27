import type { SourceGroup } from './types';

export const CHANNEL_LABELS: Record<SourceGroup, string> = {
  direct: 'Direct',
  internal: 'Internal',
  search: 'Search',
  social: 'Social',
  ai: 'AI assistants',
  campaign: 'Campaigns',
  other: 'Other websites',
};
