import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S7: HR approves or declines a proposed change inline, undoes it, and the Employee sees the outcome", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-appr`;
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

  // Ruth sends a new mobile, then a new address, from her phone: two Change requests of one
  // change each, decided inline (a request of several opens S12, review.spec.ts)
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

  // HR: both are in the inbox under Approvals
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Inbox", level: 1 })).toBeVisible();
  await expect(page.getByRole("link", { name: "Approvals 2" })).toBeVisible();
  await page.getByRole("link", { name: /Ruth Alvarez changed mobile phone/ }).click();
  const pane = page.getByRole("article");
  await expect(pane.getByRole("heading", { name: "Ruth Alvarez · Mobile phone" })).toBeVisible();
  await expect(pane).toContainText("+1 415 555 0247");
  await expect(pane).toContainText("Changed by Ruth from their phone");
  await noAxeViolations(page);

  // approve, then undo from the toast
  await pane.getByRole("button", { name: "Approve" }).click();
  const toast = page.getByRole("status");
  await expect(toast).toContainText("Approved Ruth's mobile phone");
  await expect(page.getByRole("link", { name: "Approvals 1" })).toBeVisible();
  await toast.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByRole("link", { name: "Approvals 2" })).toBeVisible();

  // approve it again; decline the address without a note (refused), then with one
  await page.getByRole("link", { name: /Ruth Alvarez changed mobile phone/ }).click();
  await page.getByRole("article").getByRole("button", { name: "Approve" }).click();
  await expect(page.getByRole("status")).toContainText("Approved");
  await page.getByRole("link", { name: /Ruth Alvarez changed home address/ }).click();
  const address = page.getByRole("article");
  await address.getByText("Decline…").click();
  await address.getByRole("button", { name: "Decline", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText("Couldn't decline");
  await expect(page.getByRole("alert")).toContainText("Nothing was changed");
  // with a note, and without JavaScript: the form posts and the item leaves the queue
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto(page.url());
  await plain.getByText("Decline…").click();
  await plain.getByLabel(/Note for Ruth/).fill("Please send the full postcode");
  await plain.getByRole("button", { name: "Decline", exact: true }).click();
  await expect(plain.getByRole("link", { name: /^Approvals/ })).toHaveCount(0);
  await noJs.close();

  // Ruth: the mobile is approved on her record, the address is declined with HR's note
  await phone.goto("/me");
  const mobile = phone.locator(".prow", { hasText: "Mobile phone" });
  await expect(mobile).toContainText("+1 415 555 0247");
  await expect(mobile.locator(".chip")).toHaveText("Approved");
  const home = phone.locator(".prow", { hasText: "Home address" });
  await expect(home).toContainText("Please send the full postcode");
  await expect(home.locator(".chip")).toHaveText("Declined");
  await noAxeViolations(phone);

  // history: Ruth changed it, Jordan approved it
  await page.goto("/people");
  await page.getByRole("link", { name: /Ruth Alvarez/ }).first().click();
  await expect(page.getByText("+1 415 555 0247").first()).toBeVisible();
  await ctx.close();
});
