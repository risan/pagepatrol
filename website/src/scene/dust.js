import { sculpt, star } from './kit.js';

const PI = Math.PI;
const between = (low, high) => low + Math.random() * (high - low);

/** Small clouds and stars that fly up, and are gone in a moment. */
export function makeDust(world) {
  const cloud = sculpt().feel(0, 0.2).ball(0.1, 0.1, 0.1, '#fff', 0, 0, 0).done();
  const spark = sculpt().feel(0.6).cut(star(0.1), 0.03, '#ffd040', 0, 0, 0).done();
  cloud.castShadow = spark.castShadow = false;
  let all = [];

  return {
    puff(x, y, z, amount, stars = false) {
      for (let i = 0; i < amount; i++) {
        const model = (stars ? spark : cloud).clone();
        world.add(model);
        const way = (i / amount) * PI * 2 + between(-0.2, 0.2);
        const fast = stars ? 1.7 : 1;
        all.push({ model, stars, x, y, z, vx: Math.cos(way) * between(0.6, 1.3) * fast, vz: Math.sin(way) * 0.6, vy: between(0.4, 1.3) * fast, age: 0, life: between(0.4, 0.7) * (stars ? 1.2 : 1), floor: y });
      }
    },
    move(dt) {
      all = all.filter((one) => {
        one.age += dt;
        one.vy -= 2.2 * dt;
        one.x += one.vx * dt;
        one.y = Math.max(one.floor, one.y + one.vy * dt);
        one.z += one.vz * dt;
        one.model.position.set(one.x, one.y, one.z);
        one.model.rotation.z = one.stars ? one.age * one.vx * 5 : 0;
        one.model.scale.setScalar(Math.max(0.01, 1 - one.age / one.life));
        if (one.age < one.life) {
          return true;
        }

        // The clouds share one shape, so only the copy goes away.
        one.model.removeFromParent();
        return false;
      });
    },
    clear() {
      all.forEach(({ model }) => model.removeFromParent());
      all = [];
    },
  };
}
