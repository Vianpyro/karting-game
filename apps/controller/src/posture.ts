/**
 * How the phone is held. Safari cannot lock the orientation of the page, so the controls stay
 * fixed to the phone and turn against the page.
 */

/** Clockwise degrees from the top of the phone to the top of the controls. */
export type Mount = 90 | 270;

export type Vector = { x: number; y: number };

const FULL_LOCK = 38;
const DEAD_ZONE = 2.5;
/** Flatter than this, the phone has no left or right side lower than the other. */
const FLAT = 0.25;

const radians = (degrees: number) => (degrees * Math.PI) / 180;

/** The direction of the sky across the screen, x to the right of the phone and y to its top. */
export function sky(beta: number, gamma: number): Vector {
  return {
    x: -Math.cos(radians(beta)) * Math.sin(radians(gamma)),
    y: Math.sin(radians(beta)),
  };
}

/** Which way the player holds the phone in landscape. */
export function mountOf(up: Vector | undefined, screenAngle: number): Mount {
  if (up && Math.abs(up.x) > Math.abs(up.y) && Math.abs(up.x) > FLAT) {
    return up.x > 0 ? 90 : 270;
  }
  return screenAngle === 270 ? 270 : 90;
}

/** Steering of a phone turned like a wheel. Undefined when it lies flat. */
export function tiltSteer(up: Vector, mount: Mount): number | undefined {
  if (Math.hypot(up.x, up.y) < FLAT) return undefined;
  const side = mount === 90 ? 1 : -1;
  const degrees = (Math.atan2(side * up.y, side * up.x) * 180) / Math.PI;
  const beyond = Math.max(0, Math.abs(degrees) - DEAD_ZONE) / (FULL_LOCK - DEAD_ZONE);
  return Math.sign(degrees) * Math.min(1, beyond);
}

/** The turn to give the controls inside a page the browser has already turned. */
export function pageTurn(mount: Mount, screenAngle: number): number {
  return (mount - screenAngle + 360) % 360;
}

/** A movement on the page, seen from the controls. */
export function toControls(movement: Vector, turn: number): Vector {
  const [cos, sin] = [Math.cos(radians(turn)), Math.sin(radians(turn))];
  return { x: movement.x * cos + movement.y * sin, y: movement.y * cos - movement.x * sin };
}
