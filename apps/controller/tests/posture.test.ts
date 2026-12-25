import { describe, expect, test } from "vitest";
import { mountOf, pageTurn, sky, tiltSteer, toControls } from "../src/posture";

describe("the sky seen from the phone", () => {
  test("upright, its top points up", () => {
    const up = sky(90, 0);
    expect(up.x).toBeCloseTo(0);
    expect(up.y).toBeCloseTo(1);
  });

  test("lying on its left side, its right side points up", () => {
    expect(sky(0, -90).x).toBeCloseTo(1);
    expect(mountOf(sky(0, -70), 0)).toBe(90);
    expect(mountOf(sky(0, 70), 0)).toBe(270);
  });

  test("a phone that is flat or upright takes the side the page shows", () => {
    for (const up of [sky(0, 0), sky(80, 0), undefined]) {
      expect(mountOf(up, 0)).toBe(90);
      expect(mountOf(up, 90)).toBe(90);
      expect(mountOf(up, 270)).toBe(270);
    }
  });
});

describe("steering by tilt", () => {
  // Turning the phone clockwise moves the sky the other way across the screen.
  const turned = (degrees: number, side: 1 | -1) => ({
    x: side * Math.cos((degrees * Math.PI) / 180),
    y: side * Math.sin((degrees * Math.PI) / 180),
  });

  test.each([
    [90, 1],
    [270, -1],
  ] as const)("held at %i degrees, clockwise is right", (mount, side) => {
    expect(tiltSteer(turned(0, side), mount)).toBeCloseTo(0);
    expect(tiltSteer(turned(2, side), mount)).toBeCloseTo(0);
    expect(tiltSteer(turned(20.25, side), mount)).toBeCloseTo(0.5);
    expect(tiltSteer(turned(-20.25, side), mount)).toBeCloseTo(-0.5);
    expect(tiltSteer(turned(60, side), mount)).toBe(1);
    expect(tiltSteer(turned(-120, side), mount)).toBe(-1);
  });

  test("a flat phone says nothing", () => {
    expect(tiltSteer(sky(5, -5), 90)).toBeUndefined();
  });
});

describe("controls fixed to the phone", () => {
  test("turn against the page", () => {
    expect(pageTurn(90, 0)).toBe(90);
    expect(pageTurn(90, 90)).toBe(0);
    expect(pageTurn(90, 270)).toBe(180);
    expect(pageTurn(270, 0)).toBe(270);
  });

  test("a finger moving to their right is seen as such", () => {
    for (const [turn, movement] of [
      [0, { x: 1, y: 0 }],
      [90, { x: 0, y: 1 }],
      [180, { x: -1, y: 0 }],
      [270, { x: 0, y: -1 }],
    ] as const) {
      const seen = toControls(movement, turn);
      expect(seen.x).toBeCloseTo(1);
      expect(seen.y).toBeCloseTo(0);
    }
  });
});
