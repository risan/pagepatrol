import { svgImage } from '../brand-image';

// All flags in one lazy file: packed together, they need less than half of the space of 250 small files.
const flags = import.meta.glob<string>('../../node_modules/country-flag-emoji-json/dist/images/??.svg', {
  eager: true,
  query: '?raw',
  import: 'default',
});

export function flagImage(code: string): string | undefined {
  const svg = flags[`../../node_modules/country-flag-emoji-json/dist/images/${code}.svg`];

  return svg && svgImage(svg);
}
