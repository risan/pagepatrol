import * as T from 'three';
import { group, sculpt, star } from './kit.js';

const PI = Math.PI;
const INK = '#17233f';
const WHITE = '#fffaf2';
const CORAL = '#ff8f7a';
const CORAL_DARK = '#e96f5a';
const BLUE = '#2f66d4';
const GOLD = '#ffd65c';

/** The depth of a round shape at a point on its front, so that a face sits on it. */
const front = (rx, ry, rz) => (x, y) => rz * Math.sqrt(Math.max(0, 1 - (x / rx) ** 2 - (y / ry) ** 2));

/** Patch, the patrol dog. Patch looks to the front, and stands on the ground at 0. */
export function makePatch() {
  const root = group();
  const body = group(root);

  sculpt()
    .ball(0.27, 0.27, 0.4, WHITE, 0, 0.5, -0.04)
    .ball(0.16, 0.1, 0.2, CORAL, 0.1, 0.69, -0.18, 0.1, 0, -0.4)
    .ball(0.285, 0.275, 0.2, BLUE, 0, 0.52, 0.16)
    .ring(0.235, 0.034, PI * 2, GOLD, 0, 0.7, 0.22, 1.15)
    .cut(star(0.11), 0.03, GOLD, 0, 0.5, 0.352, 0.02)
    .done(body);

  const legs = [
    [-1, 1],
    [1, 1],
    [-1, -1],
    [1, -1],
  ].map(([side, end]) => {
    const leg = group(body, side * 0.155, 0.4, end * 0.23 - 0.03);
    sculpt()
      .ball(0.115, 0.13, 0.12, WHITE, 0, -0.02, 0)
      .rod(0.085, 0.075, 0.3, WHITE, 0, -0.17, 0)
      .ball(0.1, 0.08, 0.13, side > 0 && end > 0 ? CORAL : WHITE, 0, -0.32, 0.03)
      .done(leg);
    return leg;
  });

  const tail = group(body, 0, 0.62, -0.4);
  const wag = sculpt();
  for (let i = 0; i < 9; i++) {
    const t = i / 8;
    wag.ball(0.065 - t * 0.02, 0.07, 0.065 - t * 0.02, i > 5 ? CORAL : WHITE, 0, t * 0.34, -Math.sin(t * 2.2) * 0.13);
  }
  wag.done(tail);

  const head = group(body, 0, 0.93, 0.2);
  const at = front(0.44, 0.4, 0.4);
  const face = sculpt()
    .ball(0.44, 0.4, 0.4, WHITE, 0, 0, 0)
    // The patch around one eye.
    .ball(0.17, 0.2, 0.05, CORAL, 0.19, 0.02, at(0.19, 0.02) - 0.022, 0, 0.45, -0.15)
    .ball(0.13, 0.115, 0.13, WHITE, -0.095, -0.15, 0.36)
    .ball(0.13, 0.115, 0.13, WHITE, 0.095, -0.15, 0.36)
    .ball(0.1, 0.07, 0.07, INK, 0, -0.055, 0.475)
    .ball(0.03, 0.015, 0.01, '#8b95b5', -0.025, -0.025, 0.533)
    .ball(0.05, 0.03, 0.05, '#fff', 0, -0.255, 0.35);
  for (const side of [-1, 1]) {
    face.ball(0.055, 0.034, 0.02, '#ffb3a6', side * 0.29, -0.11, at(0.29, -0.11) - 0.004, 0, side * 0.7);
    [[0.13, -0.12], [0.17, -0.155], [0.115, -0.175]].forEach(([x, y]) => face.ball(0.0095, 0.0095, 0.008, '#8a6f68', side * x, y, 0.472 - (x - 0.1) * 0.55));
  }
  face.done(head).receiveShadow = false;

  const looks = {};
  const look = (name, draw) => {
    const part = sculpt().feel(0.6);
    draw(part);
    looks[name] = part.done(head);
    looks[name].castShadow = false;
  };
  look('open', (part) =>
    [-1, 1].forEach((side) =>
      part
        .ball(0.058, 0.08, 0.03, INK, side * 0.175, 0.025, at(0.175, 0.025) + 0.012, 0, side * 0.35)
        .ball(0.021, 0.025, 0.012, '#fff', side * 0.175 + 0.02, 0.055, at(0.175, 0.055) + 0.04)
        .ball(0.01, 0.012, 0.008, '#fff', side * 0.175 - 0.018, -0.008, at(0.175, 0) + 0.044),
    ),
  );
  look('shut', (part) =>
    [-1, 1].forEach((side) => part.ring(0.055, 0.016, PI, INK, side * 0.175, 0, at(0.175, 0.01) + 0.024, 0, side * 0.35)),
  );
  const brows = [-1, 1].map((side) => {
    const brow = group(head, side * 0.18, 0.135, at(0.18, 0.135) + 0.01);
    sculpt().ball(0.055, 0.014, 0.016, side > 0 ? '#b8503f' : '#8a6f68', 0, 0, 0, 0, side * 0.35, side * -0.12).done(brow);
    return brow;
  });
  const mouth = group(head, 0, -0.235, 0.4);
  sculpt().ball(0.085, 0.08, 0.05, '#7a1f33', 0, 0, 0).ball(0.055, 0.065, 0.04, '#ff7b86', 0, -0.045, 0.03).done(mouth);

  const ears = [-1, 1].map((side) => {
    const ear = group(head, side * 0.36, 0.2, -0.02);
    sculpt()
      .ball(0.085, 0.27, 0.16, CORAL, side * 0.065, -0.2, 0, 0, 0, side * 0.22)
      .ball(0.04, 0.19, 0.11, CORAL_DARK, side * 0.045, -0.23, 0.07, 0, 0, side * 0.22)
      .done(ear);
    return ear;
  });

  const cap = group(head, 0, 0.27, -0.03);
  cap.rotation.x = -0.1;
  sculpt()
    .feel(0.3)
    .rod(0.345, 0.355, 0.12, INK, 0, 0.02, 0)
    .ball(0.45, 0.17, 0.43, BLUE, 0, 0.17, 0.0, 0.08)
    // The seam and the button of the cap, and its cord.
    .ring(0.449, 0.012, PI * 2, '#234fae', 0, 0.165, 0, PI / 2 + 0.08, 0, 0, 1, 0.957, 1)
    .ball(0.035, 0.02, 0.035, '#234fae', 0, 0.338, -0.02)
    .ball(0.028, 0.028, 0.028, GOLD, -0.352, 0.03, 0.03)
    .ball(0.028, 0.028, 0.028, GOLD, 0.352, 0.03, 0.03)
    .rod(0.135, 0.135, 0.03, '#234fae', 0, 0.175, 0.395, PI / 2 - 0.25)
    .ring(0.135, 0.013, PI * 2, '#f2b63a', 0, 0.175, 0.41, -0.25)
    .ball(0.27, 0.035, 0.2, INK, 0, -0.03, 0.32, 0.28)
    .ring(0.352, 0.014, PI, GOLD, 0, 0.02, 0.004, PI / 2)
    .cut(star(0.105), 0.035, GOLD, 0, 0.175, 0.405, -0.25)
    .done(cap);

  return { root, body, legs, tail, head, looks, brows, mouth, ears, cap };
}

/** A bug, on six legs. */
export function makeBug() {
  const root = group();
  const body = group(root, 0, 0.17, 0);
  const shell = sculpt()
    .feel(0.7)
    .ball(0.22, 0.18, 0.26, '#e2402c', 0, 0.03, -0.04)
    .box(0.018, 0.02, 0.4, 0, INK, 0, 0.2, -0.06, -0.12)
    .ball(0.15, 0.13, 0.12, INK, 0, 0.02, 0.2)
    // The belly.
    .ball(0.185, 0.13, 0.225, '#3a2a4d', 0, -0.035, -0.04)
    .ball(0.13, 0.12, 0.16, '#584270', 0, -0.055, -0.04);
  for (const side of [-1, 1]) {
    shell
      .ball(0.05, 0.02, 0.055, INK, side * 0.11, 0.17, 0.02, 0, 0, side * -0.55)
      .ball(0.045, 0.02, 0.05, INK, side * 0.14, 0.13, -0.14, 0, 0, side * -0.8)
      .ball(0.062, 0.07, 0.04, '#fff', side * 0.07, 0.08, 0.285)
      .ball(0.028, 0.034, 0.02, INK, side * 0.06, 0.08, 0.322)
      .rod(0.012, 0.012, 0.16, INK, side * 0.07, 0.19, 0.24, 0.4, 0, side * -0.4)
      .ball(0.028, 0.028, 0.028, GOLD, side * 0.105, 0.265, 0.27);
  }
  shell.done(body);
  const legs = [-1, 1].flatMap((side) =>
    [-0.15, 0, 0.13].map((z) => {
      const leg = group(body, side * 0.17, -0.04, z);
      sculpt().rod(0.02, 0.016, 0.18, INK, side * 0.05, -0.05, 0, 0, 0, side * 0.75).done(leg);
      return leg;
    }),
  );
  return { root, body, legs };
}

const PEOPLE = [
  ['#5b9bf3', '#ffd2b0', '#6b3b1f', 'bun'],
  ['#ffd65c', '#a8683f', '#1d1a2b', 'short'],
  ['#5cc49a', '#f3c19a', '#c9562f', 'long'],
  ['#ff9fb2', '#7b4a2c', '#1d1a2b', 'curls'],
  ['#f4f1ea', '#ffd9bd', '#e0b04a', 'short'],
  ['#8a7be0', '#d99a6a', '#33241f', 'hat'],
];

/** A visitor: small and round, with simple hair. */
export function makeVisitor(number) {
  const [coat, skin, hair, style] = PEOPLE[number % PEOPLE.length];
  const root = group();
  const body = group(root, 0, 0.16, 0);
  const shape = sculpt()
    .spin([[0, 0], [0.17, 0], [0.19, 0.03], [0.165, 0.2], [0.11, 0.34], [0, 0.37]], coat)
    .ball(0.17, 0.165, 0.16, skin, 0, 0.47, 0)
    .ball(0.018, 0.026, 0.012, INK, -0.055, 0.475, 0.153)
    .ball(0.018, 0.026, 0.012, INK, 0.055, 0.475, 0.153)
    .ball(0.03, 0.016, 0.008, '#f0837a', -0.095, 0.43, 0.13, 0, -0.6)
    .ball(0.03, 0.016, 0.008, '#f0837a', 0.095, 0.43, 0.13, 0, 0.6);
  if (style === 'hat') {
    shape.rod(0.24, 0.24, 0.025, INK, 0, 0.57, 0).rod(0.13, 0.15, 0.14, INK, 0, 0.64, 0).rod(0.152, 0.153, 0.035, CORAL, 0, 0.6, 0);
  } else {
    shape.ball(0.18, 0.155, 0.165, hair, 0, 0.525, -0.035);
  }
  if (style === 'bun') {
    shape.ball(0.08, 0.075, 0.08, hair, 0, 0.69, -0.05);
  }
  if (style === 'long') {
    shape.ball(0.165, 0.2, 0.09, hair, 0, 0.42, -0.1);
  }
  if (style === 'curls') {
    for (let i = 0; i < 7; i++) {
      const turn = (i / 6) * PI;
      shape.ball(0.075, 0.075, 0.075, hair, Math.cos(turn) * 0.15, 0.55 + Math.sin(turn) * 0.09, -0.02);
    }
  }
  for (const side of [-1, 1]) {
    shape.ball(0.05, 0.12, 0.05, coat, side * 0.175, 0.2, 0.01, 0, 0, side * 0.35).ball(0.036, 0.036, 0.036, skin, side * 0.21, 0.1, 0.02);
  }
  shape.done(body);
  const legs = [-1, 1].map((side) => {
    const leg = group(root, side * 0.075, 0.18, 0);
    sculpt().rod(0.045, 0.04, 0.14, INK, 0, -0.07, 0).ball(0.055, 0.04, 0.08, INK, 0, -0.14, 0.02).done(leg);
    return leg;
  });
  return { root, body, legs };
}

/** A pointer of a mouse, as a piece of shiny plastic. Its tip is at 0. */
export function makePointer(color) {
  const root = group();
  const arrow = (grow) => {
    const shape = new T.Shape();
    [[0, 0], [0, -0.42], [0.105, -0.325], [0.175, -0.475], [0.25, -0.44], [0.185, -0.295], [0.32, -0.285]].forEach(([x, y], at) => shape[at ? 'lineTo' : 'moveTo'](x, y));
    shape.closePath();
    return new T.ExtrudeGeometry(shape, { depth: 0.04, bevelEnabled: true, bevelThickness: 0.025, bevelSize: grow, bevelSegments: 4 });
  };
  sculpt().feel(0.5).add(arrow(0.045), '#fff', 0, 0, 0).feel(0.8).add(arrow(0.008), color, 0, 0, 0.045).done(root);
  return root;
}

/** Two strips of plaster, crossed. They lie on the plane z = 0. */
export function makePlaster() {
  const root = group();
  [0.62, -0.62].forEach((turn, at) => {
    const strip = sculpt().feel(0.1, 0.12).box(0.98, 0.27, 0.05, 0.024, at ? '#ffd0a8' : '#f3b98c', 0, 0, at * 0.045 + 0.03);
    if (at) {
      strip.box(0.3, 0.25, 0.02, 0.01, '#fff0df', 0, 0, 0.102);
    }

    for (const end of [-1, 1]) {
      for (let dot = 0; dot < 6; dot++) {
        strip.ball(0.012, 0.012, 0.006, '#c98a63', end * (0.27 + (dot % 3) * 0.07), dot < 3 ? 0.055 : -0.055, at * 0.045 + 0.056);
      }
    }

    strip.done(root).rotation.z = turn;
  });
  return root;
}

/** The paw of Patch, from its wrist. The toes look to the front. */
export function pawParts(parts, x, y, z) {
  parts.ball(0.25, 0.2, 0.23, WHITE, x, y, z);
  [-0.145, 0, 0.145].forEach((aside, at) => parts.ball(0.09, 0.115, 0.1, WHITE, x + aside, y - 0.085, z + (at === 1 ? 0.18 : 0.155)));
  [-0.073, 0.073].forEach((aside) => parts.ball(0.012, 0.075, 0.03, '#c9b7ae', x + aside, y - 0.1, z + 0.225));
  return parts;
}
