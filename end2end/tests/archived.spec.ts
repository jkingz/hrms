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

test("#205: an archived Employee's profile is read-only and says when it is deleted", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to archive someone without waiting for the hourly job");
  const id = `${Date.now()}-${info.project.name}-gone`;
  const [hr, dan] = [`jordan-${id}@e2e.test`, `dan-${id}@e2e.test`];
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(hr);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  const add = (more: string, values: string) => psql(`insert into employee (company_id, first_name, last_name, work_email, job_title, start_date${more})
    select company_id, 'Dan', 'Okafor', '${dan}', 'Logistics Lead', '2024-01-08'${values} from app_user where email = '${hr}' returning id`);
  const danId = add("", "");
  psql(`insert into pay_rate (company_id, employee_id, amount, frequency, effective_date) select company_id, id, 3900, 'monthly', start_date from employee where id = '${danId}'`);

  // an edit opened before the last day was over is refused when it's saved after
  await page.goto(`/people/${danId}?edit=job`);
  const title = page.getByRole("textbox", { name: "Job title" });
  await title.fill("Head of Logistics");
  psql(`update employee set end_date = '${iso(-3)}', delete_after = '${iso(2000)}', offboard_reason = 'Retired' where id = '${danId}'`);
  await page.getByRole("button", { name: /^Save/ }).first().click();
  await expect(page.getByText("They may have been archived")).toBeVisible();
  expect(psql(`select job_title from employee where id = '${danId}'`)).toBe("Logistics Lead");

  // the record, read-only
  const banner = `This record is read-only, and will be deleted on ${iso(2000)}.`;
  await page.goto(`/people/${danId}`);
  await expect(page.getByRole("heading", { level: 1, name: "Dan Okafor" })).toBeVisible();
  await expect(page.getByText(banner)).toBeVisible();
  await expect(page.getByText("Archived", { exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: /^(Edit|Add|Offboard|Record leave)/ })).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^(Add|Upload|Remove|Invite|Ask|Save)/ })).toHaveCount(0);
  await fine(page);
  await page.getByRole("button", { name: /^Reveal pay/ }).click();
  await expect(page.getByText(/3,?900/)).toBeVisible();
  expect((await page.request.get(`/people/${danId}/data.zip`)).status()).toBe(200);
  // nor does asking for a form by its URL bring one
  await page.goto(`/people/${danId}?edit=pay`);
  await expect(page.getByText(banner)).toBeVisible();
  await expect(page.getByRole("form")).toHaveCount(0);

  // without JavaScript too, reached from the record of the same person hired again
  const again = add(", previous_employee_id", `, '${danId}'`);
  const ctx = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await ctx.newPage();
  await plain.goto(`/people/${again}`);
  await expect(plain.getByRole("link", { name: "Offboard" })).toBeVisible();
  await plain.getByRole("link", { name: `employed until ${iso(-3)}` }).click();
  await expect(plain.getByText(banner)).toBeVisible();

  // #206: from 30 days before the Purge date HR's inbox says so; the day before that it doesn't
  const soon = `Retention period ends ${iso(12)} · in 12 days`;
  psql(`update employee set delete_after = '${iso(32)}' where id = '${danId}'`);
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(page.getByText("Dan Okafor's record will be deleted")).toHaveCount(0);
  psql(`update employee set delete_after = '${iso(12)}' where id = '${danId}'`);
  await page.goto("/");
  await expect(page.getByRole("link", { name: "Reminders 1" })).toBeVisible();
  await expect(page.getByText(soon)).toBeVisible();
  const pane = page.getByRole("article", { name: "Dan Okafor · Scheduled deletion" });
  await expect(pane).toContainText("This can't be undone");
  await fine(page);
  const download = page.waitForEvent("download");
  await pane.getByRole("link", { name: "Download their data" }).click();
  expect((await download).suggestedFilename()).toBe("employee-data.zip");
  await plain.goto("/?type=reminders");
  await expect(plain.getByRole("link", { name: /Dan Okafor's record will be deleted/ })).toHaveAttribute("aria-current", "true");
  await ctx.close();
});
