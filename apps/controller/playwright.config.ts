import { defineConfig, devices } from "@playwright/test";

const { CHROMIUM } = process.env;

export default defineConfig({
  testDir: "tests/e2e",
  forbidOnly: !!process.env.CI,
  reporter: "list",
  use: { viewport: { width: 390, height: 844 }, hasTouch: true },
  projects: [
    {
      name: "chromium",
      use: {
        browserName: "chromium",
        ...(CHROMIUM && { launchOptions: { executablePath: CHROMIUM } }),
      },
    },
    // Its Linux build has no WebRTC, so it only shows the page.
    { name: "webkit", testMatch: "page.test.ts", use: devices["iPhone 15"] },
  ],
});
