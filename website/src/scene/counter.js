import * as T from 'three';
import { group, picture, sculpt } from './kit.js';

const PI = Math.PI;
const CHROME = '#d5deec';
const BUTTON = { x: 1.62, y: 0.8 };

/** A hand counter with four number wheels. Its lower edge is at 0, and its front at z = 0. */
export function makeCounter() {
  const root = group();
  sculpt()
    .feel(0.75)
    .box(2.75, 1.62, 0.8, 0.24, '#2a62d8', 0, 0.81, -0.4)
    .box(2.5, 1.36, 0.1, 0.05, '#3a76ee', 0, 0.83, -0.02)
    .feel(1)
    // A frame of metal around the wheels.
    .box(2.24, 0.13, 0.12, 0.05, CHROME, 0, 1.4, 0.06)
    .box(2.24, 0.13, 0.12, 0.05, CHROME, 0, 0.56, 0.06)
    .box(0.13, 0.97, 0.12, 0.05, CHROME, -1.055, 0.98, 0.06)
    .box(0.13, 0.97, 0.12, 0.05, CHROME, 1.055, 0.98, 0.06)
    // The knob on the side, that sets it back to zero.
    .rod(0.09, 0.09, 0.2, CHROME, -1.45, 0.98, -0.35, 0, 0, PI / 2)
    .rod(0.2, 0.2, 0.15, '#ffc93f', -1.58, 0.98, -0.35, 0, 0, PI / 2)
    .rod(0.13, 0.13, 0.02, '#e39f16', -1.66, 0.98, -0.35, 0, 0, PI / 2)
    // The lower part with the button, at the height of Patch's paw.
    .feel(0.75)
    .box(0.74, 0.8, 0.7, 0.2, '#2a62d8', BUTTON.x - 0.05, 0.4, -0.4)
    .feel(1)
    .rod(0.23, 0.26, 0.09, CHROME, BUTTON.x, BUTTON.y + 0.02, -0.36)
    .feel(0)
    .box(2.05, 0.8, 0.02, 0, '#101a33', 0, 0.98, 0.035)
    .done(root);
  const screws = sculpt().feel(1);
  for (const [x, y] of [[-1.17, 1.42], [1.17, 1.42], [-1.17, 0.24], [1.17, 0.24]]) {
    screws.ball(0.05, 0.05, 0.025, CHROME, x, y, 0.035).box(0.075, 0.014, 0.012, 0, '#6d7a96', x, y, 0.058, 0, 0, x * y);
  }
  screws.done(root);

  const plunger = group(root, BUTTON.x, BUTTON.y, -0.36);
  sculpt().feel(1).rod(0.09, 0.09, 0.3, CHROME, 0, 0.1, 0).feel(0.8).rod(0.24, 0.27, 0.13, '#ff7f69', 0, 0.28, 0).ball(0.24, 0.07, 0.24, '#ff917d', 0, 0.345, 0).done(plunger);

  // One picture with all digits goes around each wheel.
  const digits = picture(128, 1920, (pen, w, h) => {
    pen.fillStyle = '#fffdf6';
    pen.fillRect(0, 0, w, h);
    pen.fillStyle = '#17233f';
    pen.font = `700 158px ${getComputedStyle(document.documentElement).getPropertyValue('--font-text')}`;
    pen.textAlign = 'center';
    pen.textBaseline = 'middle';
    for (let digit = 0; digit < 10; digit++) {
      pen.fillText(String(digit), w / 2, (digit + 0.5) * 192 + 8);
      pen.fillRect(0, digit * 192 - 1, w, 2);
    }
  });
  const wheels = [0, 1, 2, 3].map((at) => {
    const map = at ? digits.clone() : digits;
    map.wrapT = T.RepeatWrapping;
    map.repeat.set(1, 0.108);
    // The front part of a round wheel: its edges turn away from the light.
    const shape = new T.CylinderGeometry(0.5, 0.5, 0.44, 28, 1, true, -0.86, 1.72);
    shape.rotateZ(PI / 2);
    const { uv, position } = shape.attributes;
    for (let i = 0; i < uv.count; i++) {
      uv.setXY(i, (position.getX(i) + 0.22) / 0.44, Math.asin(Math.max(-1, Math.min(1, position.getY(i) / 0.5))) / 1.72 + 0.5);
    }

    const wheel = new T.Mesh(shape, new T.MeshStandardMaterial({ map, roughness: 0.45, side: T.DoubleSide }));
    wheel.position.set(-0.735 + at * 0.49, 0.98, -0.37);
    wheel.receiveShadow = true;
    root.add(wheel);
    return { map, value: 0 };
  });

  const plate = new T.Mesh(
    new T.PlaneGeometry(1.7, 0.24),
    new T.MeshStandardMaterial({
      roughness: 0.5,
      map: picture(680, 96, (pen, w, h) => {
        pen.fillStyle = '#ffc93f';
        pen.fillRect(0, 0, w, h);
        pen.fillStyle = '#17233f';
        pen.font = `700 56px ${getComputedStyle(document.documentElement).getPropertyValue('--font-text')}`;
        pen.textAlign = 'center';
        pen.textBaseline = 'middle';
        pen.fillText('visitors today', w / 2, h / 2 + 3);
      }),
    }),
  );
  plate.position.set(0, 0.3, 0.066);
  root.add(plate);
  sculpt().feel(0.9).box(1.78, 0.31, 0.05, 0.02, '#e8a91c', 0, 0.3, 0.04).done(root);

  return {
    root,
    /** The top of the button, for the paw. */
    top: { x: BUTTON.x, y: BUTTON.y + 0.41, z: -0.36 },
    /** How far the button is down, from 0 to 1. */
    push(down) {
      plunger.position.y = BUTTON.y - down * 0.17;
    },
    /** Turns the wheels towards the number. The wheels on the left turn only when they must. */
    show(count, rate) {
      wheels.forEach((wheel, at) => {
        const goal = Math.floor(count / 10 ** (3 - at));
        wheel.value += (goal - wheel.value) * rate;
        wheel.map.offset.y = 1 - (((wheel.value % 10) + 0.5) / 10 + 0.054);
      });
    },
  };
}
