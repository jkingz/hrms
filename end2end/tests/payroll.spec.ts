import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

const noSidewaysScroll = async (page: Page) =>
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);

test("S16 Payroll readiness: flags link to their fix, values stay masked, only HR opens it", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-payroll`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const profile = page.url();

  // January 2026: Ruth is a Starter with no bank account
  await page.goto("/payroll?m=2026-01");
  await expect(page.getByRole("heading", { level: 2, name: "January 2026" })).toBeVisible();
  const ruth = page.getByRole("table", { name: "Rows" }).getByRole("row", { name: /Ruth Alvarez/ });
  await expect(ruth).toContainText("Starter");
  await expect(ruth).toContainText("Starts 2026-01-05");
  await expect(ruth.getByRole("img", { name: "Hidden", exact: true })).toBeVisible();
  await expect(ruth).toContainText("a month");
  await expect(ruth).toContainText("Missing");
  await noAxeViolations(page);
  await noSidewaysScroll(page);

  await page.getByRole("region", { name: "To fix" }).getByRole("link", { name: "Ruth Alvarez has no bank account" }).click();
  await expect(page.getByRole("form", { name: "Edit bank and ID" })).toBeVisible();
  await page.getByRole("textbox", { name: /^Account number/ }).fill("55519384412");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("region", { name: "Bank and ID" }).getByRole("status")).toHaveText("Saved");

  await page.goto("/payroll?m=2026-01");
  await expect(ruth.getByRole("img", { name: "Hidden, ends in 4412" })).toBeVisible();
  await expect(page.getByRole("region", { name: "To fix" })).toContainText("Nothing to fix.");
  const html = await (await page.request.get("/payroll?m=2026-01")).text();
  expect(html).toContain("Ruth Alvarez");
  for (const secret of ["55519384412", "3,900", "3900.00"]) expect(html).not.toContain(secret);

  // plain links, so it works without JavaScript; the month before has no one
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const p = await plain.newPage();
  await p.goto("/payroll?m=2026-02");
  await expect(p.getByText("Nothing changed in February")).toBeVisible();
  await p.goto("/payroll?m=2026-01");
  await p.getByRole("link", { name: "Previous month" }).click();
  await expect(p.getByText("No one works here in December 2025.")).toBeVisible();
  await plain.close();

  // Ruth, an Employee, gets the 403
  await page.goto(profile);
  const login = page.getByRole("region", { name: "Login" });
  await login.getByRole("button", { name: "Invite" }).click();
  const link = await login.getByLabel("One-time link").inputValue();
  await page.context().clearCookies();
  await page.goto(link);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByRole("button", { name: "Set password & continue" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeAttached();
  await page.goto("/payroll?m=2026-01");
  await expect(page.getByRole("heading", { name: "This page is for HR admins" })).toBeVisible();
  await expect(page.getByText("Ruth Alvarez has")).toHaveCount(0);
});
