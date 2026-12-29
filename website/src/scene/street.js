import * as T from 'three';
import { moving } from '../lib/motion';
import { makeBug, makePatch, makeVisitor } from './actors.js';
import { drop, sculpt } from './kit.js';
import { makeLoop } from './loop.js';
import { DOOR, HOUSE, makeStage } from './stage.js';
import { makeView } from './view.js';

const AWAY = 17;
const TILT = 0.235;
const LANE = 1.15;
const PI = Math.PI;

const between = (low, high) => low + Math.random() * (high - low);
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
const pick = (list) => list[Math.floor(Math.random() * list.length)];
/** Moves a value towards its goal, at the same speed on every screen. */
const ease = (from, to, rate, dt) => to + (from - to) * Math.exp(-rate * dt);

/**
 * The street: each house is a website. Visitors go in, and Patch catches the bugs that come out. Times are in seconds.
 * `tell` hears what happens on a site: `came`, `broke`, `caught` and `fixed`. The sites in `broken` are broken already.
 */
export function startStreet({ canvas, labels }, sites, tell, broken) {
  const view = makeView(canvas);
  const { world, houses } = makeStage(sites);
  houses.forEach((house) => Object.assign(house, { state: 'fine', shake: 0, door: house.x + DOOR }));

  const patch = makePatch();
  world.add(patch.root);
  const dog = { x: houses[2].x + 1.6, z: LANE, y: 0, turn: 0.5, speed: 0, stride: 0, mode: 'look', at: 0, happy: 0 };

  const puff = sculpt().feel(0, 0.2).ball(0.1, 0.1, 0.1, '#fff', 0, 0, 0).done();
  puff.castShadow = false;
  let place;
  let clock = 0;
  let nextVisitor = 0.4;
  let demo = 3.5;
  let crowd = [];
  let bugs = [];
  let puffs = [];
  let made = 0;
  const look = { x: 0, y: 0, toX: 0, toY: 0 };

  // ---- The layout ----

  function measure() {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    const small = width < 760;
    const unit = small ? width / 7 : clamp(width / 14.6, 66, 118);
    // On a phone the middle is between two houses, so that three doors are in the picture.
    place = { width, height, unit, center: small ? DOOR : 0, half: width / unit / 2, ground: unit * 1.02 };
    view.resize(width, height, unit);
    view.camera.fov = T.MathUtils.radToDeg(2 * Math.atan(height / (2 * unit * AWAY)));
    view.camera.aspect = width / height;
  }

  const inView = () => houses.filter(({ door }) => Math.abs(door - place.center) < place.half - 0.2);

  function aim() {
    const { camera } = view;
    const aside = look.x * 0.03;
    const tilt = TILT + look.y * 0.03;
    camera.position.set(place.center + Math.sin(aside) * Math.cos(tilt) * AWAY, Math.sin(tilt) * AWAY, Math.cos(aside) * Math.cos(tilt) * AWAY);
    camera.lookAt(place.center, 0, 0);
    camera.setViewOffset(place.width, place.height, 0, place.ground - place.height / 2, place.width, place.height);
    camera.updateMatrixWorld();
  }

  const spot = new T.Vector3();
  function onPage(x, y, z) {
    spot.set(x, y, z).project(view.camera);
    return [((spot.x + 1) / 2) * place.width, ((1 - spot.y) / 2) * place.height];
  }

  // ---- Small labels above the street ----

  function float(text, kind, x, y, z) {
    if (!moving()) {
      return;
    }

    const label = document.createElement('span');
    label.className = `float ${kind}`;
    label.textContent = text;
    const [left, top] = onPage(x, y, z);
    label.style.cssText = `left:${left}px;top:${top}px`;
    label.addEventListener('animationend', () => label.remove());
    labels.append(label);
  }

  function dust(x, y, z, amount) {
    for (let i = 0; i < amount; i++) {
      const model = puff.clone();
      world.add(model);
      const way = (i / amount) * PI * 2;
      puffs.push({ model, x, y, z, vx: Math.cos(way) * between(0.6, 1.3), vz: Math.sin(way) * 0.6, vy: between(0.4, 1.3), age: 0, life: between(0.4, 0.7) });
    }
  }

  // ---- Visitors ----

  function addVisitor() {
    const model = makeVisitor(made++);
    const side = Math.random() < 0.5 ? -1 : 1;
    world.add(model.root);
    crowd.push({ model, x: place.center + side * (place.half + between(0.4, 1)), z: between(0.25, 0.85), house: pick(inView()), mode: 'walk', pace: between(0.7, 0.95), step: between(0, 6), turn: -side * 1.2, since: 0 });
  }

  function moveVisitor(one, dt) {
    const { house } = one;
    let goal = 0;
    let moves = true;
    if (one.mode === 'walk') {
      const way = Math.sign(house.door - one.x);
      one.x += way * one.pace * dt;
      goal = way * 1.2;
      if (Math.abs(house.door - one.x) < one.pace * dt * 1.5) {
        one.mode = house.state === 'fine' ? 'enter' : 'stuck';
        one.since = clock;
        if (one.mode === 'stuck') {
          float('?', 'ask', one.x, 1.05, one.z);
        }
      }
    } else if (one.mode === 'enter') {
      one.z -= one.pace * dt;
      goal = PI;
      if (one.z < HOUSE.front - 0.25) {
        tell.came(house.path);
        float('+1', 'came', house.door, 1.35, HOUSE.front);
        drop(one.model.root);
        return false;
      }
    } else if (one.mode === 'stuck') {
      moves = false;
      goal = 0;
      if (clock - one.since > 1.1) {
        one.mode = 'leave';
        one.way = one.x > place.center ? 1 : -1;
      }
    } else {
      one.x += one.way * one.pace * dt;
      goal = one.way * 1.2;
      if (Math.abs(one.x - place.center) > place.half + 0.6) {
        drop(one.model.root);
        return false;
      }
    }

    one.turn = ease(one.turn, goal, 9, dt);
    one.step += moves ? one.pace * dt * 9 : 0;
    const swing = moves ? Math.sin(one.step) : 0;
    const { root, body, legs } = one.model;
    root.position.set(one.x, 0, one.z);
    root.rotation.y = one.turn;
    body.position.y = 0.16 + Math.abs(swing) * 0.035;
    body.rotation.z = swing * 0.06;
    legs[0].rotation.x = swing * 0.7;
    legs[1].rotation.x = -swing * 0.7;
    return true;
  }

  // ---- Bugs ----

  function breakPage(house) {
    if (!house || house.state !== 'fine') {
      return;
    }

    house.state = 'broken';
    tell.broke(house.path);
    house.shake = 1;
    house.glow.color.set('#b8483c');
    dust(house.x - 0.4, 1, HOUSE.front + 0.2, 8);
    const model = makeBug();
    world.add(model.root);
    bugs.push({ model, house, x: house.x - 0.4, y: 1, z: HOUSE.front + 0.2, vy: 2.2, way: pick([-1, 1]), step: 0, mode: 'jump', turn: 0 });
  }

  function moveBug(bug, dt) {
    if (bug.mode === 'jump') {
      bug.vy -= 9 * dt;
      bug.y += bug.vy * dt;
      bug.z = Math.min(LANE, bug.z + 1.9 * dt);
      if (bug.y <= 0) {
        bug.y = 0;
        bug.mode = 'run';
        dust(bug.x, 0.05, bug.z, 4);
      }
    } else if (bug.mode === 'run') {
      const { house } = bug;
      if (Math.abs(bug.x - house.x) > 0.85 && Math.sign(bug.x - house.x) === bug.way) {
        bug.way *= -1;
      }

      bug.x += bug.way * 0.9 * dt;
      bug.z = ease(bug.z, LANE + 0.1, 4, dt);
      bug.step += dt * 26;
    } else if (clock - bug.since > 11) {
      bug.wanted = true;
    }

    bug.turn = ease(bug.turn, bug.way * 1.1, 8, dt);
    const { root, body, legs } = bug.model;
    root.position.set(bug.x, bug.y, bug.z);
    root.rotation.y = bug.turn;
    root.scale.set(1, bug.mode === 'flat' ? 0.16 : 1, 1);
    body.rotation.z = Math.sin(bug.step) * 0.06;
    legs.forEach((leg, at) => {
      leg.rotation.x = Math.sin(bug.step + at * 2.1) * 0.5;
    });
  }

  function caught(bug) {
    Object.assign(bug, { mode: 'flat', y: 0, since: clock });
    tell.caught(bug.house.path);
  }

  function repair(bug) {
    const { house } = bug;
    Object.assign(house, { state: 'fine', shake: 0.6, fixed: clock });
    house.plaster.visible = true;
    house.glow.color.set('#fff');
    drop(bug.model.root);
    bugs = bugs.filter((one) => one !== bug);
    float('Fixed!', 'came', house.x - 0.42, 1.7, HOUSE.front + 0.2);
    tell.fixed(house.path);
  }

  // ---- Patch ----

  function go(mode) {
    dog.mode = mode;
    dog.at = clock;
  }

  function runTo(x, speed, dt) {
    const way = x - dog.x;
    if (Math.abs(way) <= speed * dt) {
      dog.x = x;
      dog.speed = 0;
      return true;
    }

    dog.speed = speed;
    dog.x += Math.sign(way) * speed * dt;
    dog.goal = Math.sign(way) * 0.95;
    return false;
  }

  function movePatch(dt) {
    const age = clock - dog.at;
    dog.speed = 0;
    dog.goal = 0.25;

    if (['look', 'walk', 'proud'].includes(dog.mode)) {
      // A bug that still runs comes first.
      const next = bugs.find(({ mode }) => mode === 'run') ?? bugs.find(({ wanted }) => wanted);
      if (next) {
        dog.bug = next;
        go(next.wanted ? 'fix' : 'chase');
        if (!next.wanted) {
          float('Woof!', 'woof', dog.x, 1.75, dog.z);
        }
      }
    }

    const { bug } = dog;
    if (dog.mode === 'look' || dog.mode === 'walk') {
      if (dog.mode === 'look' && age > 2.6) {
        const stops = houses.map(({ x }) => x - 0.1).filter((x) => Math.abs(x - place.center) < place.half - 0.7 && Math.abs(x - dog.x) > 0.5);
        const near = stops.sort((one, other) => Math.abs(one - dog.x) - Math.abs(other - dog.x)).slice(0, 2);
        dog.to = pick(near) ?? place.center;
        go('walk');
      } else if (dog.mode === 'walk' && runTo(dog.to, 0.8, dt)) {
        go('look');
      }
    } else if (dog.mode === 'chase') {
      const gap = bug.x - dog.x;
      if (Math.abs(gap) < 1.15 && bug.mode === 'run') {
        dog.from = dog.x;
        dog.to = bug.x + bug.way * 0.35 - Math.sign(gap) * 0.3;
        dog.goal = Math.sign(gap) * 0.95;
        go('pounce');
      } else {
        runTo(bug.x, 3.3, dt);
      }
    } else if (dog.mode === 'pounce') {
      const t = Math.min(1, age / 0.48);
      dog.x = dog.from + (dog.to - dog.from) * t;
      dog.y = Math.sin(t * PI) * 0.75;
      dog.goal = Math.sign(dog.to - dog.from) * 0.95;
      if (t === 1) {
        dog.y = 0;
        bug.x = dog.x + Math.sign(dog.goal) * 0.4;
        dust(bug.x, 0.05, bug.z, 10);
        caught(bug);
        go('proud');
      }
    } else if (dog.mode === 'proud') {
      dog.happy = 1;
    } else if (dog.mode === 'fix' && runTo(bug.house.x - 0.42, 2.4, dt)) {
      go('patch');
    } else if (dog.mode === 'patch') {
      // Two hops, and the plaster is on.
      dog.goal = 2.6;
      dog.y = Math.abs(Math.sin(Math.min(1, age / 0.9) * PI * 2)) * 0.4;
      if (age > 0.9) {
        const { house } = bug;
        dog.y = 0;
        dog.happy = 1;
        repair(bug);
        // Patch steps aside, so that the plaster is in the picture.
        const beside = house.x + 1.35;
        dog.to = beside - place.center < place.half - 0.6 ? beside : house.x - 1.5;
        go('walk');
      }
    }

    dog.happy = Math.max(0, dog.happy - dt * 0.5);
    dog.turn = ease(dog.turn, dog.goal, 10, dt);
    dog.stride += dog.speed * dt * 7.5;
    dog.run = ease(dog.run ?? 0, dog.speed > 0 ? 1 : 0, 12, dt);
  }

  function posePatch() {
    const { root, body, legs, tail, head, looks, mouth, ears, cap } = patch;
    const swing = Math.sin(dog.stride) * dog.run;
    const fast = clamp(dog.speed / 3, 0, 1);
    const sniff = dog.mode === 'look' && (clock - dog.at) % 2.6 > 1.3 ? 1 : 0;
    root.position.set(dog.x, dog.y, dog.z);
    root.rotation.y = dog.turn;
    body.position.y = Math.abs(swing) * (0.03 + fast * 0.06) + (dog.happy > 0.1 && !dog.y ? Math.abs(Math.sin(clock * 9)) * 0.05 * dog.happy : 0);
    body.rotation.x = dog.y > 0.05 && dog.mode === 'pounce' ? -0.25 : -Math.sin(dog.stride * 2) * 0.03 * dog.run;
    // The legs across from each other move together.
    legs.forEach((leg, at) => {
      leg.rotation.x = dog.mode === 'pounce' ? (at < 2 ? -0.9 : 0.8) : swing * (at === 0 || at === 3 ? 1 : -1) * (0.55 + fast * 0.3);
    });
    tail.rotation.z = Math.sin(clock * (dog.happy ? 20 : 7)) * (0.25 + dog.happy * 0.45);
    head.rotation.y = -dog.turn * 0.35;
    head.rotation.z = sniff ? ease(head.rotation.z, 0.16, 6, 1 / 60) : ease(head.rotation.z, 0, 6, 1 / 60);
    head.rotation.x = Math.sin(clock * 1.7) * 0.02;
    ears.forEach((ear, at) => {
      ear.rotation.z = (at ? 1 : -1) * (0.05 + Math.abs(swing) * (0.15 + fast * 0.5) + dog.y * 0.9);
    });
    cap.position.y = 0.27 + dog.y * 0.12;
    mouth.scale.y = dog.happy > 0.1 || fast > 0.5 ? 1.15 : 0.85;
    const blink = clock % 3.4 < 0.13 || (dog.mode === 'proud' && clock - dog.at < 1.6);
    looks.open.visible = !blink;
    looks.shut.visible = blink;
  }

  // ---- One step ----

  function tick(dt) {
    clock += dt;
    nextVisitor -= dt;
    if (nextVisitor < 0) {
      if (crowd.length < 9) {
        addVisitor();
      }

      nextVisitor = between(1.1, 2.1);
    }

    // The story plays once by itself. After that, a visitor of the page decides.
    if (demo !== null && clock > demo) {
      demo = null;
      breakPage(houses[2]);
    }

    crowd = crowd.filter((one) => moveVisitor(one, dt));
    bugs.forEach((bug) => moveBug(bug, dt));
    movePatch(dt);

    puffs = puffs.filter((one) => {
      one.age += dt;
      one.vy -= 2.2 * dt;
      one.x += one.vx * dt;
      one.y = Math.max(0.05, one.y + one.vy * dt);
      one.z += one.vz * dt;
      one.model.position.set(one.x, one.y, one.z);
      one.model.scale.setScalar(Math.max(0.01, 1 - one.age / one.life));
      if (one.age < one.life) {
        return true;
      }

      world.remove(one.model);
      return false;
    });

    for (const house of houses) {
      house.shake = Math.max(0, house.shake - dt * 1.4);
      const lean = house.state === 'fine' ? 0 : 0.045;
      house.body.rotation.z = ease(house.body.rotation.z, lean, 8, dt) + Math.sin(clock * 38) * 0.012 * house.shake;
      if (house.plaster.visible) {
        const age = clock - house.fixed;
        house.plaster.scale.setScalar(age < 0.35 ? 1 + Math.sin((age / 0.35) * PI) * 0.35 : clamp((9 - age) * 3, 0.01, 1));
        house.plaster.visible = age < 9;
      }
    }

    look.x = ease(look.x, look.toX, 4, dt);
    look.y = ease(look.y, look.toY, 4, dt);
  }

  function draw() {
    aim();
    posePatch();
    view.draw(world);
  }

  // ---- Running ----

  function rest() {
    bugs.forEach((bug) => {
      if (bug.mode !== 'flat') {
        bug.z = LANE + 0.1;
        caught(bug);
      }

      if (bug.wanted) {
        repair(bug);
      }
    });
    if (dog.mode !== 'walk') {
      dog.y = 0;
      go('look');
    }

    houses.forEach((house) => {
      house.shake = 0;
      house.body.rotation.z = house.state === 'fine' ? 0 : 0.045;
    });
    puffs.forEach(({ model }) => world.remove(model));
    puffs = [];
    labels.replaceChildren();
    tick(0);
    draw();
  }

  /** The visitor asked for something, so the story does not play by itself any more. */
  function play() {
    demo = null;
    if (!update()) {
      rest();
    }
  }

  function breakSite(path) {
    breakPage(houses.find((house) => house.path === path));
    play();
  }

  const beam = new T.Raycaster();
  const wall = new T.Plane(new T.Vector3(0, 0, 1), 0);
  canvas.addEventListener('click', (event) => {
    const box = canvas.getBoundingClientRect();
    beam.setFromCamera(new T.Vector2(((event.clientX - box.left) / box.width) * 2 - 1, 1 - ((event.clientY - box.top) / box.height) * 2), view.camera);
    const at = beam.ray.intersectPlane(wall, new T.Vector3());
    if (Math.abs(at.x - dog.x) < 0.5 && at.y < 1.2) {
      dog.happy = 1;
      float('Woof!', 'woof', dog.x, 1.75, dog.z);
    } else if (at.y > 0 && at.y < 2.4) {
      breakPage(houses.find(({ x }) => Math.abs(at.x - x) < HOUSE.width / 2));
    }

    play();
  });
  addEventListener('pointermove', (event) => {
    if (event.pointerType === 'mouse' && moving()) {
      look.toX = (event.clientX / innerWidth) * 2 - 1;
      look.toY = (event.clientY / innerHeight) * 2 - 1;
    }
  });

  measure();
  // The first picture already has visitors on their way.
  [-4.6, -1.4, 1.9, 4.9].forEach((x, at) => {
    addVisitor();
    Object.assign(crowd[at], { x: place.center + (x * place.half) / 7.3, turn: at % 2 ? 0.6 : -0.6 });
  });
  tick(0.016);
  broken.forEach((path) => breakPage(houses.find((house) => house.path === path)));
  rest();
  const update = makeLoop({ element: canvas, view, measure, tick, draw, rest });
  new ResizeObserver(() => {
    if (canvas.clientWidth !== place.width || canvas.clientHeight !== place.height) {
      measure();
      draw();
    }
  }).observe(canvas);

  return {
    breakSite,
    fix(path) {
      bugs.find(({ house }) => house.path === path).wanted = true;
      play();
    },
  };
}
