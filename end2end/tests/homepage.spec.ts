import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

async function pageIsComplete(page: Page) {
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Your people’s records, in one place you can trust.");
  await expect(page.getByRole("img", { name: /The employee record for Marisol Ortega/ })).toBeVisible();
  await expect(page.getByRole("table", { name: /Sample rows from the November payroll export/ })).toBeVisible();
  await expect(page.getByRole("heading", { name: "What HRMS isn’t" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Start with your own company’s records." })).toBeVisible();
  for (const link of await page.getByRole("link", { name: "Create account" }).all()) {
    await expect(link).toHaveAttribute("href", "/sign-up");
  }
  await expect(page.getByRole("link", { name: "Sign in" }).first()).toHaveAttribute("href", "/sign-in");
}

test("P1 signed out: the homepage, its demos, and no third-party requests", async ({ page }) => {
  const others: string[] = [];
  page.on("request", (r) => {
    if (!r.url().startsWith("http://127.0.0.1:3000/")) others.push(r.url());
  });
  await page.goto("/");
  await pageIsComplete(page);
  await noAxeViolations(page);

  // Reveal shows the sample salary and logs it, for screen readers too
  const salary = page.locator("#amt");
  await expect(salary).toHaveAccessibleName("Hidden");
  await page.getByRole("button", { name: "Reveal" }).click();
  await expect(salary).toHaveAccessibleName("USD 4,850.00 per month");
  await expect(page.getByRole("list").first().getByRole("listitem").first()).toHaveText("Salary revealed by youJust now");
  await page.getByRole("button", { name: "Hide" }).click();
  await expect(salary).toHaveAccessibleName("Hidden");

  // View as Manager: pay isn't shown
  await page.getByRole("button", { name: "Manager" }).click();
  await expect(page.getByRole("button", { name: "Manager" })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText("Not shown. Managers see job, leave and contact details, never pay, bank or ID.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Reveal" })).toBeHidden();
  await noAxeViolations(page);

  await page.getByRole("link", { name: "Create account" }).first().click();
  await expect(page).toHaveURL("/sign-up");
  expect(others).toEqual([]);
});

test("P1 headline sizes, and no sideways scroll at 390px", async ({ page }) => {
  const h1 = page.getByRole("heading", { level: 1 });
  for (const [width, size] of [[1280, "64px"], [900, "46px"], [390, "34px"]] as const) {
    await page.setViewportSize({ width, height: 844 });
    await page.goto("/");
    await expect(h1).toHaveCSS("font-size", size);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});

test.describe("without JavaScript", () => {
  test("P1 is complete and readable", async ({ page }) => {
    // the app's script and wasm never load, so nothing hydrates; axe still needs the page's JS engine
    await page.route(/\/pkg\/.*\.(js|wasm)$/, (r) => r.abort());
    await page.goto("/");
    await pageIsComplete(page);
    await noAxeViolations(page);
  });
});
