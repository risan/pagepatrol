import * as T from 'three';
import { moving } from '../lib/motion';
import { CHECKS, goOn, pauseOf } from '../lib/outage';
import { makeBug, makeVisitor } from './actors.js';
import { makeDust } from './dust.js';
import { drop } from './kit.js';
import { makeLoop } from './loop.js';
import { makePatch } from './patch.js';
import { DOOR, HOUSE, makeStage, PANE, ROOM } from './stage.js';
import { makeHammer, SHOULDERED, swing } from './tools.js';
import { makeView } from './view.js';

const AWAY = 17;
const TILT = 0.235;
/** Visitors have a lane for each direction, and Patch has one in front of them. */
const LANES = { '-1': 0.31, 1: 0.89 };
const LANE = 1.65;
/** The room between two visitors, and beside Patch, when one of them goes across the lanes. */
const GAP = 0.56;
const CROSS = 0.85;
const SIZE = 0.92;
/** A visitor walks to this depth in a house, and then this far to the side, behind the wall. */
const INSIDE = HOUSE.front - (ROOM.deep + ROOM.wall) / 2;
const ASIDE = 0.75;
/** After this much of the way to the side, the door can close. */
const CLEAR = 0.6;
/** A door needs this long to open, less than a visitor needs to reach it. */
const SWING = 0.4;
/** The hammer hits this long after the start of a swing. */
const HIT = 0.38;
/** Where Patch stands to repair a window, from the middle of the house, and how far Patch turns to it. */
const WORK = { x: -0.84, z: 0.15, turn: 2.75 };
/** Where Patch stands to knock on a door, and the place on the door, from the middle of the house. One knock is a check. */
const KNOCK = { x: DOOR - 0.42, y: 0.78, every: 0.95 };
/** An error stays at least this long, so that there is time to read it. */
const READ = 3.6;
/** And this long, in milliseconds, when nothing moves. */
const STILL = 6000;
const PI = Math.PI;

const between = (low, high) => low + Math.random() * (high - low);
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
const pick = (list) => list[Math.floor(Math.random() * list.length)];
/** Moves a value towards its goal, at the same speed on every screen. */
const ease = (from, to, rate, dt) => to + (from - to) * Math.exp(-rate * dt);

/**
 * The street: each house is a website. Visitors go in. A bug that breaks out of a window gets the hammer of Patch, and
 * so does the window, until it is whole again. In a house that is down the lights are out, and Patch knocks on its door.
 * Times are in seconds. `tell` hears what happens on a site: `came`, `broke`, `caught`, `fixed`, `dark`, `checked`,
 * `down` and `up`. The sites in `broken` are that already, and `off` has the outages that began before.
 */
export function startStreet({ canvas, labels }, sites, tell, broken, off) {
  const view = makeView(canvas);
  const { world, houses } = makeStage(sites);
  houses.forEach((house) => Object.assign(house, { state: 'fine', shake: 0, open: 0, door: house.x + DOOR }));

  const patch = makePatch();
  patch.root.scale.setScalar(SIZE);
  world.add(patch.root);
  const hammer = makeHammer(patch.hands[0]);
  hammer.root.visible = true;
  const dust = makeDust(world);
  const dog = { x: houses[2].x + 1.6, z: LANE, turn: 0.5, speed: 0, stride: 0, mode: 'look', at: 0, past: 0, happy: 0 };
  let place;
  let clock = 0;
  let nextVisitor = 0.4;
  // The stories that play once by themselves.
  let demo = [[3.5, () => cutPower(houses[1])], [19, () => breakPage(houses[2])]];
  let crowd = [];
  // Visitors in a house, until nobody can see them.
  let guests = [];
  let bugs = [];
  // The houses without light.
  let cuts = [];
  let made = 0;
  const look = { x: 0, y: 0, toX: 0, toY: 0 };

  // ---- The layout ----

  function measure() {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    const small = width < 760;
    const unit = small ? width / 7 : clamp(width / 14.6, 66, 118);
    // On a phone the middle is between two houses, so that three doors are in the picture.
    const home = small ? DOOR : 0;
    place = { width, height, unit, home, center: place?.center ?? home, half: width / unit / 2, ground: unit * 1.2 };
    view.resize(width, height, unit);
    view.camera.fov = T.MathUtils.radToDeg(2 * Math.atan(height / (2 * unit * AWAY)));
    view.camera.aspect = width / height;
  }

  /** The picture moves aside when the broken house or Patch does not fit in it. */
  function middle() {
    const bug = bugs.includes(dog.bug) ? dog.bug : bugs[0];
    const cut = cuts.includes(dog.cut) ? dog.cut : cuts[0];
    const house = (dog.mode === 'hurry' || dog.mode === 'knock' ? cut : (bug ?? cut))?.house;
    const [left, right] = house ? [house.x - 1.7, house.x + 1.5] : [dog.x - 0.7, dog.x + 0.7];
    return clamp(place.home, right - place.half, left + place.half);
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

  // ---- Visitors ----

  /** Lets a visitor in from a side of the picture, when there is room. */
  function addVisitor() {
    const way = pick([-1, 1]);
    const x = place.center - way * (place.half + 0.5);
    if ([dog, ...crowd].every((one) => Math.abs(one.x - x) > CROSS)) {
      addAt(x, way, pick(inView()));
    }
  }

  function addAt(x, way, house) {
    const model = makeVisitor(made++);
    const lane = LANES[way];
    world.add(model.root);
    crowd.push({ model, x, z: lane, lane, way, house, mode: 'walk', pace: between(0.7, 0.95), speed: 0, step: between(0, 6), turn: way * 1.2, since: 0 });
  }

  /** The way across the lanes that Patch keeps free, or needs now. */
  const crossing = () => (dog.z < LANE || dog.cross ? dog.x : null);
  const isFree = (x) => !crowd.some((one) => Math.abs(one.x - x) < CROSS - 0.001);

  /** How far a visitor can go: to the one in front, to somebody who goes to a door, or to the way of Patch. */
  function roomFor(one) {
    let room = 9;
    const stop = (x, gap) => {
      const far = (x - one.x) * one.way;
      // Who is between the two already walks on, out of the way.
      if (far > gap - 0.001) {
        room = Math.min(room, far - gap);
      }
    };
    const patchAt = crossing();
    if (patchAt !== null) {
      stop(patchAt, CROSS);
    }

    for (const other of crowd) {
      if (other !== one && (other.mode === 'enter' ? other.lane >= one.lane && other.z > one.lane - GAP : other.lane === one.lane)) {
        stop(other.x, GAP);
      }
    }

    return Math.max(0, room);
  }

  function moveVisitor(one, dt) {
    const { house, way } = one;
    const [oldX, oldZ] = [one.x, one.z];
    let goal = way * 1.2;
    if (one.mode === 'walk' || one.mode === 'leave') {
      const room = roomFor(one);
      one.speed = ease(one.speed, one.pace * clamp(room / 0.2, 0, 1), 14, dt);
      one.x += way * Math.min(one.speed * dt, room);
      const left = (house.door - one.x) * way;
      if (one.mode === 'walk' && left <= 0) {
        one.x = house.door;
        one.mode = 'door';
        one.since = clock;
      } else if ((one.x - place.center) * way > place.half + 0.6) {
        drop(one.model.root);
        return false;
      }
    } else if (one.mode === 'door') {
      // The way to the door goes across the other lane.
      goal = PI;
      if (house.state !== 'fine') {
        one.mode = 'stuck';
        one.since = clock;
        float('?', 'alert', one.x, 1.05, one.z);
      } else if (!crowd.some((other) => other !== one && other.lane <= one.lane && Math.abs(other.x - one.x) < GAP - 0.001)) {
        one.mode = 'enter';
        // When the house leans, its visitor leans with it.
        house.body.add(one.model.root);
      } else if (clock - one.since > 2) {
        one.mode = 'leave';
      }
    } else if (one.mode === 'enter') {
      one.z = Math.max(INSIDE, one.z - one.pace * dt);
      goal = PI;
      if (one.z === INSIDE) {
        tell.came(house.path);
        float('+1', 'came', house.door, 1.5, HOUSE.front);
        one.mode = 'inside';
      }
    } else if (one.mode === 'inside') {
      one.x -= one.pace * dt;
      goal = PI * 1.5;
      if (one.x < house.door - ASIDE) {
        drop(one.model.root);
        return false;
      }
    } else {
      goal = 0;
      if (clock - one.since > 1.1) {
        one.mode = 'leave';
        one.speed = 0;
      }
    }

    const moved = Math.abs(one.x - oldX) + Math.abs(one.z - oldZ);
    one.turn = ease(one.turn, goal, 9, dt);
    one.step += moved * 9;
    const swing = dt ? Math.sin(one.step) * clamp(moved / dt / one.pace, 0, 1) : 0;
    const { root, body, legs } = one.model;
    // Up the step in front of the door, before the shoes reach it.
    const up = ROOM.floor * clamp((LANES[-1] - one.z) / 0.2, 0, 1);
    root.position.set(root.parent === house.body ? one.x - house.x : one.x, up, one.z);
    root.rotation.y = one.turn;
    body.position.y = 0.16 + Math.abs(swing) * 0.035;
    body.rotation.z = swing * 0.06;
    legs[0].rotation.x = swing * 0.7;
    legs[1].rotation.x = -swing * 0.7;
    return true;
  }

  function moveDoor(house, dt) {
    const busy = crowd.some((one) => one.mode === 'enter' && one.house === house) || guests.some((one) => one.house === house && one.x > house.door - CLEAR);
    house.open = clamp(house.open + (busy ? dt : -dt) / SWING, 0, 1);
    house.turnDoor(house.open);
  }

  // ---- Bugs ----

  function breakPage(house) {
    if (!house || house.state !== 'fine') {
      return;
    }

    house.state = 'broken';
    tell.broke(house.path);
    house.shake = 1;
    house.broke = clock;
    house.plaster.visible = false;
    house.smash(true);
    dust.puff(house.x + PANE.x, PANE.y, HOUSE.front + 0.2, 8);
    dust.puff(house.x + PANE.x, PANE.y, HOUSE.front + 0.3, 6, true);
    const model = makeBug();
    world.add(model.root);
    const bug = { model, house, x: house.x + PANE.x, y: PANE.y, z: HOUSE.front + 0.2, vy: 2.6, way: pick([-1, 1]), step: 0, mode: 'jump', turn: 0 };
    bugs.push(bug);
    // When the scene does not run, nobody else ends this break.
    setTimeout(() => {
      if (bugs.includes(bug) && !update()) {
        repair(bug);
        still();
      }
    }, STILL);
  }

  function moveBug(bug, dt) {
    if (bug.mode === 'jump') {
      bug.vy -= 9 * dt;
      bug.y += bug.vy * dt;
      bug.z = Math.min(LANE, bug.z + 2.3 * dt);
      if (bug.y <= 0) {
        bug.y = 0;
        bug.mode = 'run';
        dust.puff(bug.x, 0.05, bug.z, 4);
      }
    } else if (bug.mode === 'run') {
      const { house } = bug;
      if (Math.abs(bug.x - house.x) > 0.85 && Math.sign(bug.x - house.x) === bug.way) {
        bug.way *= -1;
      }

      bug.x += bug.way * 0.9 * dt;
      bug.z = ease(bug.z, LANE + 0.1, 4, dt);
      bug.step += dt * 26;
    } else if (bug.mode === 'flat') {
      // Out of the way of Patch.
      bug.z = ease(bug.z, LANE + 0.5, 6, dt);
    }

    bug.turn = ease(bug.turn, bug.way * 1.1, 8, dt);
    const { root, body, legs } = bug.model;
    root.position.set(bug.x, bug.y, bug.z);
    root.rotation.y = bug.turn;
    root.scale.set(1.15, bug.mode === 'flat' ? 0.18 : 1.15, 1.15);
    body.rotation.z = Math.sin(bug.step) * 0.06;
    legs.forEach((leg, at) => {
      leg.rotation.x = Math.sin(bug.step + at * 2.1) * 0.5;
    });
  }

  function caught(bug) {
    Object.assign(bug, { mode: 'flat', y: 0 });
    tell.caught(bug.house.path);
  }

  function repair(bug) {
    const { house } = bug;
    Object.assign(house, { state: 'fine', shake: 0.6, fixed: clock });
    house.plaster.visible = true;
    house.smash(false);
    drop(bug.model.root);
    bugs = bugs.filter((one) => one !== bug);
    float('Fixed!', 'came', house.x + PANE.x, 1.75, HOUSE.front + 0.2);
    tell.fixed(house.path);
  }

  // ---- Houses that are down ----

  function cutPower(house, done = 0) {
    if (!house || house.state !== 'fine') {
      return;
    }

    house.state = 'dark';
    house.power(false);
    if (!done) {
      tell.dark(house.path);
    }

    const cut = { house, site: house.path, done };
    cuts.push(cut);
    goOnAlone(cut);
  }

  /** While the scene runs, the knocks of Patch do this. */
  function goOnAlone(cut) {
    setTimeout(() => {
      if (cuts.includes(cut)) {
        if (!update()) {
          next(cut);
          still();
        }

        goOnAlone(cut);
      }
    }, pauseOf(cut));
  }

  function next(cut) {
    const { house } = cut;
    goOn(cut, tell);
    if (cut.done > CHECKS + 1) {
      house.state = 'fine';
      house.power(true);
      cuts = cuts.filter((one) => one !== cut);
      float('Up again!', 'came', house.door, 1.75, HOUSE.front + 0.2);
    }
  }

  // ---- Patch ----

  function go(mode) {
    dog.mode = mode;
    dog.at = clock;
    dog.past = 0;
  }

  /** Walks along the own lane, or straight across the lanes of the visitors. True when Patch is there. */
  function runTo(x, z, speed, dt) {
    const along = Math.abs(x - dog.x) > 0.001;
    if (along && dog.z === LANE) {
      const step = Math.min(speed * dt, Math.abs(x - dog.x));
      dog.speed = speed;
      dog.goal = Math.sign(x - dog.x) * 0.95;
      dog.x += Math.sign(x - dog.x) * step;
      return false;
    }

    const to = along ? LANE : z;
    if (dog.z === to) {
      return true;
    }

    dog.speed = 2;
    dog.goal = to < dog.z ? WORK.turn : 0.2;
    dog.z = to < dog.z ? Math.max(to, dog.z - 2 * dt) : Math.min(to, dog.z + 2 * dt);
    return false;
  }

  function movePatch(dt) {
    const age = clock - dog.at;
    const before = dog.past;
    dog.past = age;
    dog.speed = 0;
    dog.cross = false;
    dog.goal = 0.25;
    dog.pose = {};
    patch.reach(0, ...SHOULDERED);

    if (dog.mode === 'look' || dog.mode === 'walk') {
      // A bug that still runs comes first, and then the windows.
      const next = bugs.find(({ mode }) => mode === 'run') ?? bugs.find(({ mode }) => mode === 'flat');
      if (next) {
        dog.bug = next;
        go(next.mode === 'run' ? 'chase' : 'fix');
        if (next.mode === 'run') {
          float('Woof!', 'woof', dog.x, 1.75, dog.z);
        }
      } else if (cuts.length) {
        dog.cut = cuts[0];
        go('hurry');
        float('Woof!', 'woof', dog.x, 1.75, dog.z);
      }
    }

    const { bug } = dog;
    if (dog.mode === 'look' || dog.mode === 'walk') {
      if (dog.mode === 'look' && age > 2.6) {
        const stops = houses.map(({ x }) => x - 0.1).filter((x) => Math.abs(x - place.home) < place.half - 0.7 && Math.abs(x - dog.x) > 0.5);
        const near = stops.sort((one, other) => Math.abs(one - dog.x) - Math.abs(other - dog.x)).slice(0, 2);
        dog.to = pick(near) ?? place.home;
        go('walk');
      } else if (dog.mode === 'walk' && runTo(dog.to, LANE, 0.9, dt)) {
        go('look');
      }
    } else if (dog.mode === 'chase') {
      dog.pose = { alarm: 1 };
      const gap = bug.x - dog.x;
      if (dog.z === LANE && Math.abs(gap) < 0.85) {
        bug.mode = 'caught';
        dog.way = Math.sign(gap) || 1;
        go('bonk');
      } else {
        runTo(bug.x, LANE, 3.3, dt);
      }
    } else if (dog.mode === 'bonk') {
      // The bug stops in front of the hammer.
      dog.goal = dog.way * 1.25;
      bug.x = ease(bug.x, dog.x + dog.way * 0.74, 12, dt);
      dog.pose = swing(patch, hammer, age / HIT);
      if (before < HIT && age >= HIT) {
        dust.puff(bug.x, 0.1, bug.z + 0.2, 8, true);
        float('Bonk!', 'woof', bug.x, 1.1, bug.z);
        caught(bug);
      }

      if (age > 0.95) {
        go('look');
      }
    } else if (dog.mode === 'fix') {
      const { house } = bug;
      const x = house.x + WORK.x;
      const ready = dog.z === LANE && Math.abs(x - dog.x) < 0.001;
      // The visitors keep the way free first.
      dog.cross = ready && clock - house.broke > READ - 0.8;
      if (ready && !(dog.cross && isFree(x))) {
        dog.goal = WORK.turn;
      } else if (runTo(x, WORK.z, 2.4, dt) && clock - house.broke > READ) {
        go('mend');
      }
    } else if (dog.mode === 'mend') {
      const { house } = bug;
      const blow = Math.min(2, Math.floor(age / 0.55));
      dog.goal = WORK.turn;
      dog.pose = swing(patch, hammer, (age - blow * 0.55) / HIT, spot.set(house.x + PANE.x, PANE.y, HOUSE.front + 0.07));
      for (let at = 0; at < 3; at++) {
        const moment = at * 0.55 + HIT;
        if (before < moment && age >= moment) {
          house.shake = 0.5;
          dust.puff(house.x + PANE.x, PANE.y, HOUSE.front + 0.25, 5, true);
          if (at === 2) {
            repair(bug);
          }
        }
      }

      if (age > 1.9) {
        dog.happy = 1;
        go('proud');
      }
    } else if (dog.mode === 'hurry') {
      const x = dog.cut.house.x + KNOCK.x;
      const ready = dog.z === LANE && Math.abs(x - dog.x) < 0.001;
      dog.cross = ready;
      if (ready && !isFree(x)) {
        dog.goal = WORK.turn;
      } else if (runTo(x, WORK.z, 3, dt)) {
        go('knock');
        // Some of the checks can be done already.
        dog.past = Math.min(dog.cut.done, CHECKS) * KNOCK.every;
        dog.at -= dog.past;
      }
    } else if (dog.mode === 'knock') {
      const { house } = dog.cut;
      const last = (CHECKS - 1) * KNOCK.every + HIT;
      if (age < last + 0.45) {
        const blow = Math.min(CHECKS - 1, Math.floor(age / KNOCK.every));
        dog.goal = WORK.turn;
        dog.pose = swing(patch, hammer, (age - blow * KNOCK.every) / HIT, spot.set(house.door, KNOCK.y, HOUSE.front + 0.07));
      }

      for (let at = dog.cut.done; at < CHECKS; at++) {
        const moment = at * KNOCK.every + HIT;
        if (before < moment && age >= moment) {
          float('Knock!', 'woof', house.door + 0.1, 1.3 + at * 0.12, HOUSE.front + 0.2);
          next(dog.cut);
        }
      }

      if (dog.cut.done === CHECKS && age >= last + 0.6) {
        labels.querySelectorAll('.woof').forEach((label) => label.remove());
        float('Email sent', 'alert', dog.x, 1.75, dog.z);
        next(dog.cut);
      }

      if (age > last + READ) {
        next(dog.cut);
        dog.happy = 1;
        go('proud');
      }
    } else if (dog.mode === 'proud') {
      // Patch looks at you.
      dog.goal = 0.2;
      if (age > 1.1) {
        go('look');
      }
    }

    dog.happy = Math.max(0, dog.happy - dt * 0.7);
    dog.turn = ease(dog.turn, dog.goal, 10, dt);
    dog.stride += (dog.speed * dt * 5.4) / SIZE;
    patch.root.position.set(dog.x, 0, dog.z);
    patch.root.rotation.y = dog.turn;
    const sniff = dog.mode === 'look' && age % 2.6 > 1.3 ? 0.7 : 0;
    patch.move(dt, clock, { lookX: sniff - dog.turn * 0.4, happy: dog.happy, ...dog.pose, stride: dog.stride, run: clamp(dog.speed / 1.5, 0, 1) });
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

    // After these stories, a visitor of the page decides.
    if (demo.length && clock > demo[0][0]) {
      demo.shift()[1]();
    }

    guests = guests.filter((one) => moveVisitor(one, dt));
    crowd = crowd.filter((one) => moveVisitor(one, dt));
    guests.push(...crowd.filter(({ mode }) => mode === 'inside'));
    crowd = crowd.filter(({ mode }) => mode !== 'inside');
    houses.forEach((house) => moveDoor(house, dt));
    bugs.forEach((bug) => moveBug(bug, dt));
    movePatch(dt);
    place.center = ease(place.center, middle(), 3, dt);
    dust.move(dt);
    houses.forEach((house) => house.moveGlass(dt));

    for (const house of houses) {
      house.shake = Math.max(0, house.shake - dt * 1.4);
      const lean = house.state === 'broken' ? 0.045 : 0;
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
    view.draw(world);
  }

  // ---- Running ----

  /** Puts everything in its last state, and draws that. The window of a house can still be broken. */
  function still() {
    bugs.forEach((bug) => {
      if (bug.mode !== 'flat') {
        caught(bug);
      }

      bug.z = LANE + 0.5;
    });

    dog.z = LANE;
    if (dog.mode !== 'walk') {
      go('look');
    }

    houses.forEach((house) => {
      house.shake = 0;
      house.body.rotation.z = house.state === 'broken' ? 0.045 : 0;
    });
    dust.clear();
    labels.replaceChildren();
    if (bugs.length) {
      // Patch waits beside the house that broke last.
      dog.bug = bugs.at(-1);
      dog.x = dog.bug.house.x - 1;
    } else if (cuts.length) {
      dog.cut = cuts.at(-1);
      dog.x = dog.cut.house.x + KNOCK.x;
    }

    place.center = middle();
    tick(0);
    // A moment with open eyes.
    patch.move(1, 1, {});
    draw();
  }

  /** The scene stops, so Patch ends the work at once. */
  function rest() {
    bugs.forEach(repair);
    while (cuts.length) {
      next(cuts[0]);
    }

    still();
  }

  /** The visitor asked for something, so no story plays by itself any more. */
  function play() {
    demo = [];
    if (!update()) {
      still();
    }
  }

  function breakSite(path) {
    breakPage(houses.find((house) => house.path === path));
    play();
  }

  function turnOff(path) {
    cutPower(houses.find((house) => house.path === path));
    play();
  }

  const beam = new T.Raycaster();
  const wall = new T.Plane(new T.Vector3(0, 0, 1), 0);
  /** Where the beam goes through the plane at this depth. */
  const beamAt = (z) => {
    wall.constant = -z;
    return beam.ray.intersectPlane(wall, new T.Vector3());
  };
  canvas.addEventListener('click', (event) => {
    const box = canvas.getBoundingClientRect();
    beam.setFromCamera(new T.Vector2(((event.clientX - box.left) / box.width) * 2 - 1, 1 - ((event.clientY - box.top) / box.height) * 2), view.camera);
    const near = beamAt(dog.z);
    const at = beamAt(0);
    if (Math.abs(near.x - dog.x) < 0.5 && near.y > 0 && near.y < 1.5) {
      dog.happy = 1;
      labels.querySelector('.woof')?.remove();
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
  [-4.6, -1.4, 1.9, 4.9].forEach((share) => {
    const x = place.center + (share * place.half) / 7.3;
    const house = pick(inView().filter(({ door }) => Math.abs(door - x) > 0.5));
    addAt(x, Math.sign(house.door - x), house);
  });
  tick(0.016);
  broken.forEach((path) => breakPage(houses.find((house) => house.path === path)));
  off.forEach(({ site, done }) => cutPower(houses.find((house) => house.path === site), done));
  still();
  const update = makeLoop({ element: canvas, view, measure, tick, draw, rest });
  new ResizeObserver(() => {
    if (canvas.clientWidth !== place.width || canvas.clientHeight !== place.height) {
      measure();
      if (update()) {
        draw();
      } else {
        still();
      }
    }
  }).observe(canvas);

  return { breakSite, turnOff };
}
