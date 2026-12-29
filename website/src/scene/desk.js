import * as T from 'three';
import { moving } from '../lib/motion';
import { makeBug, makePatch, makePlaster, makePointer, pawParts } from './actors.js';
import { makeCounter } from './counter.js';
import { drop, group, sculpt } from './kit.js';
import { makeLoop } from './loop.js';
import { makeView, pinView } from './view.js';

const PI = Math.PI;
const COLORS = ['#3f86f5', '#ff6f59', '#22b07a', '#8a6cf0', '#ff9d1f'];
const between = (low, high) => low + Math.random() * (high - low);
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
const ease = (from, to, rate, dt) => to + (from - to) * Math.exp(-rate * dt);

/**
 * Patch, the counter, the pointers and the bug stand on the real page: the plane z = 0 is the window in the HTML.
 * `parts` are the elements of the page that the scene looks at. One unit is `unit` pixels.
 */
export function startDesk({ canvas, labels, browser, word, broke }, first) {
  const view = makeView(canvas);
  const world = new T.Scene();
  let place;
  let clock = 0;
  let count = first;
  let pressed = 9;
  let alarm = false;
  let guests = [];
  let painted = 0;
  let bug = null;
  let stuck = 9;
  const eye = { x: 0, y: 0, until: 0, atX: 0, atY: 0 };

  const sun = new T.DirectionalLight('#fff2dc', 2.7);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.normalBias = 0.02;
  sun.shadow.radius = 4;
  const rim = new T.DirectionalLight('#ffe9b0', 1.1);
  world.add(new T.HemisphereLight('#ffffff', '#ffe9c0', 1.9), sun, sun.target, rim, rim.target);

  // The window hides what is behind it, and catches the shadow of what is in front. So does the wall behind Patch.
  const sheet = new T.PlaneGeometry(1, 1);
  const hide = new T.Mesh(sheet, new T.MeshBasicMaterial({ colorWrite: false }));
  hide.renderOrder = -1;
  const catches = (opacity) => {
    const mesh = new T.Mesh(sheet, new T.ShadowMaterial({ color: '#2a1a4a', opacity, depthWrite: false }));
    mesh.receiveShadow = true;
    return mesh;
  };
  const front = catches(0.3);
  const wall = catches(0.16);
  world.add(hide, front, wall);

  const post = group(world);
  const patch = makePatch();
  patch.root.scale.setScalar(2.2);
  patch.root.position.set(-1.35, -1.3, -1.55);
  post.add(patch.root);
  const counter = makeCounter();
  counter.root.position.set(1.62, 0, -0.12);
  post.add(counter.root);

  const paw = group(post, -2.35, 0.03, 0.05);
  pawParts(sculpt().feel(0.1), 0, 0, 0).rod(0.2, 0.22, 0.7, '#fffaf2', 0, -0.2, -0.32, 0.5).done(paw);

  // The arm goes from behind the window, over the corner of the counter, to its button.
  const arm = group(post, 0, 0, 0);
  const way = new T.CatmullRomCurve3([[-0.3, -0.7, -0.9], [-0.22, 0.6, -0.85], [-0.02, 1.62, -0.7], [0.42, 2.22, -0.55], [0.8, 2.26, -0.48]].map((at) => new T.Vector3(...at)));
  pawParts(sculpt().feel(0.1).add(new T.TubeGeometry(way, 40, 0.19, 18), '#fffaf2'), 0.9, 2.2, -0.42).done(arm);

  const plaster = makePlaster();
  plaster.visible = false;
  world.add(plaster);

  // ---- The layout ----

  /** Where an element is in the scene. Both are measured now, because the page scrolls. */
  function spot(element, unit = place.unit) {
    const box = canvas.getBoundingClientRect();
    const own = element.getBoundingClientRect();
    return { x: (own.left - box.left) / unit, y: (box.top - own.top) / unit, w: own.width / unit, h: own.height / unit };
  }

  function measure() {
    const { width, height } = canvas.getBoundingClientRect();
    const small = width < 832;
    const unit = small ? clamp(width / 6.1, 58, 76) : 100;
    const frame = spot(browser, unit);
    place = { unit, small, frame, w: width / unit, h: height / unit };
    view.resize(width, height, unit);
    pinView(view, width, height, unit, place.h / 2 + 0.6);
    post.position.set(frame.x + frame.w / 2 - (small ? 0.36 : 0.1), frame.y, 0);
    post.scale.setScalar(small ? 0.92 : 1);
    for (const mesh of [hide, front]) {
      mesh.scale.set(frame.w, frame.h, 1);
      mesh.position.set(frame.x + frame.w / 2, frame.y - frame.h / 2, mesh === hide ? -0.004 : 0);
    }

    wall.scale.set(place.w * 2, 8, 1);
    wall.position.set(place.w / 2, frame.y, -2.7);
    const middle = place.w / 2;
    sun.position.set(middle - 5, frame.y + 6.5, 9);
    sun.target.position.set(middle, frame.y - 1.6, 0);
    rim.position.set(middle + 6, frame.y + 5, -4);
    rim.target.position.set(middle, frame.y, 0);
    const reach = place.w / 2 + 1;
    Object.assign(sun.shadow.camera, { left: -reach, right: reach, top: 6, bottom: -6, near: 1, far: 24 });
    sun.shadow.camera.updateProjectionMatrix();
  }

  // ---- The visitors ----

  /** A pointer comes in, looks around, and leaves. `counted` is called when it passes the edge of the window. */
  function visit(name, counted) {
    const { frame } = place;
    const side = painted % 2 ? 1 : -1;
    const middle = frame.x + frame.w / 2;
    const edge = middle + (side * frame.w) / 2;
    const model = makePointer(COLORS[painted++ % COLORS.length]);
    const label = document.createElement('span');
    label.className = 'pointer-name';
    label.textContent = name;
    labels.append(label);
    world.add(model);
    // They stop beside the text, on the side where they came in, so that they never stand on the words or the buttons.
    const title = spot(word);
    const inset = place.small ? [0.01, 0.05] : [0.03, 0.2];
    const spots = [0, 1].map((at) => {
      const from = frame.w * between(...inset);
      return { x: side < 0 ? frame.x + from : frame.x + frame.w - from - (place.small ? 0.35 : 1), y: title.y - title.h - 0.05 - ((painted * 0.37 + at * 0.5) % 1) };
    });
    const y = frame.y - between(0.8, 3.4);
    guests.push({ model, label, side, edge, counted, spots, x: edge + side * between(1.2, 2), y: y + between(-0.8, 0.8), z: 0.5, vx: 0, vy: 0, wait: 0, click: 9});
  }

  function moveGuest(one, dt) {
    const goal = one.spots[0] ?? { x: one.edge + one.side * 3, y: one.y - 0.01 };
    one.click += dt;
    if (one.wait > 0) {
      one.wait -= dt;
      if (one.wait <= 0) {
        one.spots.shift();
      }
    }

    // A spring that does not swing: it starts softly, and also stops softly.
    const stiff = one.spots.length ? 13 : 5;
    const push = 2 * Math.sqrt(stiff);
    one.vx += ((goal.x - one.x) * stiff - one.vx * push) * dt;
    one.vy += ((goal.y - one.y) * stiff - one.vy * push) * dt;
    one.vx = clamp(one.vx, -7, 7);
    one.x += one.vx * dt;
    one.y += one.vy * dt;
    if (one.counted && (one.edge - one.x) * one.side > 0) {
      one.counted();
      one.counted = null;
      Object.assign(eye, { guest: one, until: clock + 2.4 });
    }

    if (one.spots.length && one.wait <= 0 && Math.hypot(goal.x - one.x, goal.y - one.y) < 0.05) {
      one.wait = between(0.6, 1.5);
      one.click = Math.random() < 0.6 ? 0 : 9;
      if (one.click === 0) {
        ring(one);
      }
    }

    const dip = one.click < 0.3 ? Math.sin((one.click / 0.3) * PI) : 0;
    one.z = ease(one.z, 0.2 + Math.min(0.25, Math.hypot(one.vx, one.vy) * 0.06), 8, dt);
    one.model.position.set(one.x, one.y, one.z - dip * 0.17);
    one.model.rotation.set(-0.28 - dip * 0.15 - one.vy * 0.04, clamp(one.vx * 0.09, -0.6, 0.6), clamp(-one.vx * 0.05, -0.35, 0.35));
    const { unit } = place;
    one.label.style.transform = `translate(${((one.x + 0.26) * unit).toFixed(1)}px, ${((-one.y + 0.46) * unit).toFixed(1)}px)`;
    if (one.spots.length || Math.abs(one.x - one.edge) < 1.6 || (one.edge - one.x) * one.side > 0) {
      return true;
    }

    leave(one);
    return false;
  }

  function leave(one) {
    one.counted?.();
    one.label.remove();
    drop(one.model);
  }

  function ring({ x, y }) {
    if (!moving()) {
      return;
    }

    const made = document.createElement('i');
    made.className = 'pointer-ring';
    made.style.cssText = `left:${x * place.unit}px;top:${-y * place.unit}px`;
    made.addEventListener('animationend', () => made.remove());
    labels.append(made);
  }

  // ---- The bug and the plaster ----

  /** The bug drops out of the word and runs to the list of errors. Resolves when it is there. */
  function release() {
    alarm = true;
    plaster.visible = false;
    const model = makeBug();
    // The page is a wall: the bug walks on it with its legs to the page.
    const stand = group(world);
    model.root.rotation.x = PI / 2;
    stand.add(model.root);
    return new Promise((done) => {
      bug = { model, stand, done, age: 0, step: 0, turn: 0, flat: 0 };
      start();
    });
  }

  function moveBug(dt) {
    bug.age += dt;
    const { stand, model } = bug;
    const [text, list] = [spot(word), spot(broke)];
    const from = { x: text.x + text.w * 0.5, y: text.y - text.h * 0.55 };
    const to = { x: list.x + list.w - (place.small ? 0.75 : 1), y: list.y - (place.small ? 0.78 : 0.82) };
    const t = clamp((bug.age - 0.35) / 1.7, 0, 1);
    const soft = t * t * (3 - 2 * t);
    const wiggle = Math.sin(t * PI * 3) * 0.32 * (1 - t);
    const x = from.x + (to.x - from.x) * soft + wiggle;
    const y = from.y + (to.y - from.y) * soft;
    if (t > 0 && t < 1) {
      bug.turn = ease(bug.turn, Math.atan2(x - stand.position.x, stand.position.y - y), 14, dt);
      bug.step += dt * 30;
    }

    const born = clamp(bug.age / 0.35, 0, 1);
    stand.position.set(x, y, Math.sin(born * PI) * 0.5);
    stand.scale.setScalar(Math.max(0.01, born) * (place.small ? 1.25 : 1.2));
    if (t === 1) {
      // It lies on its back now, and only its legs move.
      bug.flat = Math.min(1, bug.flat + dt * 5);
      stand.rotation.y = bug.flat * PI;
      stand.position.z = Math.sin(bug.flat * PI) * 0.4 + bug.flat * 0.46;
      bug.turn = ease(bug.turn, 0.35 + Math.sin(clock * 2.2) * 0.14, 6, dt);
      bug.step += dt * 9;
      bug.done?.();
      bug.done = null;
    }

    stand.rotation.z = bug.turn;
    model.legs.forEach((leg, at) => {
      leg.rotation.x = Math.sin(bug.step + at * 2.1) * 0.55;
    });
  }

  function fix() {
    alarm = false;
    if (bug) {
      drop(bug.stand);
      bug = null;
    }

    stuck = 0;
    plaster.visible = true;
    start();
  }

  function movePlaster(dt) {
    stuck += dt;
    const own = spot(word);
    const t = clamp(stuck / 0.42, 0, 1);
    const fall = (1 - t) ** 2;
    const size = own.h * 0.85 * (1 + (t === 1 ? Math.exp(-(stuck - 0.42) * 9) * Math.sin((stuck - 0.42) * 26) * 0.12 : 0));
    plaster.scale.setScalar(size);
    plaster.position.set(own.x + own.w + own.h * 0.14 - fall * 1.6, own.y - own.h * 0.14 + fall * 1.2, 0.015 + fall * 4.5);
    plaster.rotation.set(-fall * 1.1, fall * 0.8, fall * 2.4 - 0.05);
  }

  // ---- Patch ----

  function press(value) {
    count = value;
    pressed = 0;
    start();
  }

  /** The visitor's own pointer, in pixels of the window of the browser. */
  function look(clientX, clientY) {
    const box = canvas.getBoundingClientRect();
    Object.assign(eye, { guest: null, until: clock + 2.5, atX: (clientX - box.left) / place.unit, atY: (box.top - clientY) / place.unit });
  }

  function movePatch(dt) {
    pressed += dt;
    const guest = eye.guest;
    const [atX, atY] = guest ? [guest.x, guest.y] : [eye.atX, eye.atY];
    const seen = clock < eye.until;
    const x = post.position.x + patch.root.position.x;
    const y = post.position.y + 0.65;
    eye.x = ease(eye.x, seen ? clamp((atX - x) / 5, -1, 1) : Math.sin(clock * 0.5) * 0.25, 7, dt);
    eye.y = ease(eye.y, seen ? clamp((atY - y) / 3.5, -1, 0.6) : -0.15, 7, dt);
    const { head, looks, ears, brows, cap, mouth, body } = patch;
    head.rotation.y = eye.x * 0.55;
    head.rotation.x = -eye.y * 0.2 + 0.04;
    head.rotation.z = -eye.x * 0.08 + Math.sin(clock * 0.9) * 0.02;
    const hop = alarm ? Math.abs(Math.sin(clock * 7)) * 0.025 : 0;
    body.position.y = Math.sin(clock * 2.1) * 0.008 + hop;
    patch.up = ease(patch.up ?? 0, alarm ? 1 : 0, 9, dt);
    ears.forEach((ear, at) => {
      ear.rotation.z = (at ? 1 : -1) * (0.05 + patch.up * 0.75 + Math.sin(clock * 1.6 + at) * 0.03);
    });
    brows.forEach((brow, at) => {
      brow.position.y = 0.135 + patch.up * 0.03;
      brow.rotation.z = (at ? -1 : 1) * patch.up * 0.35;
    });
    cap.position.y = 0.27 + patch.up * 0.05;
    mouth.scale.y = 0.85 + patch.up * 0.4;
    const happy = stuck < 1.8 && plaster.visible;
    const blink = happy || clock % 3.7 < 0.13;
    looks.open.visible = !blink;
    looks.shut.visible = blink;

    const down = pressed < 0.26 ? Math.sin((pressed / 0.26) * PI) : 0;
    counter.plunger.position.y = 1.62 - down * 0.17;
    arm.position.y = -down * 0.17;
    counter.root.rotation.z = -down * 0.008;
  }

  // ---- Running ----

  function tick(dt) {
    clock += dt;
    guests = guests.filter((one) => moveGuest(one, dt));
    if (bug) {
      moveBug(dt);
    }

    if (plaster.visible) {
      movePlaster(dt);
    }

    movePatch(dt);
    counter.show(count, 1 - Math.exp(-13 * dt));
  }

  const draw = () => view.draw(world);

  function rest() {
    pressed = stuck = 9;
    patch.up = alarm ? 1 : 0;
    counter.show(count, 1);
    if (bug) {
      Object.assign(bug, { age: 9, flat: 1, turn: 0.35 });
    }

    labels.querySelectorAll('.pointer-ring').forEach((one) => one.remove());
    tick(0);
    draw();
  }

  function start() {
    if (!update()) {
      rest();
    }
  }

  measure();
  counter.show(count, 1);
  tick(0);
  draw();
  const update = makeLoop({ element: canvas, view, measure, tick, draw, rest });
  new ResizeObserver(() => {
    measure();
    tick(0);
    draw();
  }).observe(canvas);

  return {
    visit,
    press,
    look,
    release,
    fix,
    /** The motion was paused: the pointers that are still on the page would only stand in the way. */
    clear() {
      guests.forEach(leave);
      guests = [];
      draw();
    },
  };
}
