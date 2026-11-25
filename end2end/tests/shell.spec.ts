import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

const PASSWORD = "harbour-lamp-41";

async function signIn(page: Page, email: string) {
  await page.goto("/sign-in");
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
}

async function expectRail(page: Page, links: string[]) {
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail.getByRole("link")).toHaveText(links);
  // the first destination is the home page, so it's the current one
  await expect(rail.locator('[aria-current="page"]')).toHaveText(links[0]);
  await expect(page.locator(".crumb")).toHaveText(links[0]);
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("HR admins, managers and Employees each get their own rail", async ({ page, context }, info) => {
  test.skip(info.project.name !== "desktop", "the phone shell comes in M4");
  // Users other than the first HR admin can't be added yet (M2), so they go in with SQL
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to add a manager and an Employee");

  const id = `${Date.now()}-shell`;
  const [hr, mia, sam] = ["jordan", "mia", "sam"].map((n) => `${n}-${id}@e2e.test`);
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(hr);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expectRail(page, ["Inbox", "People", "Leave", "Payroll", "Settings"]);

  // Mia manages Sam; both reuse Jordan's password hash
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qc", `
    with j as (select company_id, password_hash from app_user where email = '${hr}'),
    m as (insert into employee (company_id, first_name, last_name, work_email, start_date)
          select company_id, 'Mia', 'Ward', '${mia}', current_date from j returning company_id, id),
    s as (insert into employee (company_id, first_name, last_name, work_email, start_date, manager_id)
          select company_id, 'Sam', 'Ortiz', '${sam}', current_date, id from m returning company_id, id)
    insert into app_user (company_id, employee_id, email, password_hash)
    select company_id, id, '${mia}', (select password_hash from j) from m
    union all select company_id, id, '${sam}', (select password_hash from j) from s`]);

  await context.clearCookies();
  await signIn(page, mia);
  await expectRail(page, ["Inbox", "My team", "Leave", "Me"]);
  // the setup checklist (S3) is for HR admins only
  await expect(page.getByRole("progressbar", { name: "Setup progress" })).toHaveCount(0);

  await context.clearCookies();
  await signIn(page, sam);
  await expectRail(page, ["Home", "Leave", "Profile", "Notifications"]);
  // the setup checklist (S3) is for HR admins only
  await expect(page.getByRole("progressbar", { name: "Setup progress" })).toHaveCount(0);

  // the rail is reachable by keyboard: Tab from the top of a fresh page lands on its first link
  await page.reload();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Home" })).toBeFocused();
});

test("Leave and Payroll show the 404 inside the shell until they're built", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-404`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail).toBeVisible();

  for (const name of ["Leave", "Payroll"]) {
    const res = await page.goto(`/${name.toLowerCase()}`);
    expect(res?.status()).toBe(404);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("This page isn't here");
    await expect(rail.locator('[aria-current="page"]')).toHaveText(name);
    await expect(page.locator(".crumb")).toHaveText(name);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  }

  // the rail link works client-side too, and Back to home leaves the 404
  await rail.getByRole("link", { name: "Leave" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("This page isn't here");
  await page.getByRole("link", { name: "Back to home" }).click();
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("This page isn't here");
});
