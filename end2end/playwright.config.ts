// End-to-end tests against a running server (TRD §16): desktop and phone sizes, axe at each.
// BASE_URL defaults to `cargo leptos watch`'s address.
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "tests",
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: process.env.BASE_URL ?? "http://127.0.0.1:3000",
  },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"] } },
    // Chromium at a phone size, so CI installs one browser only
    { name: "phone", use: { ...devices["Pixel 7"] } },
  ],
});
