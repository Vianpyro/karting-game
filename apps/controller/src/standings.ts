import type { Line } from "./generated/Line";
import type { Seat } from "./generated/Seat";
import type { Standings } from "./generated/Standings";

/** What a phone shows of the race. */
export type Shown =
  | { type: "nothing" }
  /** While driving, when a glance is all there is time for. */
  | { type: "rank"; rank: number }
  /** To a player who has finished or waits. */
  | { type: "table"; lines: Line[]; own: number | undefined };

export function shownOf({ lines }: Standings, seat: Seat): Shown {
  if (lines.length === 0) return { type: "nothing" };
  if (seat.type === "waiting") return { type: "table", lines, own: undefined };
  const place = lines.findIndex((line) => line.number === seat.number);
  const own = lines[place];
  if (!own) return { type: "nothing" };
  if (own.time === null) return { type: "rank", rank: place + 1 };
  return { type: "table", lines, own: own.number };
}

/** From hundredths of a second, as on the screen of the game. */
export function clock(time: number): string {
  const seconds = Math.floor(time / 100);
  const two = (value: number) => String(value).padStart(2, "0");
  return `${Math.floor(seconds / 60)}:${two(seconds % 60)}.${two(time % 100)}`;
}
