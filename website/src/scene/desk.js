import * as T from 'three';
import { CRACK } from '../lib/crack.ts';
import { moving } from '../lib/motion';
import { makeBug, makePlaster, makePointer } from './actors.js';
import { makeCounter } from './counter.js';
import { makeDust } from './dust.js';
import { drop, group, sculpt } from './kit.js';
import { makeLoop } from './loop.js';
import { makePatch } from './patch.js';
import { makeHammer, makeVacuum, SHOULDERED, swing } from './tools.js';
import { makeView, pinView } from './view.js';
import { makeWreck } from './wreck.js';

const PI = Math.PI;
// Dark and strong, so that they stand out on the white page, on the blue frame, and on the yellow wall.
const COLORS = ['#e11d48', '#7c3aed', '#0b7a53', '#c2410c', '#1d4ed8', '#be1e8c', '#0e7490', '#4d6b0a'];
/** How deep the window is. Patch and the counter stand on its top. */
const DEEP = 1.25;
/** Where the name of a visitor starts, from the pointer. */
const LABEL = 0.26;
/** So many visitors can wait for a free place. */
const QUEUE = 12;
/** The steps of a repair, in seconds. */
const HIT = 0.55;
const BONK = 0.42;
const BLOWS = [0.95, 1.4, 1.85];
const between = (low, high) => low + Math.random() * (high - low);
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
const pick = (list) => list[Math.floor(Math.random() * list.length)];
const ease = (from, to, rate, dt) => to + (from - to) * Math.exp(-rate * dt);
/** From 0 to 1 while `time` goes from `from` to `to`, with a soft start and end. */
const during = (time, from, to) => {
  const t = clamp((time - from) / (to - from), 0, 1);
  return t * t * (3 - 2 * t);
};

/**
 * Patch and the counter stand on the real page: the plane z = 0 is the window in the HTML. A bug can break the corner
 * of that window, and Patch repairs it. `browser`, `bar` and `word` are the elements of the page that the scene looks
 * at, and `bark` is what Patch says. One unit is `unit` pixels.
 */
export function startDesk({ canvas, labels, browser, bar, word, bark }, first) {
  const view = makeView(canvas);
  const world = new T.Scene();
  let place;
  let clock = 1;
  let count = first;
  let pressed = 9;
  let guests = [];
  let waiting = [];
  let job = null;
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
  const hide = new T.Mesh(new T.BufferGeometry(), new T.MeshBasicMaterial({ colorWrite: false }));
  hide.renderOrder = -1;
  const catches = (shape, opacity) => {
    const mesh = new T.Mesh(shape, new T.ShadowMaterial({ color: '#2a1a4a', opacity, depthWrite: false }));
    mesh.receiveShadow = true;
    return mesh;
  };
  const front = catches(hide.geometry, 0.3);
  const wall = catches(new T.PlaneGeometry(1, 1), 0.16);
  world.add(hide, front, wall);

  // The top of the window is the floor.
  const floor = group(world);
  const plank = sculpt().feel(0.6).box(1, 0.5, DEEP, 0, '#4a86f6', 0.5, -0.25, -DEEP / 2 - 0.006).done(floor);
  const ends = [0, 1].map(() => sculpt().feel(0.6).rod(0.08, 0.08, DEEP, '#4a86f6', 0, -0.08, -DEEP / 2 - 0.006, PI / 2).done(floor));

  floor.children.forEach((part) => (part.castShadow = false));

  const patch = makePatch();
  world.add(patch.root);
  const hammer = makeHammer(patch.hands[0]);
  const vacuum = makeVacuum(patch.root);
  vacuum.root.position.set(0, 0, 0.6);
  const dog = { x: 0, turn: 0, stride: 0, speed: 0 };
  const counter = makeCounter();
  world.add(counter.root);
  const wreck = makeWreck(world);
  const dust = makeDust(world);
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
    // A repair and the visitors belong to the old size, so they end before it changes.
    if (place && canvas.clientWidth !== place.wide) {
      clearGuests();
      if (job) {
        complete();
      }
    }

    const { width, height } = canvas.getBoundingClientRect();
    const small = width < 832;
    const unit = small ? clamp(width / 6.1, 58, 76) : 100;
    const frame = spot(browser, unit);
    const right = frame.x + frame.w;
    const size = small ? 0.72 : 1;
    place = { unit, small, frame, size, right, w: width / unit, h: height / unit, wide: canvas.clientWidth };
    // Where Patch and the counter stand, and the free place for the pieces beside the hole.
    place.home = small ? frame.x + frame.w * 0.52 : frame.x + frame.w / 2 + 0.45;
    place.end = right - 1.5 * size;
    place.pieces = [place.end - (small ? 0.95 : 1.9), place.end - 0.2];
    view.resize(width, height, unit);
    pinView(view, width, height, unit, place.h / 2 + 0.6);
    patch.root.scale.setScalar(small ? 1.2 : 1.42);
    counter.root.scale.setScalar(small ? 0.62 : 0.82);
    counter.root.position.set(place.home - (small ? 1.68 : 2.12), frame.y, -0.38);
    wreck.root.position.set(right, frame.y, 0);
    wreck.root.scale.setScalar(size);
    wreck.paint(bar.getBoundingClientRect().height / unit / size);
    cutWindow();
    if (!job) {
      dog.x = place.home;
    }

    // The text that the pointers of the visitors stay away from.
    const lead = spot(browser.querySelector('.lead'), unit);
    place.text = [lead.x, lead.x + lead.w];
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

  /** The window with all four corners, or without the one that broke off. */
  function cutWindow() {
    const { frame, size, right, end } = place;
    const hole = wreck.hole.visible;
    const shape = new T.Shape();
    shape.moveTo(frame.x, frame.y);
    if (hole) {
      CRACK.forEach(([x, y]) => shape.lineTo(right + x * size, frame.y + y * size));
    } else {
      shape.lineTo(right, frame.y);
    }

    shape.lineTo(right, frame.y - frame.h);
    shape.lineTo(frame.x, frame.y - frame.h);
    hide.geometry.dispose();
    hide.geometry = front.geometry = new T.ShapeGeometry(shape);
    hide.position.z = -0.004;
    const long = (hole ? end : right - 0.08) - frame.x - 0.08;
    plank.position.set(frame.x + 0.08, frame.y, 0);
    plank.scale.x = long;
    ends[0].position.set(frame.x + 0.08, frame.y, 0);
    ends[1].position.set(right - 0.08, frame.y, 0);
    ends[1].visible = !hole;
  }

  // ---- The visitors ----

  /**
   * A pointer comes in, looks around, and leaves. `counted` is called when it passes the edge of the window. The side,
   * the way, the color and the time are different for each one.
   */
  function visit({ city, flag }, counted) {
    const label = document.createElement('span');
    label.className = 'pointer-name';
    const picture = new Image(20, 20);
    picture.src = flag;
    label.append(picture, city);
    labels.append(label);
    waiting.push({ label, counted, wide: label.offsetWidth / place.unit });
    label.hidden = true;
    if (waiting.length > QUEUE) {
      dismiss(waiting.shift());
    }
  }

  function dismiss({ label, counted }) {
    label.remove();
    counted();
  }

  /**
   * The places where a pointer with a name of this width can stop: beside the text, or beside Patch when the text needs
   * the room. `rows` has a height for each pointer, so that no name covers another one.
   */
  function areas(wide) {
    const { frame, small, text, right, home, w } = place;
    const title = spot(word);
    const rows = [0, 0.38, 0.76].map((down) => title.y - title.h - down);
    const beside = [
      { side: -1, from: frame.x + 0.24, to: text[0] - wide - LABEL - 0.1, rows, aside: LABEL },
      { side: 1, from: text[1] + 0.15, to: Math.min(right - 1.3, w - wide - LABEL - 0.06), rows, aside: LABEL },
    ].filter(({ from, to }) => !small && from <= to);
    if (beside.length) {
      return beside;
    }

    const to = right - 0.35;
    return [{ side: 1, from: Math.min(to, home + 0.8 + wide), to, rows: [0.86, 1.21, 1.56, 1.91].map((up) => frame.y + up), aside: -wide - 0.08 }];
  }

  /** Lets a waiting visitor in. False when all places are taken. */
  function enter({ label, counted, wide }) {
    const free = areas(wide).flatMap(({ rows, ...area }) => rows.map((row, lane) => ({ ...area, row, lane })))
      .filter(({ side, lane }) => !guests.some((one) => one.side === side && one.lane === lane));
    if (!free.length) {
      return false;
    }

    const { side, from, to, row, lane, aside } = pick(free);
    const { frame, small } = place;
    const edge = side < 0 ? frame.x : place.right;
    const used = guests.map(({ color }) => color);
    const color = pick(COLORS.filter((one) => !used.includes(one))) ?? pick(COLORS);
    const model = makePointer(color);
    model.scale.setScalar(small ? 0.8 : 0.65);
    world.add(model);
    const one = {
      model, color, label, side, edge, counted, lane, row, aside,
      spots: Array.from({ length: pick([1, 2, 2, 3]) }, () => ({ x: between(from, to), y: row })),
      x: edge + side * between(1.2, 2.2), y: row + between(-1.2, 1.2), z: 0.5,
      vx: 0, vy: 0, wait: 0, click: 9, hurry: between(0.7, 1.5), exit: between(-1.5, 1.5),
    };
    moveGuest(one, 0);
    guests.push(one);
    return true;
  }

  /** All visitors go at once, and are counted. */
  function clearGuests() {
    guests.forEach(leave);
    waiting.forEach(dismiss);
    guests = [];
    waiting = [];
  }

  function moveGuest(one, dt) {
    const goal = one.spots[0] ?? { x: one.edge + one.side * 3, y: one.y + one.exit };
    one.click += dt;
    if (one.wait > 0) {
      one.wait -= dt;
      if (one.wait <= 0) {
        one.spots.shift();
      }
    }

    // A spring that does not swing: it starts softly, and also stops softly.
    const stiff = (one.spots.length ? 11 : 5) * one.hurry;
    const push = 2 * Math.sqrt(stiff);
    one.vx += ((goal.x - one.x) * stiff - one.vx * push) * dt;
    // It finds its row early, and then comes along it.
    const rise = one.spots.length ? 3 : 1;
    one.vy += ((goal.y - one.y) * stiff * rise - one.vy * push * Math.sqrt(rise)) * dt;
    one.vx = clamp(one.vx, -7, 7);
    one.x += one.vx * dt;
    one.y += one.vy * dt;
    if (one.counted && (one.edge - one.x) * one.side > 0) {
      one.counted();
      one.counted = null;
      Object.assign(eye, { guest: one, until: clock + 2.4 });
    }

    if (one.spots.length && one.wait <= 0 && Math.hypot(goal.x - one.x, goal.y - one.y) < 0.05) {
      one.wait = between(0.4, 2.2);
      one.click = Math.random() < 0.5 ? 0 : 9;
      if (one.click === 0) {
        ring(one);
      }
    }

    const dip = one.click < 0.3 ? Math.sin((one.click / 0.3) * PI) : 0;
    one.z = ease(one.z, 0.2 + Math.min(0.25, Math.hypot(one.vx, one.vy) * 0.06), 8, dt);
    one.model.position.set(one.x, one.y, one.z - dip * 0.17);
    one.model.rotation.set(-0.28 - dip * 0.15 - one.vy * 0.04, clamp(one.vx * 0.09, -0.6, 0.6), clamp(-one.vx * 0.05, -0.35, 0.35));
    const { unit } = place;
    // The name shows only in its own row, so that it never covers another one.
    one.label.hidden = Math.abs(one.y - one.row) > 0.03;
    one.label.style.transform = `translate(${((one.x + one.aside) * unit).toFixed(1)}px, ${((-one.y + 0.16) * unit).toFixed(1)}px)`;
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

  function ring({ x, y, color }) {
    if (!moving()) {
      return;
    }

    const made = document.createElement('i');
    made.className = 'pointer-ring';
    made.style.cssText = `left:${x * place.unit}px;top:${-y * place.unit}px;border-color:${color}`;
    made.addEventListener('animationend', () => made.remove());
    labels.append(made);
  }

  // ---- The bug breaks the window ----

  /**
   * A bug falls on the corner of the window, and Patch repairs it. `tell` hears each step: `broke`, `caught`, `cleaned`
   * and `fixed`. The page itself takes its corner away at `broke`, and gets it back at `fixed`. Returns false when
   * nothing moves now: the window then stays broken until `fix()`.
   */
  function smash(tell) {
    const model = makeBug();
    model.root.scale.setScalar(place.small ? 1.2 : 1.55);
    world.add(model.root);
    plaster.visible = false;
    job = { tell, bug: { model, ...bugSpots(), flat: 0, pull: 0, step: 0 }, phase: 'fall', time: 0 };
    if (update()) {
      return true;
    }

    breakWindow();
    wreck.shards.forEach((one) => (one.age = one.time));
    go('hold');
    rest();
    return false;
  }

  function fix() {
    if (job?.phase === 'hold') {
      finish();
      start();
    }
  }

  /** The bug comes from the upper right, hits the corner, and lands beside the hole. */
  function bugSpots() {
    const { right, frame, size, pieces } = place;
    return { from: [right + 1.6, frame.y + 4.4, 1.6], hit: [right - 0.7 * size, frame.y - 0.35 * size, 0.1], land: [pieces[0] + (pieces[1] - pieces[0]) * 0.42, frame.y, -0.42] };
  }

  function go(phase) {
    job.phase = phase;
    job.time = 0;
    job.blows = 0;
  }

  function comic(text, x, y) {
    if (!moving()) {
      return;
    }

    const made = document.createElement('b');
    made.className = 'comic';
    made.textContent = text;
    made.style.cssText = `left:${x * place.unit}px;top:${-y * place.unit}px`;
    made.addEventListener('animationend', () => made.remove());
    labels.append(made);
  }

  function breakWindow() {
    const { frame, pieces } = place;
    const [x, y] = job.bug.hit;
    job.broke = true;
    wreck.hole.visible = true;
    cutWindow();
    const local = (value) => (value - wreck.root.position.x) / place.size;
    wreck.burst(local(pieces[0]), local(pieces[1]), -0.2 / place.size, -0.85 / place.size);
    dust.puff(x, y, 0.25, 12);
    dust.puff(x, y, 0.3, 7, true);
    comic('Crash!', x - 0.7, frame.y + 0.75);
    job.tell('broke', place.unit * place.size);
  }

  function moveBug(dt) {
    const { bug, phase, time } = job;
    const { root, body, legs } = bug.model;
    if (!root.visible) {
      return;
    }

    let [x, y, z] = bug.land;
    let roll = 0;
    if (phase === 'fall' && time < HIT) {
      const t = time / HIT;
      [x, y, z] = bug.from.map((value, axis) => value + (bug.hit[axis] - value) * t);
      roll = time * 14;
    } else if (phase === 'fall' && time < HIT + 0.65) {
      const t = (time - HIT) / 0.65;
      [x, y, z] = bug.hit.map((value, axis) => value + (bug.land[axis] - value) * t);
      y += Math.sin(t * PI) * 1.1;
      roll = (1 - t) * PI * 2;
    } else if (!bug.flat) {
      // It stands there and laughs.
      y += Math.abs(Math.sin(clock * 11)) * 0.05;
      bug.step += dt * 16;
    }

    if (bug.pull) {
      bug.pull = Math.min(1, bug.pull + dt * 2.6);
      const mouth = mouthSpot();
      const share = bug.pull ** 2;
      [x, y, z] = [x + (mouth.x - x) * share, y + (mouth.y - y) * share + Math.sin(bug.pull * PI) * 0.15, z + (mouth.z - z) * share];
      root.visible = bug.pull < 1;
    }

    const size = (place.small ? 1.2 : 1.55) * (1 - bug.pull * 0.8);
    root.position.set(x, y, z);
    root.rotation.set(0, -0.55, 0);
    body.rotation.z = roll + (bug.flat ? 0 : Math.sin(clock * 11) * 0.06);
    root.scale.set(size * (1 + bug.flat * 0.2), size * (1 - bug.flat * 0.82), size * (1 + bug.flat * 0.2));
    legs.forEach((leg, at) => {
      leg.rotation.x = Math.sin(bug.step + at * 2.1) * 0.5;
    });
  }

  const mouthAt = new T.Vector3();
  function mouthSpot() {
    return vacuum.root.getWorldPosition(mouthAt).add({ x: 0.12, y: 0.08, z: 0.05 });
  }

  /** Moves Patch along the top of the window. True when Patch is there. */
  function runTo(x, speed, dt) {
    const way = x - dog.x;
    if (Math.abs(way) <= speed * dt) {
      dog.x = x;
      return true;
    }

    dog.speed = speed;
    dog.x += Math.sign(way) * speed * dt;
    dog.goal = Math.sign(way) * 1.05;
    return false;
  }

  /** One step of the repair. Returns the pose of Patch. */
  function work(dt) {
    const { bug, tell } = job;
    const { frame, end, pieces, size } = place;
    const before = job.time;
    job.time += dt;
    const { time } = job;
    const passed = (moment) => before < moment && time >= moment;
    const beside = bug.land[0] - (place.small ? 0.62 : 0.82);

    if (job.phase === 'fall') {
      if (passed(HIT)) {
        breakWindow();
      }

      if (time > HIT + 0.75) {
        hammer.root.visible = true;
        go('run');
      }

      return { alarm: 1, lookX: 1, lookY: time < HIT ? 0.7 : 0 };
    }

    if (job.phase === 'run') {
      patch.reach(0, ...SHOULDERED);
      if (runTo(beside, 3.6, dt)) {
        go('bonk');
      }

      return { alarm: 1, lookX: 0.3, lookY: -0.2 };
    }

    if (job.phase === 'bonk') {
      dog.goal = 1.05;
      if (passed(BONK)) {
        bug.flat = 1;
        dust.puff(bug.land[0], frame.y + 0.1, bug.land[2] + 0.3, 8, true);
        comic('Bonk!', bug.land[0] + 0.1, frame.y + 0.95);
        tell('caught');
      }

      if (time > 1.15) {
        hammer.root.visible = false;
        vacuum.root.visible = true;
        vacuum.fill(0, 0);
        dust.puff(dog.x + 0.6, frame.y + 0.15, -0.1, 5);
        go('clean');
      }

      return { alarm: time < BONK ? 1 : 0, happy: time > 0.65 ? 0.4 : 0, lookY: -0.3, ...swing(patch, hammer, time / BONK) };
    }

    if (job.phase === 'clean') {
      // First to the left end of the pieces, and then slowly to the hole.
      const reach = 0.6 * patch.root.scale.x;
      job.back ??= Math.min(dog.x, pieces[0] - reach);
      const there = end - reach - 0.12;
      const back = during(time, 0.05, 0.5);
      const on = during(time, 0.6, 2.5);
      const old = dog.x;
      job.start ??= dog.x;
      dog.x = job.start + (job.back - job.start) * back + (there - job.back) * on;
      dog.speed = Math.abs(dog.x - old) / Math.max(dt, 0.001);
      dog.goal = 1.05;
      const hum = Math.sin(clock * 60);
      patch.reach(0, [-0.07, 0.53 + hum * 0.004, 0.33], [0.5, 0, 0]);
      patch.reach(1, [0.07, 0.64 + hum * 0.004, 0.27], [0.5, 0, 0]);
      const mouth = mouthSpot();
      const near = (x) => time > 0.55 && x - mouth.x < 0.42;
      const local = wreck.root.worldToLocal(mouth.clone());
      wreck.shards.forEach((one) => {
        if (!one.lost && !one.pull && one.age > one.time && near(one.mesh.position.x * size + wreck.root.position.x)) {
          one.pull = 0.01;
          job.full = (job.full ?? 0) + 1;
        }
      });
      job.mouth = local;
      if (!bug.pull && near(bug.land[0])) {
        bug.pull = 0.01;
        job.full = (job.full ?? 0) + 2;
      }

      job.shown = ease(job.shown ?? 0, (job.full ?? 0) / 10, 6, dt);
      vacuum.fill(job.shown, hum);
      if (time > 3) {
        clean();
        dust.puff(dog.x + 0.6, frame.y + 0.15, -0.1, 5);
        wreck.spare.visible = true;
        wreck.spare.position.y = 4;
        hammer.root.visible = true;
        job.mend = end - (place.small ? 0.42 : 0.52);
        tell('cleaned');
        go('mend');
      }

      return { lookY: -0.5, lookX: 0.1 };
    }

    if (job.phase === 'mend') {
      // A new corner falls into the hole, but it does not fit yet. Each blow brings it closer to its place.
      BLOWS.forEach((moment, at) => {
        if (passed(moment)) {
          job.blows = at + 1;
          job.shook = 1;
          dust.puff(end + 0.15 * size, frame.y + 0.06, 0.1, at === 2 ? 9 : 5, true);
          if (at !== 1) {
            comic(at ? 'Bonk!' : 'Knock!', end + 0.3, frame.y + 0.9);
          }
        }
      });
      const fall = time < 0.45 ? 1 - (time / 0.45) ** 2 : 0;
      job.off = ease(job.off ?? 1, 1 - job.blows / 3, 30, dt);
      wreck.spare.position.set(0.1 * job.off, fall * 3.2 + 0.2 * job.off, 0.02 + 0.1 * job.off);
      wreck.spare.rotation.set(0.1 * job.off, 0, -0.13 * job.off);
      if (time > BLOWS[2] + 0.25) {
        finish();
        return { happy: 1 };
      }

      const last = BLOWS.find((moment) => time < moment + 0.2) ?? BLOWS[2];
      if (!runTo(job.mend, 1.6, dt)) {
        patch.reach(0, ...SHOULDERED);
        return { lookY: 0.2 };
      }

      dog.goal = 1.05;
      return { lookY: -0.35, lookX: 0.2, ...swing(patch, hammer, (time - last + BONK) / BONK) };
    }

    if (job.phase === 'hold') {
      return { alarm: 1, lookX: 1 };
    }

    // The way home.
    if (time < 1.5) {
      dog.goal = 0.15;
      patch.reach(0, [-0.36, 0.93, 0.2], [-0.5, 0, 0.25]);
      return { happy: 1 };
    }

    patch.reach(0, ...SHOULDERED);
    if (runTo(place.home, 1.9, dt)) {
      hammer.root.visible = false;
      job = null;
    }

    return {};
  }

  /** Takes away the pieces, the bug and the vacuum cleaner. */
  function clean() {
    wreck.shards.forEach(({ mesh }) => (mesh.visible = false));
    vacuum.root.visible = false;
    patch.reach(1, null);
    if (job.bug.model.root.parent) {
      drop(job.bug.model.root);
      job.bug.model.root.visible = false;
    }
  }

  function finish() {
    clean();
    wreck.hole.visible = wreck.spare.visible = false;
    cutWindow();
    stuck = 0;
    plaster.visible = true;
    job.tell('fixed');
    go('home');
  }

  function movePlaster(dt) {
    stuck += dt;
    const { right, frame, size } = place;
    const t = clamp(stuck / 0.42, 0, 1);
    const fall = (1 - t) ** 2;
    const grow = 0.62 * size * (1 + (t === 1 ? Math.exp(-(stuck - 0.42) * 9) * Math.sin((stuck - 0.42) * 26) * 0.12 : 0));
    plaster.scale.setScalar(grow);
    plaster.position.set(right - 1.02 * size - fall * 1.2, frame.y - 0.74 * size + fall * 1.4, 0.015 + fall * 4.5);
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

  const button = new T.Vector3();
  function movePatch(dt) {
    pressed += dt;
    const { frame, unit } = place;
    const { guest } = eye;
    const [atX, atY] = guest ? [guest.x, guest.y] : [eye.atX, eye.atY];
    const seen = clock < eye.until;
    const down = pressed < 0.26 ? Math.sin((pressed / 0.26) * PI) : 0;
    counter.push(down);
    counter.root.rotation.z = -down * 0.006;
    dog.speed = 0;
    dog.goal = 0;
    let pose;
    if (job) {
      pose = work(dt);
    } else {
      // At home, one paw is on the button.
      const { x, y, z } = counter.top;
      button.set(x, y - down * 0.17, z);
      counter.root.localToWorld(button);
      patch.body.worldToLocal(button);
      patch.reach(0, [button.x, button.y + 0.05, button.z], [0.15, 0, -0.1]);
      pose = {
        lookX: seen ? clamp((atX - dog.x) / 5, -1, 1) : Math.sin(clock * 0.5) * 0.25,
        lookY: seen ? clamp((atY - frame.y - 1.6) / 3.5, -1, 0.6) : -0.1,
        quick: down ? 60 : 12,
      };
    }

    dog.run = clamp(dog.speed / 1.6, 0, 1);
    dog.stride += dog.speed * dt * 5.4;
    dog.turn = ease(dog.turn, dog.goal, 9, dt);
    patch.root.position.set(dog.x, frame.y, job ? -0.42 : -0.5);
    patch.root.rotation.y = dog.turn;
    patch.move(dt, clock, { ...pose, stride: dog.stride, run: dog.run });
    patch.root.updateMatrixWorld();
    const high = patch.root.scale.x;
    const side = Math.min(dog.x + 0.62 * high, place.w - (place.small ? 1.75 : 1.5));
    bark.style.transform = `translate(${(side * unit).toFixed(1)}px, ${((-frame.y - 1.28 * high) * unit).toFixed(1)}px) translateY(-100%)`;
  }

  // ---- Running ----

  function tick(dt) {
    clock += dt;
    guests = guests.filter((one) => moveGuest(one, dt));
    waiting = waiting.filter((one) => !enter(one));
    if (plaster.visible) {
      movePlaster(dt);
    }

    movePatch(dt);
    if (job) {
      moveBug(dt);
      wreck.move(dt, job.mouth);
    }

    dust.move(dt);
    counter.show(count, 1 - Math.exp(-13 * dt));
  }

  const draw = () => view.draw(world);

  /** Patch takes the pose at once, for a picture that stands still. */
  function settle() {
    // A moment with open eyes, that looks to the front.
    clock = 1;
    eye.until = 0;
    for (let at = 0; at < 3; at++) {
      movePatch(1);
    }

    tick(0);
  }

  /** The repair is done at once. */
  function complete() {
    if (job.phase !== 'home') {
      if (!job.broke) {
        breakWindow();
      }

      finish();
    }

    hammer.root.visible = false;
    job = null;
    stuck = 9;
    dog.x = place.home;
  }

  function rest() {
    pressed = 9;
    counter.show(count, 1);
    if (job && job.phase !== 'hold') {
      complete();
    }

    stuck = 9;
    dog.turn = 0;
    dust.clear();
    labels.querySelectorAll('.pointer-ring, .comic').forEach((one) => one.remove());
    settle();
    draw();
  }

  function start() {
    if (!update()) {
      rest();
    }
  }

  measure();
  counter.show(count, 1);
  settle();
  draw();
  const update = makeLoop({ element: canvas, view, measure, tick, draw, rest });
  new ResizeObserver(() => {
    measure();
    if (update()) {
      tick(0);
      draw();
    } else {
      rest();
    }
  }).observe(canvas);

  return {
    visit,
    press,
    look,
    smash,
    fix,
    /** The motion was paused: the pointers that are still on the page would only stand in the way. */
    clear() {
      clearGuests();
      draw();
    },
  };
}
