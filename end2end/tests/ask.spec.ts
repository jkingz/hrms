import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

// #114: HR asks an Employee for a missing detail or a Document, from S9 and from S12's done
// state. The Employee sees a task on E1 and E3 and a Notification; sending it clears the task.

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("HR asks Ruth for her bank account and a national ID; her task links to the edit, and sending clears it", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-ask`;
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
  const profile = page.url();

  // S9: ask for the bank account with a note (S9 streams out of order, so it needs JavaScript)
  await page.goto(profile);
  const ask = page.getByRole("region", { name: "Ask for something missing" });
  await ask.getByLabel("What to ask for").selectOption({ label: "Bank account" });
  await ask.getByLabel("Note for Ruth (optional)").fill("We need it for payroll");
  await ask.getByRole("button", { name: "Ask Ruth" }).click();
  await expect(ask).toContainText("Bank account: asked");
  await expect(ask.getByLabel("What to ask for").getByRole("option", { name: "Bank account" })).toHaveCount(0);
  await noAxeViolations(page);

  // Ruth sends two changes, a request of several, so HR decides it on S12
  const ctx = await browser.newContext(info.project.use);
  const phone = await ctx.newPage();
  await phone.goto(link);
  await phone.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await phone.getByRole("button", { name: "Set password & continue" }).click();
  await expect(phone.getByRole("link", { name: "Complete your profile" })).toBeVisible();
  await phone.goto("/me");
  for (const [field, value] of [["Mobile phone", "+1 415 555 0247"], ["Home address", "1 High Street"]]) {
    await phone.getByRole("link", { name: new RegExp(`^${field}`) }).click();
    await phone.getByLabel(field).fill(value);
    await phone.getByRole("button", { name: "Save change" }).click();
  }
  await phone.getByRole("button", { name: "Send to HR" }).click();
  await expect(phone.getByRole("status").filter({ hasText: /sent to/ })).toBeVisible();

  // S12's done state: the bank account is asked already; ask for the national ID
  await page.goto("/");
  await page.getByRole("link", { name: /Ruth Alvarez/ }).first().click();
  await page.getByRole("button", { name: "Approve all 2" }).click();
  await expect(page.getByRole("status")).toContainText("2 changes joined Ruth Alvarez's record");
  await expect(page.getByText("Asked Ruth for their bank account.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Ask Ruth for their bank account" })).toHaveCount(0);
  await noAxeViolations(page);
  // without JavaScript: S12 renders in order, and its Ask is a plain form
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto(page.url());
  await plain.getByRole("button", { name: "Ask Ruth for their national ID" }).click();
  await expect(plain.getByText("Asked Ruth for their bank account, national ID.")).toBeVisible();
  await expect(plain.getByRole("button", { name: "Ask Ruth for their national ID" })).toHaveCount(0);
  await noJs.close();

  // Ruth, without JavaScript: both tasks on E1, the bank one with HR's note
  const ruthNoJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await ctx.storageState() });
  const ruth = await ruthNoJs.newPage();
  await ruth.goto("/");
  await expect(ruth.locator(".task", { hasText: "Add your bank account" })).toContainText("Jordan Lee in HR: We need it for payroll");
  await expect(ruth.locator(".task", { hasText: "Add your national ID" })).toContainText("Jordan Lee in HR asked for it.");
  await ruthNoJs.close();
  await phone.goto("/");
  await expect(phone.locator(".task", { hasText: "Add your bank account" })).toBeVisible();
  await noAxeViolations(phone);
  await phone.goto("/notifications");
  await expect(phone.getByText("Jordan in HR asked for your bank account.")).toBeVisible();
  await expect(phone.getByText("Jordan in HR asked for your national ID.")).toBeVisible();

  // the task links straight to the edit; sending the bank account clears that task only
  await phone.goto("/me");
  await phone.locator(".task", { hasText: "Add your bank account" }).getByRole("link", { name: "Add bank account" }).click();
  await expect(phone).toHaveURL(/\/me\/edit\/bank_account_number$/);
  await phone.getByLabel("Bank account").fill("12345678");
  await phone.getByRole("button", { name: "Save change" }).click();
  await phone.getByRole("button", { name: "Send to HR" }).click();
  await expect(phone.getByRole("status").filter({ hasText: /sent to/ })).toBeVisible();
  await expect(phone.locator(".task", { hasText: "Add your bank account" })).toHaveCount(0);
  await expect(phone.locator(".task", { hasText: "Add your national ID" })).toBeVisible();
  await ctx.close();
});
