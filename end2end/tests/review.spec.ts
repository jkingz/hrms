import { test, expect, type Browser, type Page, type TestInfo } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

// S12 (#109): a Change request of several Proposed changes is one inbox item; HR keeps or
// declines each and decides them all at once.

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

/** HR (Jordan) signs up and adds Ruth; returns Ruth signed in on her own phone. */
async function setUp(page: Page, browser: Browser, info: TestInfo) {
  const id = `${Date.now()}-${info.project.name}-review`;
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

  const ctx = await browser.newContext(info.project.use);
  const phone = await ctx.newPage();
  await phone.goto(link);
  await phone.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await phone.getByRole("button", { name: "Set password & continue" }).click();
  await expect(phone.getByRole("link", { name: "Complete your profile" })).toBeVisible();
  return phone;
}

/** Ruth puts each (field, value) in her tray and sends them as one Change request. */
async function send(phone: Page, changes: [string, string][]) {
  await phone.goto("/me");
  for (const [field, value] of changes) {
    await phone.getByRole("link", { name: new RegExp(`^${field}`) }).click();
    await phone.getByLabel(field).fill(value);
    await phone.getByRole("button", { name: "Save change" }).click();
  }
  await phone.getByRole("button", { name: "Send to HR" }).click();
  await expect(phone.getByRole("status").filter({ hasText: /sent to/ })).toBeVisible();
}

test("S12: HR keeps some changes, declines one with a note, and the Employee sees the outcome", async ({ page, browser }, info) => {
  const phone = await setUp(page, browser, info);
  await send(phone, [["Mobile phone", "+1 415 555 0247"], ["Home address", "1 High Street"], ["Personal email", "ruth@home.test"]]);

  // one inbox item for the whole request
  await page.goto("/");
  await expect(page.getByRole("link", { name: "Approvals 1" })).toBeVisible();
  await page.getByRole("link", { name: /Ruth Alvarez sent 3 changes/ }).click();
  await expect(page.getByRole("heading", { name: "Ruth Alvarez sent 3 changes", level: 1 })).toBeVisible();
  await expect(page.getByText(/Bank account.* not added yet/)).toBeVisible();
  const approve = page.getByRole("button", { name: /^Approve/ });
  await expect(approve).toHaveText("Approve all 3");
  await noAxeViolations(page);

  // a second tab, opened before the decision
  const stale = await page.context().newPage();
  await stale.goto(page.url());
  await stale.locator("html[data-hydrated]").waitFor({ state: "attached" });

  // decline the address: without a note it's refused, and nothing changes
  const address = page.locator("li", { hasText: "Home address" });
  await address.getByRole("radio", { name: "Decline" }).check();
  await expect(approve).toHaveText("Approve 2, decline 1");
  await approve.click();
  await expect(page.getByRole("alert")).toContainText("Couldn't approve");
  await expect(page.getByRole("alert")).toContainText("Nothing was changed");
  await address.getByLabel("Note for Ruth, who will see it").fill("Please send the full postcode");
  await approve.click();
  const done = page.getByRole("status");
  await expect(done).toContainText("2 changes joined Ruth Alvarez's record");
  await expect(done).toContainText("1 declined");
  await expect(done).toContainText(/Profile \d+% complete/);
  await expect(page.getByRole("link", { name: "Open profile" })).toBeVisible();
  await noAxeViolations(page);
  await page.getByRole("link", { name: "Back to inbox" }).click();
  await expect(page.getByRole("link", { name: /^Approvals/ })).toHaveCount(0);

  // the stale tab can't decide it again
  await stale.getByRole("button", { name: /^Approve/ }).click();
  await expect(stale.getByRole("alert")).toContainText("This request was decided already. Nothing was changed.");
  await stale.close();

  // Ruth: the mobile is on her record, the address is declined with HR's note
  await phone.goto("/me");
  const mobile = phone.locator(".prow", { hasText: "Mobile phone" });
  await expect(mobile).toContainText("+1 415 555 0247");
  await expect(mobile.locator(".chip")).toHaveText("Approved");
  const home = phone.locator(".prow", { hasText: "Home address" });
  await expect(home).toContainText("Please send the full postcode");
  await expect(home.locator(".chip")).toHaveText("Declined");
  await phone.context().close();
});

test("S12 works without JavaScript", async ({ page, browser }, info) => {
  const phone = await setUp(page, browser, info);
  await send(phone, [["Mobile phone", "+1 415 555 0199"], ["Home address", "2 Low Road"]]);
  await page.goto("/");
  const href = await page.getByRole("link", { name: /Ruth Alvarez sent 2 changes/ }).getAttribute("href");

  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto(href!);
  // the note shows once Decline is marked, with CSS only
  const address = plain.locator("li", { hasText: "Home address" });
  await address.getByRole("radio", { name: "Decline" }).check();
  await address.getByLabel("Note for Ruth, who will see it").fill("Which flat?");
  await plain.getByRole("button", { name: /^Approve/ }).click();
  await expect(plain.getByRole("status")).toContainText("1 change joined Ruth Alvarez's record");
  await expect(plain.getByRole("status")).toContainText("1 declined");
  await noJs.close();
  await phone.context().close();
});
