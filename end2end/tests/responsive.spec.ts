// Every page at 360, 768 and 1280 (design-system §13, #124): no sideways scroll, and 44px buttons on a phone.
import { test, expect, type Page } from "@playwright/test";
import { execFileSync } from "node:child_process";

const PASSWORD = "harbour-lamp-41";

async function signIn(page: Page, email: string) {
  await page.goto("/sign-in");
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.waitForURL((u) => !u.pathname.startsWith("/sign-in"));
}

test("no page scrolls sideways at 360, 768 or 1280", async ({ browser }, info) => {
  // the test sets its own widths, so one project is enough
  test.skip(info.project.name !== "desktop");
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to add a manager and an Employee");
  test.setTimeout(240_000);

  const id = `${Date.now()}-responsive`;
  const [hr, mia, sam] = ["jordan", "mia", "sam"].map((n) => `${n}-${id}@e2e.test`);
  const page = await browser.newPage();
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(hr);
  await page.getByLabel("Password", { exact: true }).fill(PASSWORD);
  // long on purpose: it shows up in the footer and the setup form
  await page.getByLabel("Company name").fill(`Brightwell Harbour Logistics ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await page.getByRole("navigation", { name: "Main" }).waitFor();
  await page.close();

  // Mia manages Sam; both reuse Jordan's password hash
  const psql = (sql: string) => execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qtAc", sql]).toString().trim();
  psql(`
    with j as (select company_id, password_hash from app_user where email = '${hr}'),
    m as (insert into employee (company_id, first_name, last_name, work_email, start_date)
          select company_id, 'Mia', 'Ward', '${mia}', current_date from j returning company_id, id),
    s as (insert into employee (company_id, first_name, last_name, work_email, start_date, manager_id)
          select company_id, 'Sam', 'Ortiz', '${sam}', current_date, id from m returning company_id, id)
    insert into app_user (company_id, employee_id, email, password_hash)
    select company_id, id, '${mia}', (select password_hash from j) from m
    union all select company_id, id, '${sam}', (select password_hash from j) from s`);
  const samId = psql(`select id from employee where work_email = '${sam}'`);

  const settings = ["company", "leave", "holidays", "departments", "document_kinds", "history", "access_log"];
  const users: [string, string[]][] = [
    ["", ["/", "/privacy", "/terms", "/sign-up", "/sign-in"]],
    [hr, ["/", "/setup", "/setup?step=leave", ...settings.map((s) => `/settings?section=${s}`), "/people", "/people/new",
      "/people/import", "/people/invite", `/people/${samId}`, "/leave", "/payroll", "/payroll/columns", "/payroll/exports"]],
    [mia, ["/", "/team", "/me", "/leave"]],
    [sam, ["/", "/me", "/me/account", "/me/documents", "/notifications", "/leave/request"]],
  ];
  const problems: string[] = [];
  for (const [email, paths] of users) {
    const context = await browser.newContext();
    const page = await context.newPage();
    if (email) await signIn(page, email);
    for (const width of [360, 768, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      for (const path of paths) {
        await page.goto(path);
        await page.waitForLoadState("networkidle");
        const { wide, small } = await page.evaluate(() => ({
          wide: document.documentElement.scrollWidth - document.documentElement.clientWidth,
          small: Array.from(document.querySelectorAll<HTMLElement>("main button, main a.btn, main select"))
            .filter((e) => e.offsetParent && e.getBoundingClientRect().height < 44)
            .map((e) => (e.innerText || e.getAttribute("name") || "").trim().split("\n")[0]),
        }));
        const at = `${email.split("-")[0] || "signed out"} ${path} at ${width}`;
        if (wide > 0) problems.push(`${at}: ${wide}px sideways scroll`);
        // the homepage's sample record is a picture of the product, not controls
        if (width === 360 && small.length && path !== "/") problems.push(`${at}: under 44px: ${small.join(", ")}`);
      }
    }
    await context.close();
  }
  expect(problems).toEqual([]);
});
