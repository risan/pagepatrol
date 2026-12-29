import * as T from 'three';
import { group, sculpt } from './kit.js';

const PI = Math.PI;
const INK = '#17233f';
const GOLD = '#ffd65c';
const CORAL = '#ff8f7a';

/** A bug, on six legs. It is small, round and angry, and looks to the front. */
export function makeBug() {
  const root = group();
  const body = group(root, 0, 0.16, 0);
  const shell = sculpt()
    .feel(0.85)
    .ball(0.235, 0.215, 0.25, '#e8372a', 0, 0.06, -0.07)
    .box(0.014, 0.018, 0.36, 0, '#7a1120', 0, 0.27, -0.08, -0.05)
    .feel(0.45)
    .ball(0.2, 0.13, 0.22, '#3b2350', 0, -0.02, -0.03)
    .ball(0.175, 0.155, 0.13, '#4a2c66', 0, 0.045, 0.15)
    .ball(0.075, 0.03, 0.03, '#1d0f2b', 0, -0.035, 0.262)
    .cone(0.016, 0.034, 8, '#fff', -0.032, -0.028, 0.288, PI)
    .cone(0.016, 0.034, 8, '#fff', 0.032, -0.028, 0.288, PI);
  for (const side of [-1, 1]) {
    shell
      .feel(0.6)
      .ball(0.055, 0.022, 0.06, '#7a1120', side * 0.12, 0.232, 0.02, 0.1, 0, side * -0.6)
      .ball(0.05, 0.022, 0.055, '#7a1120', side * 0.155, 0.185, -0.15, -0.3, 0, side * -0.85)
      .ball(0.072, 0.082, 0.045, '#fffdf4', side * 0.074, 0.085, 0.24, 0, side * 0.2)
      .ball(0.031, 0.038, 0.02, INK, side * 0.06, 0.075, 0.277)
      .ball(0.01, 0.01, 0.006, '#fff', side * 0.06 + 0.012, 0.09, 0.296)
      // The lid hangs to the middle, so the bug looks angry.
      .ball(0.082, 0.034, 0.052, '#4a2c66', side * 0.074, 0.15, 0.24, 0, 0, side * 0.42)
      .feel(0.5)
      .rod(0.011, 0.014, 0.17, '#3b2350', side * 0.085, 0.25, 0.16, 0.25, 0, side * -0.4)
      .ball(0.031, 0.031, 0.031, GOLD, side * 0.12, 0.34, 0.18);
  }
  shell.done(body);
  const legs = [-1, 1].flatMap((side) =>
    [-0.15, 0, 0.13].map((z) => {
      const leg = group(body, side * 0.16, -0.05, z);
      sculpt().feel(0.5).rod(0.02, 0.02, 0.14, '#3b2350', side * 0.045, -0.03, 0, 0, 0, side * 0.9).ball(0.034, 0.026, 0.045, '#23142f', side * 0.1, -0.085, 0.012).done(leg);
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

/** A pointer of a mouse, as a soft piece of shiny plastic. Its tip is at 0. */
export function makePointer(color) {
  const root = group();
  const corners = [[0.012, -0.012], [0.44, -0.185], [0.25, -0.25], [0.185, -0.44]];
  const shape = new T.Shape();
  // Each corner is cut, and a curve goes around it.
  corners.forEach(([x, y], at) => {
    const near = ([toX, toY]) => {
      const share = 0.05 / Math.hypot(toX - x, toY - y);
      return [x + (toX - x) * share, y + (toY - y) * share];
    };
    shape[at ? 'lineTo' : 'moveTo'](...near(corners.at(at - 1)));
    shape.quadraticCurveTo(x, y, ...near(corners[(at + 1) % corners.length]));
  });
  shape.closePath();
  const layer = (depth, size, thick) => new T.ExtrudeGeometry(shape, { depth, curveSegments: 6, bevelEnabled: true, bevelThickness: thick, bevelSize: size, bevelSegments: 6 });
  sculpt().feel(0.4).add(layer(0.03, 0.062, 0.025), '#fff', 0, 0, 0).feel(0.9).add(layer(0.03, 0.018, 0.04), color, 0, 0, 0.045).done(root);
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
