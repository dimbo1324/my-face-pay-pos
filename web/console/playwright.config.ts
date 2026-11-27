import { defineConfig, devices } from "@playwright/test";

const DEV_SERVER_PORT = 5178;
const BASE_URL = `http://127.0.0.1:${DEV_SERVER_PORT}`;
const BROWSER_CHANNEL = process.env.FACEPAY_E2E_BROWSER_CHANNEL || undefined;

export default defineConfig({
  testDir: "./e2e",
  outputDir: "../../out/test-results/web-console-e2e",
  fullyParallel: true,
  workers: process.env.CI ? 2 : 3,
  timeout: 60_000,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 2 : 0,
  reporter: [
    ["list"],
    ["junit", { outputFile: "../../out/test-results/web-console-e2e/junit.xml" }],
  ],
  use: {
    baseURL: BASE_URL,
    trace: "on-first-retry",
    viewport: { width: 1440, height: 900 },
  },
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        viewport: { width: 1440, height: 900 },
        channel: BROWSER_CHANNEL,
      },
    },
  ],
  webServer: {
    command: `pnpm exec vite --host 127.0.0.1 --port ${DEV_SERVER_PORT} --strictPort`,
    url: BASE_URL,
    reuseExistingServer: !process.env.CI,
  },
});
