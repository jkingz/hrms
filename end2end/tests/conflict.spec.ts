import { test, expect, type Browser, type Page, type TestInfo } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

// #110: when HR changes a field after the Employee sent a change to it, S7 and S12 show the
// conflict callout with the value on the record now; approving anyway marks the overwrite.

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

/** HR (Jordan) signs up and adds Ruth; returns Ruth's profile URL and Ruth signed in on her phone. */
async function setUp(page: Page, browser: Browser, info: TestInfo, tag: string) {
  const id = `${Date.now()}-${info.project.name}-${tag}`;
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
  const profile = page.url();
  const login = page.getByRole("region", { name: "Login" });
  await login.getByRole("button", { name: "Invite" }).click();
  const link = await login.getByLabel("One-time link").inputValue();

  const ctx = await browser.newContext(info.project.use);
  const phone = await ctx.newPage();
  await phone.goto(link);
  await phone.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await phone.getByRole("button", { name: "Set password & continue" }).click();
  await expect(phone.getByRole("link", { name: "Complete your profile" })).toBeVisible();
  return { profile, phone };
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

/** Jordan sets Ruth's mobile on her record directly. */
async function hrSetsMobile(page: Page, profile: string, value: string) {
  await page.goto(`${profile}?edit=personal`);
  await page.getByLabel("Mobile phone").fill(value);
  await page.getByRole("button", { name: "Save personal" }).click();
  await expect(page.getByRole("region", { name: "Personal" }).getByRole("status")).toHaveText("Saved");
}

test("S7: a stale change shows the conflict callout, and approving anyway marks the overwrite, without JavaScript", async ({ page, browser }, info) => {
  const { profile, phone } = await setUp(page, browser, info, "stale");
  await send(phone, [["Mobile phone", "+1 415 555 0247"]]);
  await hrSetsMobile(page, profile, "+44 7700 900123");

  await page.goto("/");
  await page.getByRole("link", { name: /Ruth Alvarez changed mobile phone/ }).click();
  const pane = page.getByRole("article");
  await expect(pane).toContainText("Jordan Lee changed this after Ruth sent it.");
  await expect(pane).toContainText("On the record now: +44 7700 900123");
  await expect(pane.getByRole("button", { name: "Approve", exact: true })).toHaveCount(0);
  await noAxeViolations(page);

  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto(page.url());
  await plain.getByRole("button", { name: "Approve anyway" }).click();
  await expect(plain.getByRole("link", { name: /^Approvals/ })).toHaveCount(0);
  await noJs.close();

  await page.goto(profile);
  await expect(page.getByRole("region", { name: "Personal" })).toContainText("+1 415 555 0247");
  const latest = page.getByRole("region", { name: "History" }).getByRole("list", { name: "Change history" }).getByRole("listitem").first();
  await expect(latest).toContainText("Replaced a newer change");
  await phone.context().close();
});

test("S12: only the stale change shows the callout, and keeping it approves it anyway", async ({ page, browser }, info) => {
  const { profile, phone } = await setUp(page, browser, info, "stale12");
  await send(phone, [["Mobile phone", "+1 415 555 0199"], ["Home address", "2 Low Road"]]);
  await hrSetsMobile(page, profile, "+44 7700 900456");

  await page.goto("/");
  await page.getByRole("link", { name: /Ruth Alvarez sent 2 changes/ }).click();
  const mobile = page.locator("li", { hasText: "Mobile phone" });
  await expect(mobile).toContainText("Jordan Lee changed this after Ruth sent it.");
  await expect(mobile).toContainText("On the record now: +44 7700 900456");
  await expect(page.locator("li", { hasText: "Home address" })).not.toContainText("changed this after");
  await noAxeViolations(page);
  await page.getByRole("button", { name: "Approve all 2" }).click();
  await expect(page.getByRole("status")).toContainText("2 changes joined Ruth Alvarez's record");

  await page.goto(profile);
  await expect(page.getByRole("region", { name: "Personal" })).toContainText("+1 415 555 0199");
  await expect(page.getByRole("region", { name: "History" }).getByText("Replaced a newer change")).toBeVisible();
  await phone.context().close();
});
