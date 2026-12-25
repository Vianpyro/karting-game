import { defineConfig } from "vitest/config";

export default defineConfig({
  // Safari 16.4 is the first with a wake lock.
  build: { target: ["safari16.4", "chrome111", "firefox114"] },
  server: { fs: { allow: ["../.."] } },
  test: { include: ["tests/*.test.ts"] },
});
