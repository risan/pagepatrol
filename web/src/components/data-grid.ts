import type { RowData } from '@tanstack/vue-table';
import { formatNumber } from '../format';

export interface GridColumn<TData extends RowData> {
  id: string;
  label: string;
  /** For a first column that is not the name of the row. On a phone, only the other columns have a label. */
  labelOnPhone?: boolean;
  value: (row: TData) => string | number | null | undefined;
  changeHint?: (row: TData) => string | undefined;
  format?: (value: unknown) => string;
  searchValue?: (row: TData) => string;
  align?: 'start' | 'end';
  width?: string;
  sortable?: boolean;
}

export interface GridSort {
  id: string;
  desc: boolean;
}

export interface GridRemote {
  total: number;
  pageIndex: number;
  search: string;
  sort: GridSort;
}

export function gridCsvRows<T extends RowData>(rows: T[], columns: GridColumn<T>[]) {
  return rows.map((row) =>
    columns.map((column) => {
      const value = column.value(row);
      return column.format ? column.format(value) : (value ?? null);
    }),
  );
}

/** Also without accents, so that "cafe" finds "Café". */
function plain(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

/** Every word of the search is somewhere in the texts of the row, in any order and case. */
export function matchesSearch(values: readonly unknown[], query: string): boolean {
  const text = plain(values.filter((value) => typeof value === 'string').join(' '));

  return plain(query)
    .split(/\s+/)
    .every((word) => text.includes(word));
}

export function displayCellValue(value: unknown): string {
  if (value === null || value === undefined) {
    return '—';
  }

  if (typeof value === 'number') {
    return Number.isFinite(value) ? formatNumber(value) : '—';
  }

  return String(value);
}
