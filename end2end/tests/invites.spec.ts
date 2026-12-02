import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("HR invites an Employee on S9, the link works once, and Resend revokes the old link", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-invite`;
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
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  const login = page.getByRole("region", { name: "Login" });
  await expect(login).toContainText("No login yet");
  await noAxeViolations(page);
  await login.getByRole("button", { name: "Invite" }).click();
  const link = login.getByLabel("One-time link");
  await expect(link).toHaveValue(new RegExp(`/invite/[0-9a-f]{64}$`));
  await expect(login.getByRole("button", { name: "Copy" })).toBeVisible();
  await login.getByRole("button", { name: "Copy" }).click();
  await expect(login.getByRole("status")).toHaveText("Copied");
  await noAxeViolations(page);
  const first = await link.inputValue();

  // after a reload the link is gone: "Invited, expires <date>" and Resend
  await page.reload();
  await expect(login).toContainText(/Invited, expires \d{4}-\d{2}-\d{2}/);
  await expect(login.getByLabel("One-time link")).toHaveCount(0);
  await login.getByRole("button", { name: "Resend" }).click();
  const second = await login.getByLabel("One-time link").inputValue();
  expect(second).not.toBe(first);

  // the Employee opens links on their own device
  const ctx = await browser.newContext(info.project.use);
  const phone = await ctx.newPage();
  await phone.goto(first);
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText("Ask HR for a new link");
  await noAxeViolations(phone);

  await phone.goto(second);
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText("Set your password");
  await expect(phone.getByText(`Brightwell ${id}`)).toBeVisible();
  await expect(phone.getByText("Invited by Jordan Lee")).toBeVisible();
  await noAxeViolations(phone);
  await phone.getByLabel("Password", { exact: true }).fill("short");
  await phone.getByRole("button", { name: "Set password & continue" }).click();
  await expect(phone.getByRole("alert")).toContainText("at least 12 characters");
  await phone.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await phone.getByRole("button", { name: "Set password & continue" }).click();
  await expect(phone.getByRole("navigation", { name: "Main" })).toBeVisible();

  // used once: the same link now asks for a new one, and the Employee is no longer invited
  await phone.goto(second);
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText("Ask HR for a new link");
  await page.reload();
  await expect(login).toContainText("Active");

  // Reset password: a new link, a new password, and the Employee's other session ends
  await login.getByRole("button", { name: "Reset password" }).click();
  const reset = await login.getByLabel("One-time link").inputValue();
  const other = await browser.newContext(info.project.use);
  const fresh = await other.newPage();
  await fresh.goto(reset);
  await expect(fresh.getByRole("heading", { level: 1 })).toHaveText("Set a new password");
  await expect(fresh.getByText("Sent by Jordan Lee")).toBeVisible();
  await noAxeViolations(fresh);
  await fresh.getByLabel("Password", { exact: true }).fill("copper-kettle-77");
  await fresh.getByRole("button", { name: "Set password & continue" }).click();
  await expect(fresh.getByRole("navigation", { name: "Main" })).toBeVisible();
  await phone.goto("/");
  await expect(phone.getByRole("navigation", { name: "Main" })).toHaveCount(0);
  await other.close();
  await ctx.close();
});

test("an unknown invite link asks for a new one", async ({ page }) => {
  await page.goto(`/invite/${"0".repeat(64)}`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ask HR for a new link");
  await noAxeViolations(page);
});
