import { describe, expect, it } from 'vitest';
import { displayCellValue, gridCsvRows, matchesSearch } from './data-grid';

describe('analytics grid helpers', () => {
  it('finds every word in the texts of a row, and never in its numbers', () => {
    const row = ['Newsletter', 'Email campaign', 2026, null, 'Café'];
    expect(['', '  ', 'news', 'CAMPAIGN news ', 'cafe'].map((query) => matchesSearch(row, query))).toEqual(
      Array(5).fill(true),
    );
    expect(['newsltr', 'news social', '2026'].map((query) => matchesSearch(row, query))).toEqual(Array(3).fill(false));
  });

  it('exports the result order with raw counts and formatted report columns', () => {
    const rows = [
      { name: 'Search', views: 3245, change: 25 },
      { name: 'Direct', views: 0, change: undefined },
    ];
    expect(
      gridCsvRows(rows, [
        { id: 'views', label: 'Views', value: (row) => row.views },
        { id: 'name', label: 'Channel', value: (row) => row.name },
        {
          id: 'change',
          label: 'Change',
          value: (row) => row.change,
          format: (value) => (value == null ? '—' : `+${value}%`),
        },
      ]),
    ).toEqual([
      [3245, 'Search', '+25%'],
      [0, 'Direct', '—'],
    ]);
    expect(gridCsvRows([], [])).toEqual([]);
  });

  it('shows a dash for missing or untracked values', () => {
    expect(displayCellValue(null)).toBe('—');
    expect(displayCellValue(undefined)).toBe('—');
    expect(displayCellValue(Number.NaN)).toBe('—');
  });
});
