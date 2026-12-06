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
  await expect(page.locator(".tabbar")).toHaveCount(0);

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
  await expect(page.locator(".tabbar")).toHaveCount(0);
  // the setup checklist (S3) is for HR admins only
  await expect(page.getByRole("progressbar", { name: "Setup progress" })).toHaveCount(0);

  await context.clearCookies();
  await signIn(page, sam);
  await expectRail(page, ["Home", "Leave", "Profile", "Notifications"]);
  // an Employee's phone has the tab bar in place of the rail
  const phone = info.project.name === "phone";
  await expect(page.locator(".tabbar")).toBeVisible({ visible: phone });
  await expect(page.locator("nav.nav")).toBeVisible({ visible: !phone });
  // the signed-in footer (design-system §13) ends the page, clear of the phone's tab bar
  const footer = page.getByRole("contentinfo");
  await expect(footer).toContainText(`© HRMS · Brightwell ${id}`);
  await expect(footer.getByRole("link")).toHaveText(["Privacy", "Terms"]);
  await expect(footer).toContainText(/Version \w+/);
  await footer.scrollIntoViewIfNeeded();
  if (phone) {
    const [f, t] = await Promise.all([footer.getByRole("link", { name: "Terms" }).boundingBox(), page.locator(".tabbar").boundingBox()]);
    expect(f!.y + f!.height).toBeLessThanOrEqual(t!.y);
  }
  // the setup checklist (S3) is for HR admins only
  await expect(page.getByRole("progressbar", { name: "Setup progress" })).toHaveCount(0);

  // the rail is reachable by keyboard: Tab from the top of a fresh page lands on its first link
  await page.reload();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Home" })).toBeFocused();
});

test("Payroll shows the 404 inside the shell until it's built", async ({ page }, info) => {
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

  for (const name of ["Payroll"]) {
    const res = await page.goto(`/${name.toLowerCase()}`);
    expect(res?.status()).toBe(404);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("This page isn't here");
    await expect(rail.locator('[aria-current="page"]')).toHaveText(name);
    await expect(page.locator(".crumb")).toHaveText(name);
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  }

  // the rail link works client-side too, and Back to home leaves the 404
  await page.goto("/");
  await rail.getByRole("link", { name: "Payroll" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("This page isn't here");
  await page.getByRole("link", { name: "Back to home" }).click();
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("This page isn't here");
});

test("A manager sees only their direct reports, read-only, and no Pay or Bank & ID value reaches the browser", async ({ page, context }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to add a manager and Employees");

  const id = `${Date.now()}-${info.project.name}-team`;
  const [hr, mia] = ["jordan", "mia"].map((n) => `${n}-${id}@e2e.test`);
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(hr);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // Mia manages Sam, not Kim; both have a pay rate and bank details with values to look for
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qc", `
    with j as (select company_id, password_hash from app_user where email = '${hr}'),
    m as (insert into employee (company_id, first_name, last_name, work_email, start_date)
          select company_id, 'Mia', 'Ward', '${mia}', current_date from j returning company_id, id),
    p as (insert into employee (company_id, first_name, last_name, work_email, start_date, manager_id)
          select company_id, f, 'Ortiz', lower(f) || '-${id}@e2e.test', current_date, case f when 'Sam' then id end
          from m, (values ('Sam'), ('Kim')) v (f) returning company_id, id),
    r as (insert into pay_rate (company_id, employee_id, amount, frequency, effective_date)
          select company_id, id, 7777.77, 'monthly', current_date from p),
    b as (insert into employee_sensitive (company_id, employee_id, bank_account_number, national_id, tax_id)
          select company_id, id, '987654321012', 'NID-424242', 'TAX-424242' from p),
    u as (insert into app_user (company_id, employee_id, email, password_hash)
          select company_id, id, '${mia}', (select password_hash from j) from m)
    select 1`]);

  await context.clearCookies();
  await signIn(page, mia);
  const bodies: string[] = [];
  // the WASM and JS bundles are code, not data, and can hold any byte pattern
  page.on("response", async (r) => {
    if (/wasm|javascript|css|image|font/.test(r.headers()["content-type"] ?? "")) return;
    try { bodies.push(await r.text()); } catch { /* redirects have no body */ }
  });

  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "My team" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("My team");
  await expect(page.getByRole("row", { name: /Sam Ortiz/ })).toBeVisible();
  await expect(page.getByRole("row")).toHaveCount(2);
  await expect(page.getByText("Kim Ortiz")).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Add employee" })).toHaveCount(0);
  await expect(page.getByText("Incomplete")).toHaveCount(0);
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

  await page.getByRole("link", { name: "Sam Ortiz" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sam Ortiz");
  await expect(page.getByRole("region", { name: "Job" })).toBeVisible();
  for (const name of ["Pay", "Bank & ID", "Documents"]) await expect(page.getByRole("region", { name })).toHaveCount(0);
  await expect(page.getByRole("link", { name: /^Edit/ })).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^(Reveal|Edit|Add)/ })).toHaveCount(0);
  await expect(page.getByRole("progressbar", { name: "Profile completeness" })).toHaveCount(0);
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

  // Kim isn't a report: the profile is refused
  const kim = execFileSync("psql", [process.env.DATABASE_URL!, "-Atqc", `select id from employee where work_email = 'kim-${id}@e2e.test'`]).toString().trim();
  await page.goto(`/people/${kim}`);
  await expect(page.getByRole("alert")).toContainText("couldn't find this person");

  // the values never came down the wire, masked or not
  const all = bodies.join("\n");
  for (const v of ["7777", "987654321012", "9012", "NID-424242", "TAX-424242", "Kim"]) expect(all).not.toContain(v);
});
