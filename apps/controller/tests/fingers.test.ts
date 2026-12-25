import { expect, test } from "vitest";
import { pressed, Slider } from "../src/fingers";
import { parseSettings } from "../src/settings";

test("steering starts where the finger lands and stops at full lock", () => {
  const slider = new Slider(300);
  expect(slider.steer).toBe(0);
  slider.move(331);
  expect(slider.steer).toBe(0.5);
  slider.move(500);
  expect(slider.steer).toBe(1);
  slider.move(469);
  expect(slider.steer, "turning back answers at once").toBe(0.5);
  slider.move(0);
  expect(slider.steer).toBe(-1);
});

test("a thumb between two buttons presses both", () => {
  const buttons = [
    ["drift", { x: 0, y: 0, radius: 50 }],
    ["brake", { x: 104, y: 0, radius: 50 }],
  ] as const;
  const under = (...xs: number[]) => [
    ...pressed(
      xs.map((x) => ({ x, y: 0 })),
      buttons.map((b) => [...b]),
    ),
  ];
  expect(under(0)).toEqual(["drift"]);
  expect(under(52)).toEqual(["drift", "brake"]);
  expect(under(0, 104)).toEqual(["drift", "brake"]);
  expect(under(200)).toEqual([]);
});

test("unknown settings fall back to the usual ones", () => {
  const usual = { steering: "touch", acceleration: "automatic" };
  expect(parseSettings(null)).toEqual(usual);
  expect(parseSettings("wheel turbo")).toEqual(usual);
  expect(parseSettings("tilt manual")).toEqual({ steering: "tilt", acceleration: "manual" });
});
