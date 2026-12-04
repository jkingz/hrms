import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("E1: an Employee is asked to complete their profile, then has nothing to do", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-e1`;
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

  // first time: everything Ruth fills in herself is missing; what HR sets is never listed
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText(/^Good (morning|afternoon|evening), Ruth$/);
  await expect(phone.getByRole("main").getByText(`Brightwell ${id}`)).toBeVisible();
  const todo = phone.getByRole("region", { name: "To do" });
  await expect(todo).toContainText("Missing: Phone, Address, Date of birth, Bank account, National ID, Tax ID, Emergency contact.");
  await expect(todo.getByRole("link", { name: "Complete your profile" })).toHaveAttribute("href", "/me");
  await expect(phone.locator(".tabbar")).toBeVisible({ visible: info.project.name === "phone" });
  await noAxeViolations(phone);

  // without JavaScript the page arrives complete
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await ctx.storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/");
  await expect(plain.getByRole("link", { name: "Complete your profile" })).toBeVisible();
  await noJs.close();

  // the rest needs E3 (#106) to fill in from the phone, so it goes in with SQL
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to fill in Ruth's details");
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qc", `
    with e as (update employee set phone = '+1 415 555 0247', address = '1 Pier St', date_of_birth = '1990-04-02'
               where work_email = '${ruth}' returning company_id, id),
    s as (insert into employee_sensitive (company_id, employee_id, bank_account_number, national_id, tax_id)
          select company_id, id, '12345678', 'A1234567', '123-45-6789' from e)
    insert into emergency_contact (company_id, employee_id, name, phone)
    select company_id, id, 'Ana Alvarez', '+1 415 555 0100' from e`]);
  await phone.reload();
  await expect(todo).toContainText("Nothing to do");
  await expect(todo).toContainText("Your details are complete. HR will ask here if they need anything.");
  await expect(todo.getByRole("link", { name: "Complete your profile" })).toHaveCount(0);
  await noAxeViolations(phone);
  await ctx.close();
});
