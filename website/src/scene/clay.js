import * as T from 'three';
import { paint, toy } from './kit.js';

const mix = (a, b, t) => a + (b - a) * t;
const clamp = (value) => Math.min(1, Math.max(0, value));
/** So many thin layers make the fur. */
const LAYERS = 12;
const LENGTH = 0.025;
/** And so many hairs stand side by side in one unit. */
const DENSE = '56.0';

const known = new Map();

/** The distance to an egg shape: less than 0 is inside. */
function egg(size, x, y, z) {
  const rx = size[0];
  const ry = size[1];
  const rz = size[2];
  // Math.hypot() is much slower, and this runs a million times.
  const a = x / rx;
  const b = y / ry;
  const c = z / rz;
  const far = Math.sqrt(a * a + b * b + c * c);
  const steep = Math.sqrt((a * a) / (rx * rx) + (b * b) / (ry * ry) + (c * c) / (rz * rz));
  return steep < 1e-6 ? -Math.min(rx, ry, rz) : (far * (far - 1)) / steep;
}

/**
 * Collects eggs that flow into each other like soft clay, and makes one smooth surface of them. `soft` is how wide
 * the seam between two eggs is. `spot` only changes the color, and `cut` makes a hole.
 */
export function clay() {
  const parts = [];
  const spots = [];

  function part(size, color, at, { soft = 0.08, turn = [0, 0, 0], fur = 1, cut = false } = {}) {
    const back = new T.Matrix4().compose(new T.Vector3(...at), new T.Quaternion().setFromEuler(new T.Euler(...turn)), new T.Vector3(1, 1, 1)).invert().elements;
    return { size, color: new T.Color(color), back, soft, fur, cut };
  }

  function far(one, x, y, z) {
    const m = one.back;
    return egg(one.size, m[0] * x + m[4] * y + m[8] * z + m[12], m[1] * x + m[5] * y + m[9] * z + m[13], m[2] * x + m[6] * y + m[10] * z + m[14]);
  }

  /** The distance to the whole surface. With `look`, that object also gets the color and the fur of the place. */
  function distance(x, y, z, look) {
    let all = 1e3;
    for (const one of parts) {
      const own = far(one, x, y, z);
      const near = one.cut ? -own : own;
      const sign = one.cut ? -1 : 1;
      const share = clamp(0.5 + (0.5 * sign * (all - near)) / one.soft);
      all = mix(all, near, share) - sign * one.soft * share * (1 - share);
      if (look) {
        const tint = one.cut ? clamp((share - 0.35) * 6) : share;
        look.color.lerp(one.color, tint);
        look.fur = mix(look.fur, one.fur, tint);
      }
    }

    return all;
  }

  function build(cell) {
    const box = new T.Box3();
    for (const { size, back, cut } of parts) {
      if (!cut) {
        const middle = new T.Vector3().applyMatrix4(new T.Matrix4().fromArray(back).invert());
        const reach = Math.max(...size) + 0.03;
        box.expandByPoint(middle.clone().addScalar(reach)).expandByPoint(middle.subScalar(reach));
      }
    }

    const [ox, oy, oz] = box.min.toArray();
    const [nx, ny, nz] = box.getSize(new T.Vector3()).toArray().map((side) => Math.ceil(side / cell / 4) * 4 + 1);
    const field = new Float32Array(nx * ny * nz);
    const id = (x, y, z) => x + nx * (y + ny * z);
    // Blocks that are far from the surface need only one measurement.
    for (let bz = 0; bz < nz; bz += 4) {
      for (let by = 0; by < ny; by += 4) {
        for (let bx = 0; bx < nx; bx += 4) {
          const rough = distance(ox + (bx + 1.5) * cell, oy + (by + 1.5) * cell, oz + (bz + 1.5) * cell);
          const skip = Math.abs(rough) > cell * 7;
          for (let z = bz; z < Math.min(nz, bz + 4); z++) {
            for (let y = by; y < Math.min(ny, by + 4); y++) {
              for (let x = bx; x < Math.min(nx, bx + 4); x++) {
                field[id(x, y, z)] = skip ? rough : distance(ox + x * cell, oy + y * cell, oz + z * cell);
              }
            }
          }
        }
      }
    }

    // One point in each small cube that the surface goes through, and one tile for each edge that it cuts.
    const corners = [0, 1, 2, 3, 4, 5, 6, 7].map((at) => [at & 1, (at >> 1) & 1, at >> 2]);
    const edges = corners.flatMap((_, a) => [1, 2, 4].filter((bit) => !(a & bit)).map((bit) => [a, a | bit]));
    const points = new Int32Array(field.length).fill(-1);
    const [place, way, color, feel, fur, index] = [[], [], [], [], [], []];
    const look = { color: new T.Color(), fur: 1 };
    const values = new Float32Array(8);
    for (let z = 0; z < nz - 1; z++) {
      for (let y = 0; y < ny - 1; y++) {
        for (let x = 0; x < nx - 1; x++) {
          let inside = 0;
          for (let at = 0; at < 8; at++) {
            values[at] = field[id(x + (at & 1), y + ((at >> 1) & 1), z + (at >> 2))];
            inside += values[at] < 0 ? 1 : 0;
          }

          if (inside === 0 || inside === 8) {
            continue;
          }

          const sum = [0, 0, 0];
          let amount = 0;
          for (const [a, b] of edges) {
            if (values[a] < 0 !== values[b] < 0) {
              const t = values[a] / (values[a] - values[b]);
              sum.forEach((_, axis) => (sum[axis] += mix(corners[a][axis], corners[b][axis], t)));
              amount++;
            }
          }

          let own = [ox + (x + sum[0] / amount) * cell, oy + (y + sum[1] / amount) * cell, oz + (z + sum[2] / amount) * cell];
          let slope;
          // Moves the point onto the real surface, so that the steps of the grid do not show.
          for (let round = 0; round < 2; round++) {
            const [px, py, pz] = own;
            const h = 0.004;
            slope = [distance(px + h, py, pz) - distance(px - h, py, pz), distance(px, py + h, pz) - distance(px, py - h, pz), distance(px, py, pz + h) - distance(px, py, pz - h)];
            const size = Math.hypot(...slope) || 1;
            slope = slope.map((value) => value / size);
            const gap = distance(px, py, pz) / Math.max(0.4, size / h / 2);
            own = own.map((value, axis) => value - slope[axis] * gap);
          }

          look.color.copy(parts[0].color);
          look.fur = parts[0].fur;
          distance(...own, look);
          for (const spot of spots) {
            look.color.lerp(spot.color, clamp(0.5 - far(spot, ...own) / spot.soft));
          }

          points[id(x, y, z)] = place.length / 3;
          place.push(...own);
          way.push(...slope);
          color.push(look.color.r, look.color.g, look.color.b);
          feel.push(0.08, 0);
          fur.push(look.fur);
        }
      }
    }

    for (let z = 1; z < nz - 1; z++) {
      for (let y = 1; y < ny - 1; y++) {
        for (let x = 1; x < nx - 1; x++) {
          const inside = field[id(x, y, z)] < 0;
          const tile = (a, b, c, d) => (inside ? index.push(a, b, c, a, c, d) : index.push(a, c, b, a, d, c));
          if (inside !== field[id(x + 1, y, z)] < 0) {
            tile(points[id(x, y - 1, z - 1)], points[id(x, y, z - 1)], points[id(x, y, z)], points[id(x, y - 1, z)]);
          }

          if (inside !== field[id(x, y + 1, z)] < 0) {
            tile(points[id(x - 1, y, z - 1)], points[id(x - 1, y, z)], points[id(x, y, z)], points[id(x, y, z - 1)]);
          }

          if (inside !== field[id(x, y, z + 1)] < 0) {
            tile(points[id(x - 1, y - 1, z)], points[id(x, y - 1, z)], points[id(x, y, z)], points[id(x - 1, y, z)]);
          }
        }
      }
    }

    return shape({ position: [place, 3], normal: [way, 3], color: [color, 3], feel: [feel, 2], fur: [fur, 1], rootAt: [place, 3] }, index);
  }

  const tool = {
    add(size, color, at, options) {
      parts.push(part(size, color, at, options));
      return tool;
    },
    cut: (size, color, at, options) => tool.add(size, color, at, { soft: 0.03, fur: 0, ...options, cut: true }),
    spot(size, color, at, options) {
      spots.push(part(size, color, at, { soft: 0.02, ...options }));
      return tool;
    },
    /**
     * `cell` is the size of the grid: smaller shows more detail, and takes more time to make. A shape with a name is
     * made once, for all scenes of the page.
     */
    done(parent, cell, name) {
      if (!name) {
        return dress(build(cell), parent);
      }

      if (!known.has(name)) {
        known.set(name, build(cell));
      }

      return dress(known.get(name), parent);
    },
  };
  return tool;
}

function shape(lists, index) {
  const made = new T.BufferGeometry().setIndex(index);
  Object.entries(lists).forEach(([name, [list, size]]) => made.setAttribute(name, new T.Float32BufferAttribute(list, size)));
  return made;
}

// Short fur: the same surface many times, each a little larger, with the hairs as dots.
const hair = toy(new T.MeshStandardMaterial({ vertexColors: true, transparent: true, depthWrite: false }));
const plain = hair.onBeforeCompile;
hair.onBeforeCompile = (shader) => {
  plain(shader);
  shader.vertexShader = shader.vertexShader
    .replace('#include <common>', '#include <common>\nattribute float fur;\nattribute vec3 rootAt;\nvarying float vLong;\nvarying float vLayer;')
    .replace('#include <begin_vertex>', `#include <begin_vertex>
      vLong = fur;
      vLayer = (float(gl_InstanceID) + 1.0) / ${LAYERS}.0;
      transformed += (objectNormal + vec3(0.0, -0.55, 0.0) * vLayer * vLayer) * vLayer * fur * ${LENGTH};`)
    .replace('spotAt = position;', 'spotAt = rootAt;');
  shader.fragmentShader = shader.fragmentShader
    .replace('#include <common>', '#include <common>\nvarying float vLong;\nvarying float vLayer;')
    .replace('#include <color_fragment>', `#include <color_fragment>
      vec3 root = spotAt * ${DENSE};
      vec3 wide = fwidth(root);
      if (vLong < 0.05) {
        discard;
      }
      vec3 cell = floor(root);
      vec3 aside = vec3(speck(cell), speck(cell + 7.1), speck(cell + 13.7)) - 0.5;
      float tall = 0.45 + 0.55 * speck(cell + 3.3);
      float thick = max(0.01, 0.72 * (1.0 - vLayer / tall * 0.75));
      float hold = (1.0 - smoothstep(thick * 0.35, thick, length(fract(root) - 0.5 - aside * 0.4))) * step(vLayer, tall);
      // A hair that is thinner than a dot of the screen would blink. There, soft tufts take its place.
      float thin = smoothstep(0.3, 0.75, max(wide.x, max(wide.y, wide.z)));
      float tuft = 0.12 + 0.88 * smoothstep(0.2, 0.8, cloudy(spotAt * 18.0));
      hold = mix(hold, 0.85 * (1.0 - smoothstep(tuft * 0.4, tuft, vLayer)), thin);
      hold *= smoothstep(0.05, 0.3, vLong);
      if (hold < 0.02) {
        discard;
      }
      diffuseColor.a = hold * 0.8;
      diffuseColor.rgb *= mix(0.86, 1.1, vLayer);`);
};
hair.customProgramCacheKey = () => 'hair';

/** A surface with its fur. */
function dress(geometry, parent) {
  const skin = new T.Mesh(geometry, paint);
  skin.castShadow = skin.receiveShadow = true;
  parent?.add(skin);
  if (!geometry.attributes.fur.array.some((long) => long > 0)) {
    return skin;
  }

  const coat = new T.InstancedMesh(geometry, hair, LAYERS);
  const still = new T.Matrix4();
  for (let at = 0; at < LAYERS; at++) {
    coat.setMatrixAt(at, still);
  }

  coat.receiveShadow = true;
  coat.name = 'fur';
  skin.add(coat);
  return skin;
}

/**
 * An arm or a leg: one soft tube that bends, so that it never comes apart. `looks` gives the thickness, the color and
 * the fur from its start (0) to its end (1).
 */
export function limb(parent, looks) {
  const [LONG, ROUND] = [22, 18];
  const amount = (LONG + 1) * (ROUND + 1);
  const [place, way] = [new Float32Array(amount * 3), new Float32Array(amount * 3)];
  const [color, feel, fur, root, index] = [[], [], [], [], []];
  const tint = new T.Color();
  const thick = [];
  for (let at = 0; at <= LONG; at++) {
    const look = looks(at / LONG);
    thick.push(look.thick);
    tint.set(look.color);
    for (let turn = 0; turn <= ROUND; turn++) {
      color.push(tint.r, tint.g, tint.b);
      feel.push(0.1, 0);
      fur.push(look.fur);
      // The hairs keep their place on the skin when the tube bends.
      const angle = (turn / ROUND) * Math.PI * 2;
      root.push(Math.cos(angle) * look.thick, at * 0.018, Math.sin(angle) * look.thick);
      if (at < LONG && turn < ROUND) {
        const a = at * (ROUND + 1) + turn;
        const b = a + ROUND + 1;
        index.push(a, a + 1, b, b, a + 1, b + 1);
      }
    }
  }

  const geometry = shape({ position: [place, 3], normal: [way, 3], color: [color, 3], feel: [feel, 2], fur: [fur, 1], rootAt: [root, 3] }, index);
  const skin = dress(geometry, parent);
  skin.frustumCulled = skin.children[0].frustumCulled = false;
  const curve = new T.QuadraticBezierCurve3();
  const [spot, ahead, side, up, out] = Array.from({ length: 5 }, () => new T.Vector3());

  return {
    /** Bends the tube from `from` to `to`. Its middle goes towards `bend`. */
    pose(from, bend, to) {
      curve.v0.copy(from);
      curve.v1.copy(bend);
      curve.v2.copy(to);
      const { position, normal } = geometry.attributes;
      side.set(0.3, 0.1, 1);
      let i = 0;
      for (let at = 0; at <= LONG; at++) {
        curve.getPoint(at / LONG, spot);
        curve.getTangent(at / LONG, ahead);
        up.crossVectors(ahead, side).normalize();
        side.crossVectors(up, ahead).normalize();
        for (let turn = 0; turn <= ROUND; turn++) {
          const angle = (turn / ROUND) * Math.PI * 2;
          out.copy(side).multiplyScalar(Math.cos(angle)).addScaledVector(up, Math.sin(angle));
          normal.setXYZ(i, out.x, out.y, out.z);
          position.setXYZ(i++, spot.x + out.x * thick[at], spot.y + out.y * thick[at], spot.z + out.z * thick[at]);
        }
      }

      position.needsUpdate = normal.needsUpdate = true;
    },
  };
}
