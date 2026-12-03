// End-to-end tests against a running server (TRD §16): desktop, tablet and phone sizes, axe at each.
// BASE_URL defaults to `cargo leptos watch`'s address.
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "tests",
  forbidOnly: !!process.env.CI,
  // the default is half the cores, 1 on a 2-core CI runner; each test signs up its own Company, so they run side by side
  workers: 4,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: process.env.BASE_URL ?? "http://127.0.0.1:3000",
  },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"] } },
    // Chromium at a phone size, so CI installs one browser only
    { name: "phone", use: { ...devices["Pixel 7"] } },
    // 768 wide (M9, #126): only the page-level specs, to keep the suite's run time down
    {
      name: "tablet",
      use: { ...devices["Desktop Chrome"], viewport: { width: 768, height: 1024 } },
      testMatch: /(homepage|legal|shell|perf)\.spec\.ts/,
    },
  ],
});
