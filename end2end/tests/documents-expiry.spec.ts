import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function fine(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
}

const psql = (sql: string) =>
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qAtc", sql]).toString().trim();

const iso = (days: number) => new Date(Date.now() + days * 86_400_000).toISOString().slice(0, 10);

test("#207: HR's inbox reminds of a Document from 30 days before it expires, and leads to S9", async ({ page }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to date a Document without uploading one");
  const id = `${Date.now()}-${info.project.name}-expiry`;
  const hr = `jordan-${id}@e2e.test`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(hr);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  const marisol = psql(`insert into employee (company_id, first_name, last_name, work_email, start_date)
    select company_id, 'Marisol', 'Ortega', 'marisol-${id}@e2e.test', '2024-01-08' from app_user where email = '${hr}' returning id`);
  psql(`insert into document_kind (company_id, name, sensitive) select company_id, 'Work permit', false from employee where id = '${marisol}';
    insert into document (company_id, employee_id, kind_id, filename, mime_type, size_bytes, storage_key, expires_on)
    select e.company_id, e.id, k.id, 'permit.pdf', 'application/pdf', 9, '${id}', '${iso(31)}'
    from employee e join document_kind k on k.company_id = e.company_id where e.id = '${marisol}'`);

  // 31 days out it isn't on the list yet; at 12 it is
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(page.getByText("Marisol Ortega's work permit expires")).toHaveCount(0);
  psql(`update document set expires_on = '${iso(12)}' where storage_key = '${id}'`);
  await page.goto("/");
  await expect(page.getByRole("link", { name: "Reminders 1" })).toBeVisible();
  await expect(page.getByRole("link", { name: /Marisol Ortega's work permit expires.*in 12 days/ })).toBeVisible();
  const pane = page.getByRole("article", { name: "Marisol Ortega · Work permit" });
  await expect(pane).toContainText("permit.pdf");
  await fine(page);
  await pane.getByRole("link", { name: "Open their documents" }).click();
  await expect(page).toHaveURL(new RegExp(`/people/${marisol}#documents-h$`));
  await expect(page.getByRole("heading", { level: 2, name: "Documents" })).toBeVisible();
});
