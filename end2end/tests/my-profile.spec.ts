import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("E3: an Employee sees their own record read-only, with Bank and ID masked", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-e3`;
  const ruth = `ruth-${id}@e2e.test`;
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
  await page.getByLabel("Work email").fill(ruth);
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
  await phone.getByRole("link", { name: "Complete your profile" }).click();

  // first time: what Ruth fills in herself shows as missing; HR's part is filled and fixed
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText("My profile");
  await expect(phone.getByRole("heading", { level: 2, name: "Ruth Alvarez" })).toBeVisible();
  const personal = phone.locator("section", { has: phone.getByRole("heading", { name: "Personal" }) });
  await expect(personal).toContainText("Mobile phoneMissing");
  const byHr = phone.locator("section", { has: phone.getByRole("heading", { name: "Set by HR" }) });
  await expect(byHr).toContainText("Start date");
  await expect(byHr).not.toContainText("Start dateMissing");
  await expect(phone.locator("main input, main textarea, main select, main button")).toHaveCount(0);
  await expect(phone.locator(".tabbar a[aria-current=page]")).toHaveText("Profile", { visible: info.project.name === "phone" });
  await noAxeViolations(phone);

  // HR's own /me is HR's record, not Ruth's
  await page.goto("/me");
  await expect(page.getByRole("heading", { level: 2, name: "Jordan Lee" })).toBeVisible();

  // without JavaScript the page arrives complete
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await ctx.storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/me");
  await expect(plain.getByRole("heading", { name: "Bank and ID" })).toBeVisible();
  await noJs.close();

  // filling in comes with #107, so the details go in with SQL
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to fill in Ruth's details");
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qc", `
    with e as (update employee set phone = '+1 415 555 0247' where work_email = '${ruth}' returning company_id, id),
    s as (insert into employee_sensitive (company_id, employee_id, bank_account_number, tax_id)
          select company_id, id, '000012344412', '123-45-6789' from e)
    insert into emergency_contact (company_id, employee_id, name, relationship, phone)
    select company_id, id, 'Ana Alvarez', 'sister', '+1 415 555 0100' from e`]);
  const html = await (await phone.request.get("/me")).text();
  expect(html).not.toContain("000012344412");
  expect(html).not.toContain("123-45-6789");
  await phone.reload();
  await expect(personal).toContainText("Mobile phone+1 415 555 0247");
  await expect(phone.getByRole("img", { name: "Hidden, ends in 4412" })).toHaveText("•••• 4412");
  await expect(phone.getByRole("img", { name: "Hidden, ends in 6789" })).toBeVisible();
  await expect(phone.locator("section", { has: phone.getByRole("heading", { name: "Bank and ID" }) })).toContainText("National IDMissing");
  await expect(phone.locator("section", { has: phone.getByRole("heading", { name: "Emergency contact" }) })).toContainText("Ana Alvarez, sister");
  await noAxeViolations(phone);
  await ctx.close();
});
