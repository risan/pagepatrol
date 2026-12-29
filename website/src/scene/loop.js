import { moving, onMotion, onView, toggleMotion } from '../lib/motion';

/**
 * Runs a scene while it is on the screen and the motion is on. `rest()` puts everything that still plays in its last
 * state, and draws that. It is called when the scene stops. An action that finds the scene stopped calls it itself.
 */
export function makeLoop({ element, view, measure, tick, draw, rest }) {
  let visible = false;
  let frame = 0;
  let last = 0;
  let easy = true;
  let rested = false;
  const speed = { start: 0, frames: 0 };

  function loop(now) {
    // A slow computer draws fewer pictures, but the scene keeps its speed.
    let passed = Math.min((now - last) / 1000, 0.3);
    last = now;
    while (passed > 0.0001) {
      const dt = Math.min(passed, 0.04);
      tick(dt);
      passed -= dt;
    }

    draw();
    watchSpeed(now);
    if (frame) {
      frame = requestAnimationFrame(loop);
      update();
    }
  }

  // A slow graphics card gets a simpler picture. Without one, the page waits for the play button.
  function watchSpeed(now) {
    speed.frames++;
    if (now - speed.start < 2500) {
      return;
    }

    if (speed.start && speed.frames < 100 && easy) {
      easy = view.ease();
      measure();
    } else if (speed.start && speed.frames < 30 && moving() && !rested) {
      rested = true;
      toggleMotion();
    }

    Object.assign(speed, { start: now, frames: 0 });
  }

  /** Starts or stops the scene, and returns whether it runs. */
  function update() {
    const run = moving() && visible && !document.hidden;
    if (run && !frame) {
      last = performance.now();
      Object.assign(speed, { start: 0, frames: 0 });
      frame = requestAnimationFrame(loop);
    } else if (!run && frame) {
      cancelAnimationFrame(frame);
      frame = 0;
      rest();
    }

    return run;
  }

  document.addEventListener('visibilitychange', update);
  onView(element, (now) => {
    visible = now;
    update();
  }, 0.02);
  onMotion(update);
  return update;
}
