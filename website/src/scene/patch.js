import * as T from 'three';
import { clay, limb } from './clay.js';
import { group, picture, sculpt, star } from './kit.js';

const PI = Math.PI;
const INK = '#1b2440';
const WHITE = '#fff4e6';
const CORAL = '#f9775c';
const CORAL_DARK = '#e25c46';
const BLUE = '#2f66d8';
const BLUE_DARK = '#2350b4';
const GOLD = '#ffcb3d';

const mix = (a, b, t) => a + (b - a) * t;
const ease = (from, to, rate, dt) => to + (from - to) * Math.exp(-rate * dt);

const SHOULDER = { x: 0.185, y: 0.6 };
const HIP = { x: 0.115, y: 0.27 };
const EYE = { x: 0.155, y: 0.05, z: 0.335 };

/** The white, the iris and the pupil of an eye, for a ball that looks to the front. */
function eyePicture() {
  return picture(1024, 512, (pen, w, h) => {
    const [x, y] = [w / 4, h / 2];
    pen.fillStyle = '#fffdf8';
    pen.fillRect(0, 0, w, h);
    const disc = (radius, fill) => {
      pen.fillStyle = fill;
      pen.beginPath();
      pen.arc(x, y, radius, 0, PI * 2);
      pen.fill();
    };
    disc(150, '#3a1f16');
    const iris = pen.createRadialGradient(x, y + 60, 10, x, y, 142);
    iris.addColorStop(0, '#d98a4a');
    iris.addColorStop(0.6, '#8d4a26');
    iris.addColorStop(1, '#542a19');
    disc(140, iris);
    disc(92, '#120c14');
  });
}

/** Patch, the patrol dog, on two legs. Patch looks to the front, and stands on the ground at 0. */
export function makePatch() {
  const root = group();
  const body = group(root);

  // The body is one piece: white below the belt, and a blue shirt above it.
  clay()
    .add([0.235, 0.17, 0.205], WHITE, [0, 0.29, 0])
    .add([0.238, 0.22, 0.208], BLUE, [0, 0.45, 0.005], { soft: 0.02, fur: 0 })
    .add([0.19, 0.17, 0.165], BLUE, [0, 0.6, 0], { soft: 0.12, fur: 0 })
    .done(body, 0.018, 'body');
  sculpt()
    .feel(0.35)
    .ring(0.226, 0.026, PI * 2, INK, 0, 0.35, 0.004, PI / 2, 0, 0, 1, 0.89, 1.3)
    .feel(0.9)
    .box(0.1, 0.075, 0.03, 0.014, GOLD, 0, 0.35, 0.214)
    .feel(0.3)
    .box(0.05, 0.035, 0.012, 0.005, INK, 0, 0.35, 0.228)
    // The collar, the tie, and the badge.
    .ball(0.09, 0.03, 0.045, '#4a82ee', -0.075, 0.7, 0.135, 0.7, 0.25, 0.55)
    .ball(0.09, 0.03, 0.045, '#4a82ee', 0.075, 0.7, 0.135, 0.7, -0.25, -0.55)
    .ball(0.033, 0.03, 0.025, INK, 0, 0.665, 0.178)
    .ball(0.035, 0.105, 0.018, INK, 0, 0.555, 0.207, -0.08)
    .feel(1)
    .cut(star(0.062), 0.018, GOLD, 0.115, 0.545, 0.178, -0.1, 0.5)
    .ball(0.017, 0.017, 0.012, GOLD, -0.12, 0.58, 0.18)
    .feel(0.8)
    .ball(0.07, 0.018, 0.05, GOLD, -0.17, 0.715, 0, 0, 0, 0.5)
    .ball(0.07, 0.018, 0.05, GOLD, 0.17, 0.715, 0, 0, 0, -0.5)
    .done(body);

  const paw = (size, foot) => {
    const made = clay().add([0.082 * size, 0.07 * size, (foot ? 0.115 : 0.08) * size], WHITE, [0, 0, 0], { fur: 0.7 });
    [-1, 0, 1].forEach((side) =>
      made.add([0.036 * size, 0.042 * size, 0.045 * size], WHITE, [side * 0.05 * size, -0.018 * size, (foot ? 0.105 : 0.066) * size - Math.abs(side) * 0.014], { soft: 0.014, fur: 0.5 }),
    );
    if (!foot) {
      made.add([0.032 * size, 0.04 * size, 0.034 * size], WHITE, [0.075 * size, 0.012 * size, 0.03 * size], { soft: 0.02, fur: 0.5 });
    }

    return made;
  };

  const arms = [-1, 1].map((side) => {
    const tube = limb(body, (t) => {
      const sleeve = t < 0.46;
      const cuff = t >= 0.38 && sleeve;
      return { thick: sleeve ? 0.082 + Math.sin(t * 6.8) * 0.014 + (cuff ? 0.012 : 0) : 0.056 + (t - 0.46) * 0.02, color: cuff ? '#5a90f5' : sleeve ? BLUE : WHITE, fur: sleeve ? 0 : 0.8 };
    });
    const hand = group(body);
    paw(1.06, false).done(hand, 0.0125, 'hand').scale.x = -side;
    const rest = new T.Vector3(side * 0.34, 0.34, 0.06);
    return { side, tube, hand, free: true, at: rest.clone(), turn: new T.Vector3(), goal: rest.clone(), goalTurn: new T.Vector3() };
  });

  const legs = [-1, 1].map((side) => {
    const tube = limb(root, (t) => ({ thick: 0.105 - t * 0.032, color: WHITE, fur: 0.9 }));
    const foot = group(root);
    paw(1.12, true).done(foot, 0.0135, 'foot');
    return { side, tube, foot };
  });

  const tail = group(body, 0, 0.29, -0.17);
  const wag = clay();
  for (let i = 0; i < 7; i++) {
    const t = i / 6;
    const size = 0.05 + Math.sin(t * 2.6) * 0.022;
    wag.add([size, size * 1.15, size], t > 0.6 ? CORAL : WHITE, [0, t * 0.3, -Math.sin(t * 2.1) * 0.15], { soft: 0.05 });
  }
  wag.done(tail, 0.018, 'tail');

  const head = group(body, 0, 1.03, 0.03);
  clay()
    .add([0.43, 0.385, 0.385], WHITE, [0, 0.035, 0])
    .add([0.18, 0.16, 0.19], WHITE, [-0.2, -0.14, 0.13], { soft: 0.16 })
    .add([0.18, 0.16, 0.19], WHITE, [0.2, -0.14, 0.13], { soft: 0.16 })
    .add([0.1, 0.085, 0.2], WHITE, [0, -0.03, 0.29], { soft: 0.12, fur: 0.5 })
    .add([0.12, 0.075, 0.11], WHITE, [0, -0.265, 0.3], { soft: 0.07, fur: 0.6 })
    .add([0.135, 0.108, 0.14], WHITE, [-0.092, -0.135, 0.365], { soft: 0.055, fur: 0.45 })
    .add([0.135, 0.108, 0.14], WHITE, [0.092, -0.135, 0.365], { soft: 0.035, fur: 0.45 })
    // The mouth is open, and always a little happy.
    .cut([0.098, 0.05, 0.13], '#7d1c32', [0, -0.242, 0.43], { turn: [0.25, 0, 0] })
    .cut([0.05, 0.017, 0.12], '#7d1c32', [-0.105, -0.212, 0.4], { turn: [0, 0, -0.75], soft: 0.02 })
    .cut([0.05, 0.017, 0.12], '#7d1c32', [0.105, -0.212, 0.4], { turn: [0, 0, 0.75], soft: 0.02 })
    // The eyes sit in the face, and not on it.
    .cut([0.102, 0.122, 0.07], '#c98f7f', [-EYE.x, EYE.y, EYE.z + 0.045], { soft: 0.045 })
    .cut([0.102, 0.122, 0.07], '#c98f7f', [EYE.x, EYE.y, EYE.z + 0.045], { soft: 0.045 })
    .spot([0.185, 0.225, 0.3], CORAL, [0.2, 0.075, 0.3], { turn: [0, 0, -0.18], soft: 0.018 })
    .spot([0.075, 0.05, 0.12], '#ffb4a2', [-0.285, -0.12, 0.27], { soft: 0.06 })
    .spot([0.075, 0.05, 0.12], '#ff9d88', [0.285, -0.12, 0.27], { soft: 0.06 })
    .done(head, 0.0165, 'head');
  sculpt()
    .feel(1)
    .ball(0.092, 0.066, 0.066, '#20202e', 0, -0.052, 0.492, -0.15)
    .feel(0.2)
    .ball(0.04, 0.012, 0.012, '#7f86a8', -0.012, -0.012, 0.535, 0.7)
    .done(head);
  const tongue = group(head, 0, -0.268, 0.4);
  sculpt().feel(0.55).ball(0.068, 0.024, 0.1, '#ff6f7d', 0, 0, 0.02, 0.35).ball(0.008, 0.012, 0.075, '#e2505f', 0, 0.016, 0.03, 0.35).done(tongue);

  // Eyes that turn, with lids that close.
  const glass = new T.MeshStandardMaterial({ map: eyePicture(), roughness: 0.22 });
  const ball = new T.SphereGeometry(0.1, 32, 24);
  const eyes = [-1, 1].map((side) => {
    const own = group(head, side * EYE.x, EYE.y, EYE.z);
    own.rotation.y = side * 0.16;
    own.scale.set(0.98, 1.2, 0.62);
    const look = new T.Mesh(ball, glass);
    look.receiveShadow = true;
    own.add(look);
    const shine = sculpt().feel(1).ball(0.021, 0.021, 0.008, '#fff', 0.03, 0.036, 0.0935).ball(0.0095, 0.0095, 0.005, '#fff', -0.028, -0.03, 0.0985).done(own);
    shine.castShadow = false;
    const lid = (up) => {
      const half = group(own);
      const cover = new T.SphereGeometry(0.106, 28, 12, 0, PI * 2, 0, PI / 2);
      sculpt().feel(0.05).add(cover, side > 0 ? CORAL : WHITE, 0, 0, 0, up ? 0 : PI).ring(0.1055, up ? 0.0085 : 0.004, PI * 2, up ? INK : '#b0705f', 0, 0, 0, PI / 2).done(half).castShadow = false;
      return half;
    };
    const brow = group(head, side * 0.165, 0.205, 0.335);
    const dark = side > 0 ? '#a8402e' : '#5c4238';
    clay().add([0.062, 0.02, 0.022], dark, [0, 0, 0], { fur: 0.5 }).add([0.03, 0.017, 0.02], dark, [side * 0.045, -0.012, -0.012], { soft: 0.03, fur: 0.5 }).done(brow, 0.01, `brow ${side}`);
    return { side, look, shine, upper: lid(true), lower: lid(false), brow };
  });

  const ears = [-1, 1].map((side) => {
    // Well in front of the side of the head: two surfaces at almost the same depth would blink.
    const ear = group(head, side * 0.335, 0.2, 0.12);
    clay()
      .add([0.1, 0.075, 0.085], CORAL, [side * 0.03, 0, 0])
      .add([0.082, 0.17, 0.125], CORAL, [side * 0.1, -0.13, 0.01], { turn: [0, 0, side * 0.28], soft: 0.09 })
      .add([0.07, 0.14, 0.135], CORAL_DARK, [side * 0.135, -0.28, 0.025], { turn: [0, 0, side * 0.08], soft: 0.13 })
      .done(ear, 0.018, `ear ${side}`);
    return ear;
  });

  const cap = group(head, 0, 0.275, -0.02);
  cap.rotation.x = -0.1;
  clay()
    .add([0.43, 0.135, 0.41], BLUE, [0, 0.165, 0], { fur: 0 })
    .add([0.36, 0.09, 0.35], BLUE, [0, 0.215, -0.02], { fur: 0, soft: 0.12 })
    .done(cap, 0.026, 'cap');
  sculpt()
    .feel(0.4)
    .rod(0.345, 0.36, 0.13, INK, 0, 0.03, 0)
    .ring(0.43, 0.014, PI * 2, BLUE_DARK, 0, 0.158, 0, PI / 2, 0, 0, 1, 0.955, 1)
    .ball(0.036, 0.022, 0.036, BLUE_DARK, 0, 0.312, -0.02)
    .feel(0.95)
    .ball(0.285, 0.03, 0.2, '#141b33', 0, -0.018, 0.29, 0.34)
    .feel(0.9)
    .ball(0.026, 0.026, 0.026, GOLD, -0.35, 0.03, 0.05)
    .ball(0.026, 0.026, 0.026, GOLD, 0.35, 0.03, 0.05)
    .ring(0.356, 0.015, PI, GOLD, 0, 0.012, 0.012, PI / 2)
    .rod(0.118, 0.118, 0.03, BLUE_DARK, 0, 0.185, 0.378, PI / 2 - 0.28)
    .ring(0.118, 0.014, PI * 2, GOLD, 0, 0.185, 0.392, -0.28)
    .cut(star(0.092), 0.03, GOLD, 0, 0.185, 0.386, -0.28)
    .done(cap);

  // What moves softly from one pose to the next.
  const now = { x: 0, y: 0, up: 0, happy: 0, run: 0, shut: 0, pant: 0 };
  const [from, bend, to] = [new T.Vector3(), new T.Vector3(), new T.Vector3()];

  /** Two bones of a fixed length, as one curve. The middle goes out to `out`. */
  function curl(tube, start, end, length, out) {
    const far = start.distanceTo(end);
    const high = Math.sqrt(Math.max(0, length * length - far * far)) / 2;
    bend.addVectors(start, end).multiplyScalar(0.5).addScaledVector(out, high * 1.7);
    tube.pose(start, bend, end);
  }

  const outward = [-1, 1].map((side) => new T.Vector3(side * 0.75, -0.55, -0.35).normalize());
  const forward = new T.Vector3(0, 0.1, 1).normalize();

  return {
    root,
    body,
    hands: arms.map(({ hand }) => hand),
    /** Where a hand goes, seen from the body, and how it turns. Without a place it swings with the steps. */
    reach(at, place, turn = [0, 0, 0]) {
      arms[at].free = !place;
      if (place) {
        arms[at].goal.set(...place);
        arms[at].goalTurn.set(...turn);
      }
    },
    /**
     * One step in time. `stride` is the phase of the walk, `run` how strong it is, and `lookX` and `lookY` are from -1
     * to 1. `quick` is how fast the hands follow, `alarm` lifts the ears, and `happy` closes the eyes.
     */
    move(dt, clock, { stride = 0, run = 0, lookX = 0, lookY = 0, alarm = 0, happy = 0, lean = 0, squat = 0, quick = 14 }) {
      now.x = ease(now.x, lookX, 9, dt);
      now.y = ease(now.y, lookY, 9, dt);
      now.up = ease(now.up, alarm, 9, dt);
      now.happy = ease(now.happy, happy, 10, dt);
      now.run = ease(now.run, run, 11, dt);
      const swing = Math.sin(stride) * now.run;
      const breath = Math.sin(clock * 2.2);
      body.position.y = Math.abs(Math.cos(stride)) * 0.035 * now.run + breath * 0.004 - squat * 0.07 + now.happy * Math.abs(Math.sin(clock * 8)) * 0.03;
      body.rotation.set(lean + now.run * 0.06, swing * 0.14, Math.cos(stride) * 0.045 * now.run);
      body.scale.set(1 + squat * 0.05, 1 - squat * 0.07 + breath * 0.004, 1 + squat * 0.05);

      legs.forEach(({ side, tube, foot }) => {
        const own = stride + (side > 0 ? PI : 0);
        const lift = Math.max(0, Math.cos(own)) * 0.12 * now.run;
        to.set(side * (0.125 - now.run * 0.03), 0.075 + lift, Math.sin(own) * 0.2 * now.run + 0.015);
        foot.position.copy(to);
        foot.position.z += 0.03;
        foot.rotation.set(-Math.sin(own) * 0.35 * now.run, side * 0.2 * (1 - now.run * 0.7), 0);
        from.set(side * HIP.x, HIP.y + body.position.y, 0);
        curl(tube, from, to, 0.24, forward);
      });

      const share = 1 - Math.exp(-quick * dt);
      arms.forEach((arm, at) => {
        if (arm.free) {
          arm.goal.set(arm.side * (0.315 - now.run * 0.01), 0.35 + Math.abs(swing) * 0.05 + breath * 0.004, 0.05 + swing * arm.side * 0.2);
          arm.goalTurn.set(0.1 - swing * arm.side * 0.7, 0, arm.side * 0.12);
        }

        arm.at.lerp(arm.goal, share);
        arm.turn.lerp(arm.goalTurn, share);
        arm.hand.position.copy(arm.at);
        arm.hand.rotation.set(arm.turn.x, arm.turn.y, arm.turn.z);
        from.set(arm.side * SHOULDER.x, SHOULDER.y, 0.01);
        curl(arm.tube, from, arm.at, 0.4, outward[at]);
      });

      head.rotation.set(-now.y * 0.24 + Math.sin(clock * 1.3) * 0.012 - lean * 0.7, now.x * 0.6 - swing * 0.1, -now.x * 0.07 + Math.sin(clock * 0.9) * 0.018 - swing * 0.04);
      const blink = clock % 3.9 < 0.14 || (clock + 1.3) % 9.7 < 0.13 ? 1 : 0;
      now.shut = ease(now.shut, blink, 40, dt);
      // Happy eyes close from below, and make an arc.
      const glad = Math.max(0, now.happy * 2 - 1);
      eyes.forEach(({ side, look, shine, upper, lower, brow }) => {
        look.rotation.set(-now.y * 0.35, now.x * 0.42 - side * 0.05, 0);
        upper.rotation.x = mix(-1.02 - now.up * 0.2 + now.shut * 1.72, -0.35, glad);
        lower.rotation.x = mix(0.92 + now.up * 0.1 - now.shut * 0.55, -0.35, glad);
        shine.visible = now.shut < 0.4 && glad < 0.4;
        brow.position.y = 0.205 + now.up * 0.035 + now.happy * 0.02;
        brow.rotation.set(0, side * 0.4, side * (-0.02 - now.up * 0.2));
      });
      ears.forEach((ear, at) => {
        const side = at ? 1 : -1;
        ear.rotation.z = side * (0.04 + now.up * 0.7 + Math.abs(swing) * 0.18 + Math.sin(clock * 1.6 + at) * 0.025);
        ear.rotation.x = swing * 0.12;
      });
      cap.position.y = 0.275 + now.up * 0.03 + Math.abs(swing) * 0.008;
      tail.rotation.z = Math.sin(clock * (now.happy > 0.3 ? 19 : 6.5)) * (0.25 + now.happy * 0.4);
      // Patch pants: the tongue goes out and in, and swings with the steps.
      now.pant += dt * (10 + now.run * 5);
      const pant = Math.sin(now.pant) * 0.5 + 0.5;
      const out = 0.35 + now.run * 0.2 + now.happy * 0.25;
      tongue.scale.set(1 - pant * 0.06, 1, 0.92 + out * 0.45 + pant * 0.34);
      tongue.rotation.set(0.02 + out * 0.3 + pant * 0.3, Math.sin(clock * 1.7) * 0.12 + swing * 0.3, Math.sin(clock * 1.7) * 0.08);
    },
  };
}
