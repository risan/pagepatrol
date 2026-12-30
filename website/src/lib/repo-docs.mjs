import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const REPO = 'https://github.com/risan/pagepatrol';

function text(node) {
  return node.value ?? (node.children ?? []).map(text).join('');
}

/** The guides are written for GitHub. This turns their links into links on this website. */
function websiteLink(url, file) {
  if (/^([a-z]+:|#)/.test(url)) {
    return url;
  }

  const [target, hash] = url.split('#');
  const name = path.relative(root, path.resolve(path.dirname(file), target)).replaceAll(path.sep, '/');
  const guide = name.match(/^docs\/([a-z-]+)\.md$/);
  const page = name === 'README.md' ? '/docs/' : guide ? `/docs/${guide[1]}/` : `${REPO}/blob/main/${name}`;
  return hash ? `${page}#${hash}` : page;
}

function rewriteLinks(node, file) {
  if (node.type === 'link') {
    node.url = websiteLink(node.url, file);
  }

  (node.children ?? []).forEach((child) => rewriteLinks(child, file));
}

/** On a phone, the cells of a row are below each other. A value then needs its name. A meaning explains itself. */
function nameCells({ children: [head, ...rows] }) {
  const names = head.children.map(text);
  if (names.length < 3) {
    return;
  }

  for (const row of rows) {
    row.children.forEach((cell, index) => {
      if (index > 0 && names[index] !== 'Meaning') {
        cell.data = { hProperties: { 'data-name': names[index] } };
      }
    });
  }
}

/** Wide tables scroll sideways. The focus lets people scroll them with the keyboard. */
function wrapTables(tree) {
  let part = '';
  tree.children = tree.children.map((node) => {
    if (node.type === 'heading') {
      part = text(node);
    }

    if (node.type !== 'table') {
      return node;
    }

    nameCells(node);

    const hProperties = { className: ['scroll'], role: 'region', ariaLabel: `Table: ${part}`, tabIndex: 0 };
    return { type: 'tableScroll', data: { hName: 'div', hProperties }, children: [node] };
  });
}

/** The first guide is the start part of the README. Its steps become the parts of the page. */
function startPart(children) {
  const at = (title) => {
    const index = children.findIndex((node) => node.type === 'heading' && node.depth === 2 && text(node) === title);
    if (index === -1) {
      throw new Error(`README.md has no part "${title}"`);
    }

    return index;
  };
  return children
    .slice(at('Start') + 1, at('Guides'))
    .map((node) => (node.type === 'heading' ? { ...node, depth: node.depth - 1 } : node));
}

const TIPS = { NOTE: 'Good to know:', WARNING: 'Careful:' };

/** GitHub shows a quote that starts with `[!NOTE]` as a box. So does this website. */
function tip(node) {
  const first = node.type === 'blockquote' ? node.children[0] : undefined;
  const start = first?.children?.[0];
  const kind = start?.value?.match(/^\[!(\w+)\]\n?/);
  if (!kind) {
    return node;
  }

  if (!TIPS[kind[1]]) {
    throw new Error(`There is no box for [!${kind[1]}]`);
  }

  start.value = start.value.slice(kind[0].length);
  const hProperties = { className: ['tip', kind[1].toLowerCase()], role: 'note' };
  const label = { type: 'strong', children: [{ type: 'text', value: TIPS[kind[1]] }] };
  first.children.unshift(label, { type: 'text', value: ' ' });
  return { type: 'tip', data: { hName: 'div', hProperties }, children: node.children };
}

/** The number of a step gets its own shape, as on the home page. The ID of the heading stays the same. */
function stepNumber(node) {
  const start = node.type === 'heading' ? node.children[0] : undefined;
  const number = start?.value?.match(/^(\d+)\. /);
  if (!number) {
    return node;
  }

  start.value = ` ${start.value.slice(number[0].length)}`;
  const mark = { type: 'step', data: { hName: 'span', hProperties: { className: ['step'] } }, children: [{ type: 'text', value: number[1] }] };
  return { ...node, children: [mark, ...node.children] };
}

export function repoDocs() {
  return (tree, file) => {
    if (path.relative(root, file.path) === 'README.md') {
      tree.children = startPart(tree.children);
    }

    // The page shows its own title.
    tree.children = tree.children
      .filter((node) => !(node.type === 'heading' && node.depth === 1))
      .map(tip)
      .map(stepNumber);
    rewriteLinks(tree, file.path);
    wrapTables(tree);
  };
}
