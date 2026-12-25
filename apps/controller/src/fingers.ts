import type { Vector } from "./posture";

/** Pixels from the centre to full lock. */
const REACH = 62;
/** A finger this much outside a button still presses it. */
const MARGIN = 1.18;

export type Circle = Vector & { radius: number };

/** Steering with a finger, from wherever it lands. */
export class Slider {
  #centre: number;
  #at: number;

  constructor(at: number) {
    this.#centre = at;
    this.#at = at;
  }

  /** The centre follows a finger that goes too far, so that turning back answers at once. */
  move(at: number): void {
    this.#at = at;
    this.#centre = Math.min(Math.max(this.#centre, at - REACH), at + REACH);
  }

  get steer(): number {
    return (this.#at - this.#centre) / REACH;
  }
}

/** Buttons under any finger. One thumb between two buttons presses both. */
export function pressed<Name>(
  fingers: Iterable<Vector>,
  buttons: Iterable<[Name, Circle]>,
): Set<Name> {
  const all = [...buttons];
  const found = new Set<Name>();
  for (const finger of fingers) {
    for (const [name, circle] of all) {
      if (Math.hypot(finger.x - circle.x, finger.y - circle.y) < circle.radius * MARGIN) {
        found.add(name);
      }
    }
  }
  return found;
}
