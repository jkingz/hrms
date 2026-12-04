import { test, expect, type Browser, type Page, type TestInfo } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

// #111: an Employee proposes a new bank account or ID number. It stays masked for them and for
// HR, except on HR's logged Reveal; approving it writes Bank and ID like S9's edit.

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

/** HR (Jordan) signs up and adds Ruth; returns Ruth signed in on her own phone. */
async function setUp(page: Page, browser: Browser, info: TestInfo) {
  const id = `${Date.now()}-${info.project.name}-bank`;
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
    // a Bank and ID edit starts empty: no value is put in the page
    await expect(phone.getByLabel(field)).toHaveValue("");
    await phone.getByLabel(field).fill(value);
    await phone.getByRole("button", { name: "Save change" }).click();
  }
  await phone.getByRole("button", { name: "Send to HR" }).click();
  await expect(phone.getByRole("status").filter({ hasText: /sent to/ })).toBeVisible();
}

/** The page at `url` as the server sends it, with random ids taken out (they're hex). */
async function html(page: Page, url: string) {
  const body = await (await page.request.get(url)).text();
  return body.replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "");
}

test("S7: a proposed Tax ID stays masked, HR's Reveal is logged, and approving puts it on the record", async ({ page, browser }, info) => {
  const phone = await setUp(page, browser, info);
  await send(phone, [["Tax ID", "123-45-6789"]]);

  // Ruth sees it masked, With HR, and her page never holds it
  await phone.goto("/me");
  const tax = phone.locator(".prow", { hasText: "Tax ID" });
  await expect(tax).toContainText("•••• 6789");
  await expect(tax.locator(".chip")).toHaveText("With HR");
  expect(await html(phone, "/me")).not.toContain("6789-");
  expect(await html(phone, "/me")).not.toContain("123-45");
  await noAxeViolations(phone);

  // HR: masked in the inbox and its HTML; Reveal shows it
  await page.goto("/");
  await page.getByRole("link", { name: /Ruth Alvarez changed tax id/ }).click();
  const pane = page.getByRole("article");
  await expect(pane.getByRole("heading", { name: "Ruth Alvarez · Tax ID" })).toBeVisible();
  await expect(pane).toContainText("•••• 6789");
  expect(await html(page, page.url())).not.toContain("123-45");
  await noAxeViolations(page);
  await pane.getByRole("button", { name: "Reveal the new tax id. Your name is logged" }).click();
  await expect(pane).toContainText("123-45-6789");

  // approve, undo (it's back in the inbox, off the record), then approve again
  await pane.getByRole("button", { name: "Approve" }).click();
  const toast = page.getByRole("status");
  await expect(toast).toContainText("Approved Ruth's tax id");
  await toast.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByRole("link", { name: "Approvals 1" })).toBeVisible();
  await page.getByRole("link", { name: /Ruth Alvarez changed tax id/ }).click();
  await page.getByRole("article").getByRole("button", { name: "Approve" }).click();
  await expect(page.getByRole("status")).toContainText("Approved Ruth's tax id");
  await page.goto("/people");
  await page.getByRole("link", { name: /Ruth Alvarez/ }).first().click();
  const bank = page.getByRole("region", { name: "Bank and ID" });
  await expect(bank).toContainText("•••• 6789");
  expect(await html(page, page.url())).not.toContain("123-45");

  // the reveal is in the access log
  await page.goto("/settings?section=access_log");
  const reveals = page.getByRole("list", { name: "Reveals" });
  await expect(reveals.getByRole("listitem")).toHaveCount(1);
  await expect(reveals).toContainText("Ruth Alvarez");
  await expect(reveals).toContainText("Revealed by Jordan Lee");
  await expect(reveals).not.toContainText("123-45");

  // Ruth: approved, still masked
  await phone.goto("/me");
  await expect(tax).toContainText("•••• 6789");
  await expect(tax.locator(".chip")).toHaveText("Approved");
  await phone.context().close();
});

test("S12: Bank and ID changes are masked, and approving works without JavaScript", async ({ page, browser }, info) => {
  const phone = await setUp(page, browser, info);
  await send(phone, [["Bank account", "55519384412"], ["National ID", "X9876543"]]);
  await page.goto("/");
  const href = await page.getByRole("link", { name: /Ruth Alvarez sent 2 changes/ }).getAttribute("href");
  await page.goto(href!);
  await expect(page.locator("li", { hasText: "Bank account" })).toContainText("•••• 4412");
  await expect(page.locator("li", { hasText: "National ID" })).toContainText("•••• 6543");
  await noAxeViolations(page);

  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto(href!);
  const body = await plain.content();
  for (const secret of ["55519384412", "X9876543"]) expect(body).not.toContain(secret);
  await plain.getByRole("button", { name: /^Approve/ }).click();
  await expect(plain.getByRole("status")).toContainText("2 changes joined Ruth Alvarez's record");
  await noJs.close();

  // on the record, masked, and nothing was revealed
  await page.goto("/people");
  await page.getByRole("link", { name: /Ruth Alvarez/ }).first().click();
  const bank = page.getByRole("region", { name: "Bank and ID" });
  await expect(bank).toContainText("•••• 4412");
  await expect(bank).toContainText("•••• 6543");
  await page.goto("/settings?section=access_log");
  await expect(page.getByText(/^Nothing revealed yet\./)).toBeVisible();
  await phone.context().close();
});
