import * as T from 'three';
import { clay } from './clay.js';
import { group, sculpt } from './kit.js';

const PI = Math.PI;

/** A toy hammer that squeaks. The hand holds it at 0, its handle goes up, and it hits to the front. */
export function makeHammer(parent) {
  const root = group(parent);
  sculpt()
    .feel(0.6)
    .rod(0.021, 0.026, 0.46, '#ffc52e', 0, 0.13, 0)
    .ball(0.034, 0.03, 0.034, '#f2a81c', 0, -0.1, 0)
    .done(root);
  const head = group(root, 0, 0.4, 0);
  const parts = sculpt().feel(0.75);
  // The folds in the middle, and a cap at each end.
  [-1.5, -0.5, 0.5, 1.5].forEach((at) => parts.rod(0.082, 0.098, 0.028, '#f4503c', 0, 0, at * 0.05 - 0.012, PI / 2).rod(0.098, 0.082, 0.028, '#f4503c', 0, 0, at * 0.05 + 0.012, PI / 2));
  for (const side of [-1, 1]) {
    parts.rod(0.108, 0.108, 0.07, '#ffd24a', 0, 0, side * 0.14, PI / 2).ball(0.108, 0.108, 0.035, '#ffde70', 0, 0, side * 0.172);
  }
  parts.done(head);
  root.visible = false;

  return {
    root,
    /** Presses the head together, from 0 to 1. */
    squeeze(much) {
      head.scale.set(1 + much * 0.18, 1 + much * 0.18, 1 - much * 0.4);
    },
  };
}

/** A vacuum cleaner. It stands on the ground at 0, and its mouth looks to the front. */
export function makeVacuum(parent) {
  const root = group(parent);
  sculpt()
    .feel(0.75)
    .box(0.42, 0.1, 0.2, 0.045, '#23a16b', 0, 0.062, 0.03)
    .box(0.4, 0.035, 0.05, 0.015, '#17233f', 0, 0.03, 0.125)
    .rod(0.045, 0.045, 0.03, '#17233f', -0.19, 0.045, -0.05, 0, 0, PI / 2)
    .rod(0.045, 0.045, 0.03, '#17233f', 0.19, 0.045, -0.05, 0, 0, PI / 2)
    .feel(1)
    .ball(0.028, 0.02, 0.012, '#fff3b0', 0, 0.09, 0.132)
    .done(root);
  // The handle leans to the back, to the hands.
  const stick = group(root, 0, 0.1, 0);
  stick.rotation.x = -0.52;
  sculpt()
    .feel(0.8)
    .rod(0.05, 0.06, 0.12, '#1c7f55', 0, 0.05, 0)
    .rod(0.018, 0.018, 0.7, '#d5deec', 0, 0.4, 0)
    .rod(0.028, 0.028, 0.2, '#17233f', 0, 0.72, -0.05, 0.75)
    .done(stick);
  const bag = group(stick, 0, 0.29, -0.035);
  clay()
    .add([0.115, 0.17, 0.1], '#ffd24a', [0, 0, 0], { fur: 0 })
    .add([0.05, 0.05, 0.05], '#f2a81c', [0, 0.17, 0], { fur: 0, soft: 0.05 })
    .done(bag, 0.022);
  root.visible = false;

  return {
    root,
    /** The bag grows with what is in it, and shakes while it runs. */
    fill(full, shake) {
      bag.scale.set(0.8 + full * 0.5 + shake * 0.05, 0.9 + full * 0.2 - shake * 0.04, 0.8 + full * 0.5 + shake * 0.05);
    },
  };
}

/** The hand with the hammer on the shoulder, for a walk. */
export const SHOULDERED = [[-0.3, 0.56, 0.2], [-0.62, 0, 0.3]];

const clamp = (value) => Math.min(1, Math.max(0, value));
const during = (time, from, to) => clamp((time - from) / (to - from)) ** 2 * (3 - 2 * clamp((time - from) / (to - from)));

const FACE = new T.Vector3(0, 0.4, 0.19);
const [target, tilt] = [new T.Vector3(), new T.Euler()];

/**
 * Swings the hammer once, to the ground or, with `wall`, to that place in the world. `time` is 0 at the start, and the
 * hammer hits at 1. Returns the rest of the pose.
 */
export function swing(patch, hammer, time, wall) {
  const back = during(time, 0, 0.6);
  const down = time < 0.72 ? 0 : clamp((time - 0.72) / 0.28) ** 2;
  const low = down * (1 - during(time, 1.25, 1.7));
  const high = back * (1 - down);
  const turn = wall ? 0.3 : 1.65;
  target.set(-0.1, 0.43, 0.4);
  if (wall) {
    // The hand goes where the front of the hammer touches the wall.
    patch.body.worldToLocal(target.copy(wall)).sub(FACE.clone().applyEuler(tilt.set(turn, 0, 0)));
  }

  const mix = (from, to) => from + (to - from) * low;
  patch.reach(0, [mix(-0.3 - high * 0.13, target.x), mix(0.55 + high * 0.42, target.y), mix(0.26 - high * 0.1, target.z)], [mix(-0.3 - high * 0.6, turn), 0, high * 0.35]);
  hammer.squeeze(time > 1 && time < 1.5 ? Math.sin((time - 1) * 2 * PI) : 0);
  return { lean: low * (wall ? 0.12 : 0.3) - high * 0.1, squat: wall ? 0 : low * 0.6, quick: 40 };
}
