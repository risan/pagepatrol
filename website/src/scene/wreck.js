import * as T from 'three';
import { CRACK } from '../lib/crack.ts';
import { group, picture, sculpt } from './kit.js';

const PI = Math.PI;
const between = (low, high) => low + Math.random() * (high - low);
const THICK = 0.13;
// The part of the window that breaks off. 0 is its upper right corner.
const [WIDE, HIGH] = [1.6, 1.12];
const CORNER = 0.09;
const ROUND = [0.35, 0.7, 1, 1.35].map((turn) => [-CORNER + Math.sin(turn) * CORNER, -CORNER + Math.cos(turn) * CORNER]);
const PIECE = [...CRACK, ...ROUND.reverse()];
// Each of these points gets the part of the corner that is closest to it.
const SEEDS = [[-1.2, -0.08], [-1.05, -0.33], [-0.82, -0.14], [-0.72, -0.5], [-0.5, -0.27], [-0.33, -0.62], [-0.3, -0.08], [-0.1, -0.35], [-0.09, -0.78], [-0.08, -0.06]];

const shapeOf = (points) => new T.Shape(points.map(([x, y]) => new T.Vector2(x, y)));

/** The parts of a shape that are closest to each seed. */
function shatter(points) {
  return SEEDS.map((own) => {
    let cell = points;
    for (const other of SEEDS) {
      if (other === own) {
        continue;
      }

      const [dx, dy] = [other[0] - own[0], other[1] - own[1]];
      const middle = (other[0] ** 2 - own[0] ** 2 + other[1] ** 2 - own[1] ** 2) / 2;
      const side = ([x, y]) => x * dx + y * dy - middle;
      cell = cell.flatMap((spot, at) => {
        const next = cell[(at + 1) % cell.length];
        const [a, b] = [side(spot), side(next)];
        const cut = [spot[0] + ((next[0] - spot[0]) * a) / (a - b), spot[1] + ((next[1] - spot[1]) * a) / (a - b)];
        return [...(a <= 0 ? [spot] : []), ...(a < 0 !== b < 0 && a !== b ? [cut] : [])];
      });
    }

    return cell;
  }).filter((cell) => cell.length > 2);
}

/** The corner of the window as a picture, like the styles of `.xp` in the page. */
function cornerPicture(bar) {
  return picture(640, 448, (pen, w, h) => {
    const u = w / WIDE;
    const px = u / 100;
    pen.fillStyle = '#2459c4';
    pen.fillRect(0, 0, w, h);
    const fade = pen.createLinearGradient(0, 0, 0, bar * u);
    [[0, '#7eb0ff'], [0.08, '#3f7ef0'], [0.35, '#2f6ae0'], [0.85, '#3a78ee'], [1, '#2459c4']].forEach(([at, color]) => fade.addColorStop(at, color));
    pen.fillStyle = fade;
    pen.fillRect(0, 0, w, bar * u);
    pen.fillStyle = '#e6effd';
    pen.fillRect(0, bar * u, w - 6 * px, 40 * px);
    pen.fillStyle = '#fff';
    pen.fillRect(0, (bar * 100 + 40) * px, w - 6 * px, h);
    // The end of the address bar, and its button.
    const row = bar * 100 + 7;
    pen.strokeStyle = '#7f9db9';
    pen.lineWidth = px;
    pen.strokeRect(-9, row * px, w - (46 * px - 9), 26 * px);
    pen.fillRect(-9, row * px, w - (46 * px - 9), 26 * px);
    pen.fillStyle = '#2f9f36';
    pen.fillRect(w - 40 * px, row * px, 26 * px, 26 * px);
    // The three buttons.
    ['#3f7ef0', '#3f7ef0', '#e8503a'].forEach((color, at) => {
      const x = w - (6 + 24 + (2 - at) * 27) * px;
      const y = ((bar * 100 - 24) / 2) * px;
      pen.fillStyle = color;
      pen.strokeStyle = '#fff';
      pen.lineWidth = 1.5 * px;
      pen.beginPath();
      pen.roundRect(x, y, 24 * px, 24 * px, 4 * px);
      pen.fill();
      pen.stroke();
      pen.lineWidth = 2.5 * px;
      pen.beginPath();
      if (at === 0) {
        pen.moveTo(x + 6 * px, y + 17 * px);
        pen.lineTo(x + 14 * px, y + 17 * px);
      } else if (at === 1) {
        pen.rect(x + 6.5 * px, y + 7 * px, 11 * px, 10 * px);
      } else {
        pen.moveTo(x + 7 * px, y + 7 * px);
        pen.lineTo(x + 17 * px, y + 17 * px);
        pen.moveTo(x + 17 * px, y + 7 * px);
        pen.lineTo(x + 7 * px, y + 17 * px);
      }
      pen.stroke();
    });
  });
}

/** What is left of the corner of the window: its pieces, the edge of the hole, and a new corner. */
export function makeWreck(world) {
  const root = group(world);
  const face = new T.MeshStandardMaterial({ roughness: 0.6, emissive: '#fff', emissiveIntensity: 0.3 });
  const edge = new T.MeshStandardMaterial({ color: '#bcd3fb', roughness: 0.6 });
  const plate = (points, middle = [0, 0]) => {
    const shape = new T.ExtrudeGeometry(shapeOf(points), { depth: THICK, bevelEnabled: true, bevelThickness: 0.008, bevelSize: 0.006, bevelOffset: -0.006, bevelSegments: 1 });
    const { position, uv } = shape.attributes;
    for (let i = 0; i < position.count; i++) {
      uv.setXY(i, 1 + position.getX(i) / WIDE, 1 + position.getY(i) / HIGH);
    }

    shape.translate(-middle[0], -middle[1], -THICK);
    const mesh = new T.Mesh(shape, [face, edge]);
    mesh.castShadow = mesh.receiveShadow = true;
    return mesh;
  };

  const shards = shatter(PIECE).map((points) => {
    const middle = [0, 1].map((axis) => points.reduce((sum, point) => sum + point[axis], 0) / points.length);
    const mesh = plate(points, middle);
    root.add(mesh);
    return { mesh, middle };
  });
  const spare = group(root);
  spare.add(plate(PIECE));

  // The broken edge has a thickness, and thin cracks go into the page.
  const hole = group(root);
  const rim = [...CRACK, ...CRACK.toReversed().map(([x, y], at) => [x + 0.035 + (at % 2) * 0.03, y + 0.045 + ((at + 1) % 2) * 0.025])];
  sculpt().feel(0.3).add(new T.ExtrudeGeometry(shapeOf(rim), { depth: 0.3, bevelEnabled: false }), '#bcd3fb', 0, 0, -0.3).done(hole).castShadow = false;
  const lines = sculpt();
  CRACK.slice(1, -1).forEach(([x, y], at) => {
    let turn = PI + 0.25 + (at / 7) * 1.15 + (at % 2 ? 0.2 : -0.15);
    let from = [x, y];
    const parts = at % 2 ? 2 : 4;
    for (let part = 0; part < parts; part++) {
      const long = 0.09 + ((at * 3 + part * 5) % 4) * 0.035;
      const to = [from[0] + Math.cos(turn) * long, from[1] + Math.sin(turn) * long];
      lines.box(long + 0.01, 0.02 * (1 - part / parts), 0.002, 0, '#33426b', (from[0] + to[0]) / 2, (from[1] + to[1]) / 2, 0.004, 0, 0, turn);
      turn += part % 2 ? 0.55 : -0.6;
      from = to;
    }
  });
  const cracks = lines.done(hole);
  cracks.castShadow = false;
  spare.visible = hole.visible = false;
  shards.forEach(({ mesh }) => (mesh.visible = false));

  return {
    root,
    shards,
    spare,
    hole,
    /** `bar` is the height of the title bar, in the size of the wreck. */
    paint(bar) {
      face.map?.dispose();
      // The picture gives some light, so that its white is the white of the page.
      face.map = face.emissiveMap = cornerPicture(bar);
      face.needsUpdate = true;
    },
    /** The pieces fly up and land on the top of the window, between the two places. `near` and `far` are depths. */
    burst(left, right, near, far) {
      shards.forEach((one, at) => {
        const [x, y] = one.middle;
        const lost = at % 5 === 4;
        const to = lost ? [x + between(0.8, 1.6), -9, 1.6] : [left + ((at * 0.618) % 1) * (right - left), 0.07, near + ((at * 0.37) % 1) * (far - near)];
        const time = lost ? 1.7 : between(0.65, 0.95);
        Object.assign(one, {
          lost, time, age: 0, x, y, z: 0, to, vy: (to[1] - y + 6 * time * time) / time,
          spin: [between(-9, 9), between(-6, 6), between(-9, 9)],
          flat: [-PI / 2 + between(-0.35, 0.2), between(-0.25, 0.25), between(0, 6)],
          pull: 0,
        });
        one.mesh.visible = true;
        one.mesh.scale.setScalar(1);
      });
    },
    /** Moves the pieces. A piece with `pull` goes into the mouth of the vacuum cleaner, at `mouth`. */
    move(dt, mouth) {
      for (const one of shards) {
        const { mesh, to, time } = one;
        if (!mesh.visible) {
          continue;
        }

        one.age += dt;
        const t = Math.min(1, one.age / time);
        const [x, y] = one.middle;
        mesh.position.set(x + (to[0] - x) * t, y + one.vy * t * time - 6 * (t * time) ** 2, to[2] * t);
        const rest = 1 - (1 - t) ** 3;
        mesh.rotation.set(...one.flat.map((goal, axis) => (one.lost ? one.spin[axis] * one.age * 0.6 : goal * rest + one.spin[axis] * t * (1 - t))));
        if (t === 1 && one.lost) {
          mesh.visible = false;
        }

        if (one.pull) {
          one.pull = Math.min(1, one.pull + dt * 3);
          const share = one.pull ** 2;
          mesh.position.lerp(mouth, share);
          mesh.position.y += Math.sin(one.pull * PI) * 0.12;
          mesh.rotation.x += one.pull * 5;
          mesh.scale.setScalar(Math.max(0.01, 1 - share * 0.9));
          mesh.visible = one.pull < 1;
        }
      }
    },
  };
}
