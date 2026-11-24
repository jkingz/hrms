import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

async function isDraft(page: Page, title: string) {
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
  await expect(page.getByRole("note")).toContainText("Draft, not legal advice.");
  await expect(page.getByRole("contentinfo").getByRole("link", { name: `${title === "Terms" ? "Terms" : "Privacy"} (draft)` }))
    .toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("contentinfo").locator("[aria-current]")).toHaveCount(1);
  await noAxeViolations(page);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
    page.viewportSize()!.width,
  );
}

test("P2 and P3 are reached from P1's footer, are marked draft, and lead back home", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("contentinfo").getByRole("link", { name: "Privacy (draft)" }).click();
  await expect(page).toHaveURL("/privacy");
  await isDraft(page, "Privacy policy");
  const main = page.getByRole("main");
  await expect(main.getByRole("row", { name: /Managers/ })).toContainText("Never pay, bank or ID.");
  await expect(main).toContainText("every reveal is logged");
  await expect(main).toContainText("No analytics, tracking or advertising.");
  // every unknown says "to confirm" rather than inventing it
  await expect(main.getByText("to confirm", { exact: true })).toHaveCount(6);

  await page.getByRole("contentinfo").getByRole("link", { name: "Terms (draft)" }).click();
  await expect(page).toHaveURL("/terms");
  await isDraft(page, "Terms");
  await expect(page.getByRole("main").getByText("to confirm", { exact: true })).toHaveCount(4);

  await page.getByRole("link", { name: "Back to homepage" }).first().click();
  await expect(page).toHaveURL("/");
  await expect(page.getByRole("contentinfo").locator("[aria-current]")).toHaveCount(0);
});

test.describe("without JavaScript", () => {
  test("P2 and P3 are complete", async ({ page }) => {
    // the app's script and wasm never load, so nothing hydrates; axe still needs the page's JS engine
    await page.route(/\/pkg\/.*\.(js|wasm)$/, (r) => r.abort());
    await page.goto("/privacy");
    await isDraft(page, "Privacy policy");
    await page.goto("/terms");
    await isDraft(page, "Terms");
  });
});
