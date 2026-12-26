import { expect, test } from "vitest";
import type { Seat } from "../src/generated/Seat";
import { clock, shownOf } from "../src/standings";

const line = (number: number, time: number | null = null) => ({
  number,
  color: [0, 0, 0] as [number, number, number],
  time,
});
const seat = (number: number): Seat => ({ type: "playing", number, color: [0, 0, 0] });

test("a driver sees their rank until they finish", () => {
  const lines = [line(3, 8000), line(1), line(2)];
  expect(shownOf({ lines }, seat(1))).toEqual({ type: "rank", rank: 2 });
  expect(shownOf({ lines }, seat(3))).toEqual({ type: "table", lines, own: 3 });
});

test("a player who waits sees the race of the others", () => {
  const lines = [line(1), line(2)];
  expect(shownOf({ lines }, { type: "waiting" })).toEqual({ type: "table", lines, own: undefined });
  expect(shownOf({ lines }, seat(3))).toEqual({ type: "nothing" });
  expect(shownOf({ lines: [] }, { type: "waiting" })).toEqual({ type: "nothing" });
});

test("times are written as on the screen", () => {
  expect(clock(8345)).toBe("1:23.45");
  expect(clock(507)).toBe("0:05.07");
  expect(clock(60_000)).toBe("10:00.00");
});
