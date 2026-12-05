// Visual baselines and axe at 360, 768 and 1280 (design-system §13, #126). A diff fails CI.
// Glyphs missing from the site's fonts (the ← arrow) fall back to system fonts, which differ from
// machine to machine, so it runs only in Playwright's Linux image, in CI and in
// `npm run test:visual --prefix end2end` (README, Run), which sets VISUAL.
// shortcut: signed-out pages and an HR admin's only; Employee and manager pages need a second user,
// which takes psql, missing from that image. Add them when the invite flow can make one in the UI.
import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

test.beforeEach(({}, info) => {
  test.skip(info.project.name !== "desktop", "sets its own widths");
  test.skip(!process.env.VISUAL, "runs in Playwright's Linux image: npm run test:visual");
});

async function shoot(page: Page, who: string, paths: string[]) {
  for (const width of [360, 768, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    for (const path of paths) {
      await page.goto(path);
      await page.waitForLoadState("networkidle");
      await page.evaluate(() => document.fonts.ready);
      const name = `${who}-${path === "/" ? "home" : path.slice(1).replace(/[/?=]/g, "-")}-${width}.png`;
      // each test's own email differs on every run
      await expect.soft(page).toHaveScreenshot(name, { fullPage: true, mask: [page.getByText(/@e2e\.test/)] });
      expect.soft((await new AxeBuilder({ page }).analyze()).violations, `axe on ${path} at ${width}`).toEqual([]);
    }
  }
}

test("signed-out pages match their baselines", async ({ page }) => {
  await shoot(page, "out", ["/", "/privacy", "/terms", "/sign-in", "/sign-up"]);
});

test("an HR admin's pages match their baselines", async ({ page }) => {
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${Date.now()}-visual@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill("Brightwell");
  await page.getByRole("button", { name: "Create account" }).click();
  await page.getByRole("navigation", { name: "Main" }).waitFor();
  await shoot(page, "hr", ["/", "/setup", "/people", "/people/new", "/people/import", "/settings?section=leave"]);
});
