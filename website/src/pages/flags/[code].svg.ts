/** The flags of the made-up visitors, from OpenMoji. */
import type { APIRoute } from 'astro';
import { places } from '../../lib/demo';

const files = import.meta.glob<string>('../../../node_modules/country-flag-emoji-json/dist/images/??.svg', {
  eager: true,
  query: '?raw',
  import: 'default',
});

export const getStaticPaths = () => [...new Set(places.map(([, code]) => code))].map((code) => ({ params: { code } }));

export const GET: APIRoute = ({ params }) =>
  new Response(files[`../../../node_modules/country-flag-emoji-json/dist/images/${params.code!.toUpperCase()}.svg`], {
    headers: { 'Content-Type': 'image/svg+xml' },
  });
