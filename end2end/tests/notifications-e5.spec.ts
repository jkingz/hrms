import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("E5: an Employee is notified of HR's decisions, sees the unread count, and opening the list reads them", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-e5`;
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
  const login = page.getByRole("region", { name: "Login" });
  await login.getByRole("button", { name: "Invite" }).click();
  const link = await login.getByLabel("One-time link").inputValue();

  // Ruth sends a new mobile, then a new address: two Change requests HR decides inline
  const ctx = await browser.newContext(info.project.use);
  const phone = await ctx.newPage();
  await phone.goto(link);
  await phone.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await phone.getByRole("button", { name: "Set password & continue" }).click();
  await phone.getByRole("link", { name: "Complete your profile" }).click();
  for (const [field, value] of [["Mobile phone", "+1 415 555 0247"], ["Home address", "1 High Street"]]) {
    await phone.getByRole("link", { name: new RegExp(`^${field}`) }).click();
    await phone.getByLabel(field).fill(value);
    await phone.getByRole("button", { name: "Save change" }).click();
    await phone.getByRole("button", { name: "Send to HR" }).click();
    await expect(phone.getByRole("status").filter({ hasText: /sent to/ })).toBeVisible();
  }

  // nothing decided yet: the empty state names where changes come from
  await phone.goto("/notifications");
  await expect(phone.getByText(/Nothing yet/)).toBeVisible();
  await noAxeViolations(phone);

  await page.goto("/");
  await page.getByRole("link", { name: /Ruth Alvarez changed mobile phone/ }).click();
  await page.getByRole("article").getByRole("button", { name: "Approve" }).click();
  await expect(page.getByRole("status")).toContainText("Approved");
  await page.getByRole("link", { name: /Ruth Alvarez changed home address/ }).click();
  const address = page.getByRole("article");
  await address.getByText("Decline…").click();
  await address.getByLabel(/Note for Ruth/).fill("Please send the full postcode");
  await address.getByRole("button", { name: "Decline", exact: true }).click();
  await expect(page.getByRole("link", { name: /^Approvals/ })).toHaveCount(0);

  // Ruth, without JavaScript: the tab shows 2 unread; the list shows both, newest first, as New
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await ctx.storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/");
  await expect(plain.getByRole("link", { name: /^Notifications\s*, 2 unread$/ }).first()).toBeAttached();
  await plain.goto("/notifications");
  const rows = plain.locator(".prow");
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText("Home address declined: Please send the full postcode");
  await expect(rows.nth(1)).toContainText("Mobile phone approved.");
  await expect(plain.getByText("New", { exact: true })).toHaveCount(2);
  // opened once, they're read
  await plain.goto("/");
  await expect(plain.getByRole("link", { name: "Notifications", exact: true }).first()).toBeAttached();
  await plain.goto("/notifications");
  await expect(plain.getByText("New", { exact: true })).toHaveCount(0);
  await noJs.close();
  // axe needs JavaScript, so it checks the list on Ruth's own phone
  await phone.goto("/notifications");
  await expect(phone.locator(".prow")).toHaveCount(2);
  await noAxeViolations(phone);

  // a User sees only their own: Jordan has none
  await page.goto("/notifications");
  await expect(page.getByText(/Nothing yet/)).toBeVisible();
  await ctx.close();
});
