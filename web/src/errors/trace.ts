import { TraceMap, originalPositionFor } from '@jridgewell/trace-mapping';

export const MAX_MAP_BYTES = 10 * 1024 * 1024;
// For published maps only: a small map can expand to a huge trace through its source root or a long name.
const SOURCE_BUDGET = 256 * 1024;
const MAX_TRACE_LENGTH = 65_536;
const MAX_PUBLISHED_MAPS = 6;
const MAX_PUBLISHED_LENGTH = 4_500_000;
const MAX_SEGMENTS = 500_000;

interface Frame {
  text: string;
  /** Only when the whole location could be read. */
  position?: { asset: string; line: number; column: number; location: string };
}

export type Maps = Map<string, TraceMap>;

export function assetPath(value: string): string | null {
  try {
    const url = new URL(value, 'https://local.invalid');

    return ['https:', 'http:'].includes(url.protocol) ? url.pathname + url.search : null;
  } catch {
    return null;
  }
}

// V8/Chromium and Firefox/WebKit put the location at the end of a frame.
const FRAME =
  /^(?:\s*at\s+(?:[^()]*\(|async\s+)?|(?!\s*(?:at\s|\/))[^@:\n]*@|\s*)((?:https?:\/\/[^/\s()]+\/|\/(?!\/))[^\s()]*):(\d+):(\d+)\)?\s*$/;

export function stackFrames(stack: string): Frame[] {
  return stack.split('\n').map((text) => {
    const [, address, lineText, columnText] = FRAME.exec(text) ?? [];
    const asset = address ? assetPath(address) : null;
    const line = Number(lineText);
    const column = Number(columnText);

    if (!asset || !Number.isSafeInteger(line) || !Number.isSafeInteger(column) || line < 1 || column < 1) {
      return { text };
    }

    return { text, position: { asset, line, column, location: `${address}:${lineText}:${columnText}` } };
  });
}

export function frameAssets(frames: Frame[]): string[] {
  return [...new Set(frames.flatMap(({ position }) => (position ? [position.asset] : [])))];
}

const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
const DIGITS = new Int8Array(128).fill(-1);

for (let index = 0; index < ALPHABET.length; index += 1) {
  DIGITS[ALPHABET.charCodeAt(index)] = index;
}

interface RawMap {
  version: 3;
  file?: string | null;
  sources: string[];
  names: string[];
  mappings: string;
  sourceRoot?: string;
  sourcesContent?: (string | null)[];
}

function isText(value: unknown): value is string {
  return typeof value === 'string';
}

function checkShape(map: Record<string, unknown> | null): asserts map is Record<string, unknown> & RawMap {
  if (
    map?.version !== 3 ||
    !Array.isArray(map.sources) ||
    !map.sources.every(isText) ||
    !Array.isArray(map.names) ||
    !map.names.every(isText) ||
    !isText(map.mappings) ||
    map.sections !== undefined ||
    (map.sourceRoot !== undefined && !isText(map.sourceRoot))
  ) {
    throw new Error('Unsupported source map. Choose a standard version 3 .map file.');
  }

  const { sourcesContent: content } = map;

  if (
    content !== undefined &&
    (!Array.isArray(content) || !content.every((source) => source === null || isText(source)))
  ) {
    throw new Error('Invalid source content in map.');
  }
}

/** Reads every number in the mappings, because TraceMap itself checks nothing. */
function checkMappings({ mappings, sources, names }: RawMap): void {
  const positions = [0, 0, 0, 0, 0];
  let field = 0;
  let shift = 0;
  let value = 0;
  let segments = 0;
  let separators = 0;

  for (let index = 0; index <= mappings.length; index += 1) {
    const atEnd = index === mappings.length;
    const character = mappings[index];

    if (atEnd || character === ',' || character === ';') {
      const emptyLine = field === 0 && character !== ',' && mappings[index - 1] !== ',';

      if (shift !== 0 || (!emptyLine && ![1, 4, 5].includes(field))) {
        throw new Error('Invalid source map segment.');
      }

      segments += emptyLine ? 0 : 1;
      separators += atEnd ? 0 : 1;

      if (segments > MAX_SEGMENTS || separators > MAX_SEGMENTS) {
        throw new Error('Source map has too many lines or segments.');
      }

      // Only the generated column starts again on a new line.
      if (character === ';') {
        positions[0] = 0;
      }

      field = 0;
      continue;
    }

    const digit = DIGITS[mappings.charCodeAt(index)] ?? -1;

    if (digit < 0 || field >= 5 || shift > 30 || (shift === 30 && digit > 3)) {
      throw new Error('Invalid source map encoding.');
    }

    value |= (digit & 31) << shift;

    if (digit & 32) {
      shift += 5;
      continue;
    }

    const next = positions[field] + (value & 1 ? -(value >>> 1) : value >>> 1);

    if (
      value === 1 ||
      next < 0 ||
      next > 0x7fffffff ||
      (field === 1 && next >= sources.length) ||
      (field === 4 && next >= names.length)
    ) {
      throw new Error('Invalid source map position.');
    }

    positions[field] = next;
    field += 1;
    shift = 0;
    value = 0;
  }
}

/** `budget` counts how far the source paths of several maps may expand together. */
export function parseMap(text: string, budget?: { remaining: number }): TraceMap {
  // A text is at least as long in UTF-8 bytes as in characters, so a long one needs no second copy.
  if (text.length > MAX_MAP_BYTES || new TextEncoder().encode(text).length > MAX_MAP_BYTES) {
    throw new Error('Choose a source map smaller than 10 MB.');
  }

  const map = JSON.parse(text) as Record<string, unknown> | null;
  checkShape(map);
  checkMappings(map);

  // TraceMap resolves the root for every source before it looks up even one frame.
  if (budget) {
    const cost = map.sources.length * (64 + (map.sourceRoot?.length ?? 0));

    if (cost > budget.remaining) {
      throw new Error('Source map exceeds the source path budget.');
    }

    budget.remaining -= cost;
  }

  return new TraceMap(map as unknown as ConstructorParameters<typeof TraceMap>[0]);
}

/** Refuses the map of another file. A map without a file name cannot be checked. */
export function checkMapAsset({ file }: { file?: string | null }, asset: string): void {
  if (file === undefined || file === null) {
    return;
  }

  if (!isText(file) || file.split('/').pop() !== decodeURIComponent(asset.split('?')[0].split('/').pop() ?? '')) {
    throw new Error('This map belongs to another file. Choose the map of exactly the selected file.');
  }
}

export function mappedFrame({ text, position }: Frame, trace: TraceMap): string {
  if (!position) {
    return text;
  }

  try {
    // Browser stacks count columns from one, source maps from zero.
    const original = originalPositionFor(trace, { line: position.line, column: position.column - 1 });

    if (original.source === null) {
      return text;
    }

    const location = `${original.source}:${original.line}:${original.column + 1}`;
    const name = original.name ? ` [${original.name}]` : '';

    return text.replace(position.location, () => location) + name;
  } catch {
    return text;
  }
}

function isPublishable(asset: string): boolean {
  return asset.length <= 1024 && /^\/(?!\/)[^#\s]+$/.test(asset);
}

/**
 * The maps that a build published for these frames. The paths in a stack are untrusted, so only a few exact keys go
 * to our own API, and never a request to an address in the stack.
 */
export async function publishedMaps(
  frames: Frame[],
  lookup: (asset: string) => Promise<string | null>,
): Promise<{ maps: Maps; failed: boolean }> {
  const maps: Maps = new Map();
  const budget = { remaining: SOURCE_BUDGET };
  let failed = false;
  let length = 0;

  for (const asset of frameAssets(frames).filter(isPublishable).slice(0, MAX_PUBLISHED_MAPS)) {
    try {
      const text = await lookup(asset);

      if (text) {
        length += text.length;

        if (length > MAX_PUBLISHED_LENGTH) {
          return { maps, failed: true };
        }

        const trace = parseMap(text, budget);
        checkMapAsset(trace, asset);
        maps.set(asset, trace);
      }
    } catch {
      failed = true;
    }
  }

  return { maps, failed };
}

/** The trace with every frame mapped that has a map, or null when it gets longer than `limit`. */
export function renderTrace(frames: Frame[], maps: Maps, limit = MAX_TRACE_LENGTH): string | null {
  let text = '';

  for (const [index, frame] of frames.entries()) {
    const trace = frame.position && maps.get(frame.position.asset);
    text += (index ? '\n' : '') + (trace ? mappedFrame(frame, trace) : frame.text);

    // In the loop, so that it never builds the whole of a huge trace.
    if (text.length > limit) {
      return null;
    }
  }

  return text;
}
