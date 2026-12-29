import * as T from 'three';
import { group, panel, picture, sculpt } from './kit.js';

const PI = Math.PI;
const INK = '#17233f';
/** From the middle of one house to the middle of the next. */
export const STEP = 2.75;
export const HOUSE = { width: 2.1, high: 1.75, deep: 1.3, front: -0.35 };
/** The door of every house, from its middle. */
export const DOOR = 0.62;

// The wall, its darker shade, and the browser bar that is the roof of each house.
const COLORS = {
  'example.com': ['#b9d5ff', '#7fabf0', '#2f6fe0'],
  'shop.example.com': ['#ffe28f', '#eebb45', '#e59a10'],
  'app.example.com': ['#ffb8a8', '#f08b76', '#e2513c'],
  'blog.example.com': ['#a9e6c8', '#66c398', '#1f9468'],
  'docs.example.com': ['#d3c6ff', '#a591ee', '#6a52cf'],
};

// The light in a window is warmer at the lower edge.
let warm;
function lit() {
  warm ??= picture(128, 128, (pen, w, h) => {
    const fade = pen.createLinearGradient(0, 0, 0, h);
    fade.addColorStop(0, '#fff3c4');
    fade.addColorStop(1, '#ffbe4a');
    pen.fillStyle = fade;
    pen.fillRect(0, 0, w, h);
    // Curtains, and the light that shines on the glass.
    pen.fillStyle = 'rgb(255 250 238 / 85%)';
    for (const side of [0, 1]) {
      pen.beginPath();
      pen.moveTo(side * w, 0);
      pen.lineTo(side ? w * 0.68 : w * 0.32, 0);
      pen.quadraticCurveTo(side ? w * 0.74 : w * 0.26, h * 0.55, side ? w * 0.94 : w * 0.06, h * 0.78);
      pen.lineTo(side * w, h);
      pen.fill();
    }

    pen.fillStyle = 'rgb(255 255 255 / 30%)';
    pen.beginPath();
    pen.moveTo(w * 0.5, 0);
    pen.lineTo(w * 0.64, 0);
    pen.lineTo(w * 0.4, h);
    pen.lineTo(w * 0.26, h);
    pen.fill();
  });
  return new T.MeshBasicMaterial({ map: warm });
}

function address(path) {
  return picture(512, 88, (pen, w, h) => {
    pen.fillStyle = '#fff';
    pen.fillRect(0, 0, w, h);
    pen.fillStyle = INK;
    pen.font = `600 44px ${getComputedStyle(document.documentElement).getPropertyValue('--font-code')}`;
    pen.textBaseline = 'middle';
    pen.fillText(path, 24, h / 2 + 3);
  });
}

/** One website: a house whose roof is the bar of a browser. */
function makeHouse(path) {
  const [wall, shade, bar] = COLORS[path];
  const { width, high, deep, front } = HOUSE;
  const root = group();
  const body = group(root);
  const face = front + 0.002;
  const glow = lit();
  const window = (x, y, w, h) => {
    const frame = sculpt().box(w + 0.12, h + 0.12, 0.07, 0.02, '#fff', x, y, face).box(w + 0.2, 0.05, 0.14, 0.015, '#fff', x, y - h / 2 - 0.07, face + 0.03);
    frame.done(body);
    const pane = new T.Mesh(new T.PlaneGeometry(w, h), glow);
    pane.position.set(x, y, face + 0.038);
    body.add(pane);
    if (w > 0.3) {
      sculpt().box(0.03, h, 0.02, 0, '#fff', x, y, face + 0.045).done(body);
    }
  };

  const parts = sculpt()
    .box(width, high, deep, 0.05, wall, 0, high / 2, front - deep / 2)
    .box(width + 0.06, 0.12, deep + 0.06, 0.02, shade, 0, 0.06, front - deep / 2)
    // The bar of the browser, with its three buttons.
    .box(width + 0.26, 0.46, deep + 0.3, 0.07, bar, 0, high + 0.2, front - deep / 2 + 0.02)
    .box(1.42, 0.27, 0.06, 0.025, '#fff', 0.3, high + 0.2, front + 0.17);
  // Boards on the wall, corner posts, and the edge of the roof.
  parts.feel(0.05, 0.14);
  for (let y = 0.24; y < high - 0.05; y += 0.145) {
    parts.box(width - 0.12, 0.016, 0.02, 0, shade, 0, y, front - 0.002);
    parts.box(0.02, 0.016, deep - 0.1, 0, shade, -width / 2, y, front - deep / 2).box(0.02, 0.016, deep - 0.1, 0, shade, width / 2, y, front - deep / 2);
  }

  parts.feel(0.25);
  for (const side of [-1, 1]) {
    parts.box(0.09, high - 0.1, 0.09, 0.02, '#fff', side * (width / 2 - 0.02), high / 2, front - 0.01);
  }

  parts.box(width + 0.3, 0.05, deep + 0.34, 0.02, '#fff', 0, high - 0.03, front - deep / 2 + 0.02).feel(0.7);
  ['#ff6b5e', '#ffd65c', '#62d08f'].forEach((color, at) => parts.ball(0.062, 0.062, 0.035, color, -0.98 + at * 0.17, high + 0.2, front + 0.175));

  // The door, with a small roof and a step.
  parts
    .box(0.62, 0.98, 0.08, 0.02, '#fff', DOOR, 0.49, face)
    .box(0.8, 0.07, 0.34, 0.02, bar, DOOR, 1.06, front + 0.14, 0.2)
    .box(0.8, 0.08, 0.36, 0.02, '#cfd5e6', DOOR, 0.04, front + 0.18);

  parts.feel(0.25);
  if (path === 'example.com') {
    window(-0.42, 1.15, 0.95, 0.5);
    parts.box(0.95, 0.07, 0.03, 0.01, shade, -0.42, 0.62, face).box(0.62, 0.07, 0.03, 0.01, shade, -0.585, 0.46, face);
    parts.box(0.42, 0.17, 0.06, 0.03, '#ffd65c', -0.685, 0.27, face + 0.01);
    parts.box(0.26, 0.5, 0.26, 0.02, '#c98d74', -0.6, high + 0.62, front - 0.75).box(0.34, 0.09, 0.34, 0.02, '#a86d56', -0.6, high + 0.88, front - 0.75);
  } else if (path === 'shop.example.com') {
    [-0.8, -0.42, -0.04].forEach((x, at) => window(x, at === 1 ? 0.92 : 0.84, 0.22, at === 1 ? 0.95 : 0.72));
    parts.box(0.36, 0.07, 0.05, 0.02, bar, -0.42, 1.54, face + 0.02);
    parts.rod(0.02, 0.02, 0.7, '#cfd5e6', 0.55, high + 0.75, front - 0.6).ball(0.16, 0.16, 0.05, '#ffd65c', 0.55, high + 1.1, front - 0.6).ring(0.105, 0.014, PI * 2, '#d79a12', 0.55, high + 1.1, front - 0.552);
  } else if (path === 'app.example.com') {
    // Two fields of a form, and its button.
    window(-0.42, 1.36, 0.92, 0.24);
    window(-0.42, 0.88, 0.92, 0.24);
    parts.box(0.6, 0.21, 0.08, 0.04, bar, -0.58, 0.42, face + 0.01).box(0.3, 0.035, 0.02, 0.01, '#fff', -0.58, 0.42, face + 0.06);
    parts.rod(0.022, 0.022, 0.42, '#8791b0', -0.7, high + 0.6, front - 0.5).box(0.42, 0.28, 0.2, 0.05, '#4d8bf0', -0.7, high + 0.88, front - 0.5).box(0.05, 0.2, 0.03, 0.01, '#ff6b5e', -0.46, high + 1.0, front - 0.46);
  } else if (path === 'blog.example.com') {
    parts.box(0.95, 0.13, 0.04, 0.02, bar, -0.42, 1.48, face);
    window(-0.42, 1.05, 0.95, 0.45);
    [0.62, 0.48, 0.34].forEach((y, at) => parts.box(at === 2 ? 0.6 : 0.95, 0.055, 0.03, 0.01, shade, at === 2 ? -0.595 : -0.42, y, face));
    // A pencil on the roof.
    parts.rod(0.09, 0.09, 0.75, '#ffd65c', 0.35, high + 0.72, front - 0.6, 0, 0, 0.35).cone(0.09, 0.2, 6, '#ffe6c9', 0.187, high + 1.165, front - 0.6, 0, 0, 0.35).rod(0.092, 0.092, 0.1, '#ff9fb2', 0.48, high + 0.4, front - 0.6, 0, 0, 0.35);
  } else {
    window(-0.76, 0.86, 0.26, 1.08);
    [1.36, 1.12, 0.62, 0.48].forEach((y, at) => parts.box(at % 2 ? 0.4 : 0.56, 0.065, 0.03, 0.01, at ? shade : bar, at % 2 ? -0.18 : -0.1, y, face));
    window(-0.1, 0.88, 0.5, 0.2);
    ['#3f7be0', '#ffd65c', '#ef6f59'].forEach((color, at) => parts.box(0.66 - at * 0.06, 0.13, 0.46, 0.02, color, -0.45 + at * 0.03, high + 0.5 + at * 0.135, front - 0.6, 0, at * 0.25 - 0.2));
  }
  parts.done(body);

  panel(body, 1.34, 0.23, address(path), { bright: true, x: 0.3, y: high + 0.2, z: front + 0.202 });
  const inside = new T.Mesh(new T.PlaneGeometry(0.46, 0.88), glow);
  inside.position.set(DOOR, 0.49, face + 0.045);
  body.add(inside);
  // The door is half open: its frame, two panels, and a knob.
  sculpt().feel(0.4).box(0.03, 0.88, 0.02, 0, '#fff', DOOR, 0.49, face + 0.05).box(0.46, 0.03, 0.02, 0, '#fff', DOOR, 0.62, face + 0.05).feel(1).ball(0.028, 0.028, 0.028, '#ffc93f', DOOR + 0.17, 0.5, face + 0.075).done(body);
  // The light of the windows falls on the pavement.
  shine(root, DOOR, 0.012, front + 0.75, 1.1, 1.3, '#ffb84d', 0.32, -PI / 2);
  shine(root, -0.42, 0.012, front + 0.62, 1.7, 1, '#ffb84d', 0.2, -PI / 2);

  // Plants beside the door.
  const plants = sculpt().feel(0, 0.25).box(1.12, 0.17, 0.26, 0.03, '#a9694b', -0.44, 0.09, front + 0.2).box(1.18, 0.05, 0.31, 0.02, '#c27f5d', -0.44, 0.18, front + 0.2).feel(0, 0.5);
  for (let at = 0; at < 9; at++) {
    const x = -0.92 + at * 0.12;
    plants.ball(0.095, 0.1 + (at % 3) * 0.02, 0.1, at % 2 ? '#4fb583' : '#2f8f64', x, 0.25, front + 0.2);
    if (at % 2 === 0) {
      plants.ball(0.042, 0.042, 0.036, ['#ff8f9f', '#ffd65c', '#fff'][(at / 2) % 3], x + 0.02, 0.33 + (at % 3) * 0.015, front + 0.28).ball(0.016, 0.016, 0.012, '#e8892f', x + 0.02, 0.33 + (at % 3) * 0.015, front + 0.315);
    }
  }
  plants.done(root);

  // A plaster covers the place where the bug came out.
  const plaster = group(body, -0.42, 0.98, face + 0.1);
  const strip = sculpt();
  [0.72, -0.72].forEach((turn, at) => strip.box(0.98, 0.25, 0.04, 0.02, at ? '#ffd9b8' : '#f7c49b', 0, 0, at * 0.03, 0, 0, turn));
  strip.box(0.24, 0.24, 0.05, 0.02, '#fff3e4', 0, 0, 0.045, 0, 0, 0.72).done(plaster);
  plaster.visible = false;

  return { path, root, body, glow, plaster };
}

let halo;

/** A soft light. It is added to what is behind it, also to the page. */
function shine(parent, x, y, z, w, h, color, strength, rx = 0) {
  halo ??= picture(128, 128, (pen, size) => {
    const fade = pen.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
    [[0, 1], [0.25, 0.55], [0.55, 0.16], [1, 0]].forEach(([at, light]) => fade.addColorStop(at, `rgb(${light * 255} ${light * 255} ${light * 255})`));
    pen.fillStyle = fade;
    pen.fillRect(0, 0, size, size);
  });
  const material = new T.MeshBasicMaterial({
    map: halo,
    color: new T.Color(color).multiplyScalar(strength),
    depthWrite: false,
    transparent: true,
    blending: T.CustomBlending,
    blendSrc: T.OneFactor,
    blendDst: T.OneFactor,
    blendSrcAlpha: T.ZeroFactor,
    blendDstAlpha: T.OneFactor,
  });
  const mesh = new T.Mesh(new T.PlaneGeometry(w, h), material);
  mesh.position.set(x, y, z);
  mesh.rotation.x = rx;
  parent.add(mesh);
  return mesh;
}

function lamp(parent, x, z) {
  const IRON = '#2c3c66';
  const post = sculpt().feel(0.6).rod(0.032, 0.045, 1.6, IRON, x, 0.85, z).rod(0.1, 0.13, 0.14, IRON, x, 0.07, z).ring(0.05, 0.02, PI * 2, IRON, x, 0.3, z, PI / 2).ring(0.045, 0.018, PI * 2, IRON, x, 1.5, z, PI / 2);
  post.rod(0.1, 0.06, 0.07, IRON, x, 1.67, z).rod(0.02, 0.19, 0.13, IRON, x, 2.03, z).ball(0.03, 0.045, 0.03, '#ffc93f', x, 2.13, z);
  for (let at = 0; at < 4; at++) {
    const turn = (at * PI) / 2 + PI / 4;
    post.rod(0.01, 0.01, 0.28, IRON, x + Math.cos(turn) * 0.125, 1.83, z + Math.sin(turn) * 0.125);
  }

  post.done(parent);
  const bulb = new T.Mesh(new T.SphereGeometry(0.105, 20, 14), new T.MeshBasicMaterial({ color: '#fff0b8' }));
  bulb.position.set(x, 1.83, z);
  parent.add(bulb);
  shine(parent, x, 1.83, z + 0.16, 1.9, 1.9, '#ffb347', 0.5);
  shine(parent, x, 0.012, z + 0.55, 2, 1.5, '#ffb347', 0.26, -PI / 2);
}

/** A toy pine, made of rounded skirts. */
function tree(parts, x, z, size, color, tip) {
  parts.rod(0.07 * size, 0.09 * size, 0.4 * size, '#7a4f45', x, 0.2 * size, z);
  [0.62, 0.5, 0.36].forEach((wide, at) => {
    const skirt = [[0, 0], [wide - 0.06, 0], [wide, 0.05], [wide - 0.04, 0.13], [wide * 0.3, 0.72 - at * 0.06], [0, 0.8 - at * 0.06]];
    parts.spin(skirt.map(([a, y]) => [a * size, y * size]), at === 2 ? tip : color, x, (0.3 + at * 0.46) * size, z);
  });
}

/** Small things on the pavement: a letter box, a water post, a bench, and a kennel. */
function furniture(world, amount, middle) {
  const between = (at) => (at - middle + 0.5) * STEP;
  const parts = sculpt().feel(0.6);
  parts.rod(0.075, 0.1, 0.34, '#e2402c', between(0) + 0.05, 0.17, 0.42).ball(0.08, 0.07, 0.08, '#ff5c47', between(0) + 0.05, 0.35, 0.42).rod(0.035, 0.035, 0.26, '#ffc93f', between(0) + 0.05, 0.24, 0.42, 0, 0, PI / 2).rod(0.12, 0.12, 0.04, '#b52f1f', between(0) + 0.05, 0.02, 0.42);
  if (amount > 3) {
    const x = between(3);
    parts.box(0.32, 0.44, 0.28, 0.08, '#2f6fe0', x, 0.42, 0.4).box(0.2, 0.03, 0.02, 0, '#17233f', x, 0.52, 0.545).box(0.2, 0.1, 0.012, 0, '#fff', x, 0.38, 0.543).rod(0.03, 0.03, 0.22, '#17233f', x - 0.09, 0.11, 0.4).rod(0.03, 0.03, 0.22, '#17233f', x + 0.09, 0.11, 0.4);
  }

  parts.done(world);
}

/** Far away, the rest of the web: more pages, with a few lights on. */
function skyline(world) {
  const parts = sculpt();
  for (let at = 0; at < 24; at++) {
    const x = -15 + at * 1.3;
    const high = 1.9 + ((at * 7) % 5) * 0.3;
    parts.box(1.18, high, 0.4, 0.04, at % 2 ? '#34508f' : '#3d5c9f', x, high / 2, -6).box(1.18, 0.2, 0.44, 0.04, '#4a6bb3', x, high - 0.08, -6);
    for (let spot = 0; spot < 6; spot++) {
      if ((at * 5 + spot * 3) % 7 < 3) {
        parts.box(0.2, 0.16, 0.04, 0, '#ffe08a', x + ((spot % 2) - 0.5) * 0.5, high - 0.55 - Math.floor(spot / 2) * 0.4, -5.79);
      }
    }
  }
  parts.done(world).castShadow = false;
}

export function makeStage(paths) {
  const world = new T.Scene();
  const middle = (paths.length - 1) / 2;
  const houses = paths.map((path, at) => {
    const house = makeHouse(path);
    house.x = (at - middle) * STEP;
    house.root.position.x = house.x;
    world.add(house.root);
    return house;
  });

  const wide = 40;
  sculpt()
    .feel(0, 0.25)
    .box(wide, 0.3, 3.4, 0, '#2f8f74', 0, -0.17, -1.9)
    .feel(0, 0.18)
    .box(wide, 0.3, 1.9, 0, '#dfe0ea', 0, -0.15, 0.75)
    .box(wide, 0.3, 0.14, 0, '#eef1f8', 0, -0.13, 1.72)
    .box(wide, 0.3, 4, 0, '#2b3a63', 0, -0.28, 3.7)
    .done(world).castShadow = false;
  // The joints of the pavement, and the line on the road.
  const lines = sculpt();
  for (let x = -14; x <= 14; x += 0.7) {
    lines.box(0.025, 0.012, 1.86, 0, '#a7b0cb', x, 0.002, 0.72);
  }
  lines.box(wide, 0.012, 0.025, 0, '#a7b0cb', 0, 0.002, 0.72);
  for (let x = -13; x <= 13; x += 1.6) {
    lines.box(0.8, 0.012, 0.08, 0, '#ffd65c', x, -0.122, 2.6);
  }
  lines.done(world).castShadow = false;

  skyline(world);
  furniture(world, paths.length, middle);
  const green = sculpt().feel(0, 0.4);
  for (let at = 0; at <= paths.length; at++) {
    const x = (at - middle - 0.5) * STEP;
    lamp(world, x, -0.02);
    tree(green, x, -1.5, at % 2 ? 1.75 : 1.45, at % 2 ? '#1f7d68' : '#2a9077', at % 2 ? '#2f9a80' : '#3fae91');
  }
  [-9.2, -8.1, 8.2, 9.4].forEach((x, at) => tree(green, x, -0.9 - (at % 2) * 0.5, 1.5 + (at % 2) * 0.4, '#1f7d68', '#2f9a80'));
  green.done(world);

  // Light of the evening: blue from the sky, warm and low from the left.
  const sun = new T.DirectionalLight('#ffe0bb', 2.7);
  sun.position.set(-6, 8, 10);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  Object.assign(sun.shadow.camera, { left: -10, right: 10, top: 6, bottom: -4, near: 2, far: 28 });
  sun.shadow.normalBias = 0.02;
  sun.shadow.radius = 3;
  const rim = new T.DirectionalLight('#8fb4ff', 1.2);
  rim.position.set(6, 5, -5);
  world.add(new T.HemisphereLight('#c9d6ff', '#8f7fb5', 1.75), sun, rim);

  return { world, houses };
}
