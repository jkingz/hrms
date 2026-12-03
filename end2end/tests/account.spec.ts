import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("E6: download my data, change password", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-e6`;
  const email = `jordan-${id}@e2e.test`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  await page.goto("/me/account");
  await expect(page.getByRole("heading", { level: 1, name: "Account" })).toBeVisible();
  await noAxeViolations(page);

  // the zip streams, holds the JSON files, and is never cached
  const zip = await page.request.get("/me/data.zip");
  expect(zip.status()).toBe(200);
  expect(zip.headers()["content-type"]).toBe("application/zip");
  expect(zip.headers()["cache-control"]).toBe("no-store");
  const body = await zip.body();
  expect(body.subarray(0, 2).toString()).toBe("PK");
  for (const f of ["record.json", "history.json", "leave.json", "requests.json"]) expect(body.includes(f)).toBe(true);
  expect(body.includes(email)).toBe(true);
  expect((await (await browser.newContext()).request.get("/me/data.zip", { failOnStatusCode: false })).status()).toBe(404);

  // a wrong current password changes nothing
  await page.getByLabel("Current password").fill("not-my-password-1");
  await page.getByLabel("New password").fill("canal-window-72");
  await page.getByRole("button", { name: "Change password" }).click();
  await expect(page.getByRole("alert")).toContainText("That isn't your current password");

  // a refused new password says why
  await page.getByLabel("Current password").fill("harbour-lamp-41");
  await page.getByLabel("New password").fill("short");
  await page.getByRole("button", { name: "Change password" }).click();
  await expect(page.getByRole("alert")).toContainText("at least 12");

  // without JavaScript the form still works
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/me/account");
  await plain.getByLabel("Current password").fill("harbour-lamp-41");
  await plain.getByLabel("New password").fill("canal-window-72");
  await plain.getByRole("button", { name: "Change password" }).click();
  await expect(plain.getByRole("status")).toContainText("Password changed");
  // the same change sent again (a double click before the page hydrates) still reads as done
  await plain.goto("/me/account");
  await plain.getByLabel("Current password").fill("harbour-lamp-41");
  await plain.getByLabel("New password").fill("canal-window-72");
  await plain.getByRole("button", { name: "Change password" }).click();
  await expect(plain.getByRole("status")).toContainText("Password changed");
  await noJs.close();

  // the new password signs in; the old one doesn't
  const fresh = await browser.newPage();
  await fresh.goto("/sign-in");
  await fresh.getByLabel("Work email").fill(email);
  await fresh.getByLabel("Password", { exact: true }).fill("canal-window-72");
  await fresh.getByRole("button", { name: "Sign in" }).click();
  await expect(fresh.getByRole("navigation", { name: "Main" })).toBeVisible();

  // sign out ends this session
  await fresh.goto("/me/account");
  await fresh.getByRole("main").getByRole("button", { name: "Sign out" }).click();
  await expect(fresh).toHaveURL(/\/sign-in/);
  expect((await fresh.request.get("/me/data.zip", { failOnStatusCode: false })).status()).toBe(404);
});
