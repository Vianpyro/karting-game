import { type ChildProcess, spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { test as base, expect } from "@playwright/test";

const PROGRAMS = new URL("../../../../target/debug/", import.meta.url).pathname;
const PORT = 18_080;

type Station = { invitation: string; inputs: string[]; stop: () => void };
type Road = "direct" | "relayed";

/** The real server and a station without a game, one of each per worker. */
export const test = base.extend<{ road: Road; station: Station }, { server: string }>({
  road: ["direct", { option: true }],
  server: [
    // biome-ignore lint/correctness/noEmptyPattern: Playwright reads the names of the parameters.
    async ({}, use, { parallelIndex }) => {
      const port = PORT + parallelIndex;
      const origin = `http://127.0.0.1:${port}`;
      const server = spawn(`${PROGRAMS}server`, {
        env: {
          KARTING_ORIGIN: origin,
          KARTING_PAGE: "dist",
          KARTING_LISTEN: `127.0.0.1:${port}`,
          KARTING_PLAY: `localhost:${port}`,
          KARTING_PLAY_LISTEN: `127.0.0.1:${port}`,
        },
        stdio: "inherit",
      });
      await expect
        .poll(() =>
          fetch(`${origin}/health`).then(
            ({ ok }) => ok,
            () => false,
          ),
        )
        .toBe(true);
      await use(origin);
      server.kill();
    },
    { scope: "worker" },
  ],
  station: async ({ road, server }, use) => {
    const program: ChildProcess = spawn(`${PROGRAMS}examples/station`, [server, road], {
      stdio: ["ignore", "pipe", "inherit"],
    });
    const lines: string[] = [];
    if (program.stdout) createInterface(program.stdout).on("line", (line) => lines.push(line));
    await expect.poll(() => lines.length).toBeGreaterThan(0);
    const [invitation = ""] = lines.splice(0, 1);
    await use({ invitation, inputs: lines, stop: () => program.kill() });
    program.kill();
  },
});

export { expect };
