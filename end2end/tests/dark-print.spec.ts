// Dark mode and print (#127, design-system §1 and §13): axe passes on the main pages with the OS set
// to dark, the signed-out homepage stays light, and printing drops the app's chrome.
import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page, path: string) {
  expect((await new AxeBuilder({ page }).analyze()).violations, `axe in dark on ${path}`).toEqual([]);
}

async function signUp(page: Page, id: string) {
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
}

const bg = (page: Page) => page.evaluate(() => getComputedStyle(document.body).backgroundColor);

test("dark mode passes axe on the app, and the signed-out homepage stays light", async ({ page }, info) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  expect(await bg(page)).not.toBe("rgb(14, 19, 27)");
  await page.goto("/sign-in");
  expect(await bg(page)).toBe("rgb(14, 19, 27)");
  await noAxeViolations(page, "/sign-in");

  await signUp(page, `${Date.now()}-${info.project.name}-dark`);
  for (const path of ["/", "/setup", "/people", "/people/new", "/leave", "/settings?section=leave"]) {
    await page.goto(path);
    await page.waitForLoadState("networkidle");
    await noAxeViolations(page, path);
  }
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "People" }).click();
  await page.getByRole("link", { name: "Jordan Lee" }).first().click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Jordan Lee");
  await noAxeViolations(page, "S9");
});

test("printing the S9 record and team leave drops the rail, top bar and buttons", async ({ page }, info) => {
  test.skip(info.project.name !== "desktop", "print layout doesn't depend on the screen size");
  await signUp(page, `${Date.now()}-${info.project.name}-print`);
  await page.emulateMedia({ media: "print", colorScheme: "dark" });
  await page.goto("/people");
  await page.getByRole("link", { name: "Jordan Lee" }).first().click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Jordan Lee");
  await expect(page.getByRole("navigation", { name: "Main" })).toBeHidden();
  await expect(page.locator("header.top")).toBeHidden();
  await expect(page.locator("button:visible, .btn:visible")).toHaveCount(0);
  // print ignores the dark setting
  expect(await bg(page)).toBe("rgb(255, 255, 255)");

  await page.goto("/leave");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Team leave");
  await expect(page.getByRole("navigation", { name: "Main" })).toBeHidden();
  await expect(page.locator("button:visible, .btn:visible")).toHaveCount(0);
});
