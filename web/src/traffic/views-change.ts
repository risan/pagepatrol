import type { Breakdown } from '../shared/types';
import { countOf, formatNumber } from '../format';
import type { GridColumn } from '../components/data-grid';

interface ComparedViews {
  views: number;
  previous_views: number;
}

/** The change in views since the period before, for a row of the report. */
export function viewsChangeColumn(report: () => Breakdown): GridColumn<ComparedViews> {
  function changeValue(row: ComparedViews): number | null {
    const { period, previous } = report();
    if (period === 'all' || previous.views === 0) {
      return null;
    }

    if (row.previous_views === 0) {
      return row.views > 0 ? Number.POSITIVE_INFINITY : null;
    }

    // Rounded here, so that the sign and the color are those of the number that is shown.
    return Math.round(((row.views - row.previous_views) / row.previous_views) * 100);
  }

  return {
    id: 'change',
    label: 'Change',
    value: changeValue,
    format: formatChange,
    changeHint: (row) => {
      if (changeValue(row) === null) {
        return undefined;
      }

      return `${formatNumber(row.previous_views)} → ${countOf(row.views, 'view')}`;
    },
    searchValue: (row) => (changeValue(row) === Number.POSITIVE_INFINITY ? 'New' : ''),
    align: 'end',
    width: '5rem',
  };
}

function formatChange(change: unknown): string {
  if (change === Number.POSITIVE_INFINITY) {
    return 'New';
  }

  if (typeof change !== 'number') {
    return '—';
  }

  return `${change > 0 ? '+' : ''}${change}%`;
}
