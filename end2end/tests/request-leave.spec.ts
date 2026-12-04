import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("E1 and E2: an Employee sees their Balance and requests leave", async ({ page, browser }, info) => {
  // the manager, a holiday and the unpaid overflow aren't set from a screen an Employee reaches
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set Ruth's manager and a holiday");
  const id = `${Date.now()}-${info.project.name}-e2`;
  const [jordan, ruth] = [`jordan-${id}@e2e.test`, `ruth-${id}@e2e.test`];
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(jordan);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  // the suggested Leave types: Annual (20 days), Sick, Unpaid
  await page.goto("/setup?step=leave");
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL(/step=holidays/);

  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(ruth);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  const login = page.getByRole("region", { name: "Login" });
  await login.getByRole("button", { name: "Invite" }).click();
  const link = await login.getByLabel("One-time link").inputValue();
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qc", `
    with j as (select company_id, employee_id from app_user where email = '${jordan}'),
    r as (update employee set manager_id = (select employee_id from j) where work_email = '${ruth}'),
    t as (update leave_type set overflow_as_unpaid = true where name = 'Annual' and company_id = (select company_id from j)),
    f as (update company set date_format = 'D MMM YYYY' where id = (select company_id from j))
    insert into holiday (company_id, day, name) select company_id, '2027-01-18', 'Martin Luther King Jr. Day' from j`]);

  const ctx = await browser.newContext(info.project.use);
  const phone = await ctx.newPage();
  await phone.goto(link);
  await phone.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await phone.getByRole("button", { name: "Set password & continue" }).click();

  // E1: this year's Balances and the way in
  const strip = phone.getByRole("region", { name: /^Leave in \d{4}$/ });
  await expect(strip).toContainText("Annual left20");
  await expect(phone.getByRole("region", { name: "Your leave" })).toHaveCount(0);
  await strip.getByRole("link", { name: "Request leave" }).click();
  await expect(phone.getByRole("heading", { level: 1, name: "Request leave" })).toBeVisible();
  await expect(phone.getByRole("button", { name: "Send request" })).toBeDisabled();
  await noAxeViolations(phone);

  // Mon 18 – Fri 22 Jan 2027, the Monday a holiday: 4 working days
  await phone.goto("/leave/request?m=2027-01");
  await phone.getByRole("link", { name: "18 January, holiday, Martin Luther King Jr. Day" }).click();
  await phone.getByRole("link", { name: /^22 January/ }).click();
  const sum = phone.locator(".sum");
  await expect(sum).toContainText("4 working days");
  await expect(sum).toContainText("Mon 18 Jan is a company holiday, Martin Luther King Jr. Day");
  await expect(sum).toContainText("20 → 16");
  await expect(phone.getByText("Jordan Lee, your manager, approves this")).toBeVisible();
  await noAxeViolations(phone);
  await phone.getByLabel("Note for your approver (optional)").fill("Family visit");
  await phone.getByRole("button", { name: "Send request · 18 Jan – 22 Jan" }).click();
  await expect(phone.getByRole("status")).toContainText("Sent to Jordan Lee");
  await expect(phone.getByRole("status")).toContainText("Annual leave, 18 Jan – 22 Jan, 4 working days");
  await noAxeViolations(phone);

  // E1: pending, and not yet taken off the Balance
  await phone.getByRole("link", { name: "Back to home" }).click();
  const mine = phone.getByRole("region", { name: "Your leave" });
  await expect(mine).toContainText("18 Jan – 22 Jan");
  await expect(mine).toContainText("Pending");
  await expect(strip).toContainText("Annual left20");

  // an overlap is refused, with the way to the booked leave
  await phone.goto("/leave/request?m=2027-01");
  await phone.getByRole("link", { name: /^20 January/ }).click();
  await phone.getByRole("link", { name: /^21 January/ }).click();
  await expect(phone.getByRole("alert")).toContainText("You already have leave on 18 Jan – 22 Jan");
  await expect(phone.getByRole("button", { name: "Send request" })).toBeDisabled();
  await noAxeViolations(phone);

  // 20 working days in February with 16 left: the 4 extra days go as unpaid when Ruth says so
  await phone.goto("/leave/request?m=2027-02");
  await phone.getByRole("link", { name: /^1 February/ }).click();
  await phone.getByRole("link", { name: /^26 February/ }).click();
  await expect(phone.getByRole("alert")).toContainText("You have 16 annual days left, and this needs 20");
  await expect(phone.getByRole("button", { name: "Send request" })).toBeDisabled();
  await noAxeViolations(phone);
  await phone.getByRole("button", { name: "Send 4 days as unpaid" }).click();
  await expect(phone.getByRole("status")).toContainText("Sent to Jordan Lee");

  // without JavaScript: types and days are links, and sending is a plain form. Annual is spent
  // for 2027 (4 + 16 paid days), so this is Sick, which has no Balance.
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await ctx.storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/leave/request?m=2027-03");
  await plain.getByRole("link", { name: "Sick" }).click();
  await expect(plain.getByRole("link", { name: "Sick" })).toHaveAttribute("aria-current", "true");
  await plain.getByRole("link", { name: /^1 March/ }).click();
  await plain.getByRole("link", { name: /^2 March/ }).click();
  await expect(plain.locator(".sum")).toContainText("2 working days");
  await expect(plain.locator(".sum")).toContainText("Not taken from a balance");
  await plain.getByRole("button", { name: "Send request · 1 Mar – 2 Mar" }).click();
  await expect(plain.getByRole("status")).toContainText("Sick leave, 1 Mar – 2 Mar, 2 working days");
  await plain.goto("/");
  await expect(plain.getByRole("region", { name: "Your leave" })).toContainText("1 Mar – 2 Mar");
  await noJs.close();
});
