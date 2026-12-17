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

test("S13: HR offboards someone, moving their report and cancelling later leave", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set a manager and book leave");
  const id = `${Date.now()}-${info.project.name}-off`;
  const [dan, ruth] = [`dan-${id}@e2e.test`, `ruth-${id}@e2e.test`];
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/setup?step=leave");
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL(/step=holidays/);
  for (const [first, last, email] of [["Dan", "Okafor", dan], ["Ruth", "Alvarez", ruth]]) {
    await page.goto("/people/new");
    await page.getByLabel("First name").fill(first);
    await page.getByLabel("Last name").fill(last);
    await page.getByLabel("Work email").fill(email);
    await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
    await page.getByRole("button", { name: "Save without invite" }).click();
    await expect(page.getByRole("region", { name: "Login" })).toBeVisible();
  }
  psql(`update employee set manager_id = (select id from employee where work_email = '${dan}') where work_email = '${ruth}'`);
  // an id that starts with a digit, which the form's keys must survive
  psql(`insert into employee (id, company_id, first_name, last_name, work_email, start_date, manager_id)
        select ('1' || substr(gen_random_uuid()::text, 2))::uuid, company_id, 'Omar', 'Haddad', 'omar-${id}@e2e.test', '2026-01-05', id
        from employee where work_email = '${dan}'`);
  psql(`insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days, status)
        select e.company_id, e.id, t.id, '${iso(30)}', '${iso(31)}', 2, 'approved'
        from employee e join leave_type t on t.company_id = e.company_id and t.name = 'Annual' where e.work_email = '${dan}'`);
  const danId = psql(`select id from employee where work_email = '${dan}'`);

  // from S9, pick a day: a past one is refused where it was typed
  await page.goto(`/people/${danId}`);
  await page.getByRole("link", { name: "Offboard" }).click();
  await expect(page.getByRole("heading", { name: "Offboard Dan Okafor" })).toBeVisible();
  await fine(page);
  const day = page.getByRole("textbox", { name: "Last working day" });
  await day.fill("2026-01-10");
  await page.getByRole("button", { name: "See what happens" }).click();
  await expect(day).toHaveAccessibleDescription("Choose today or a later day");
  await fine(page);

  // a day leave runs across blocks, with the way to fix it
  await day.fill(iso(30));
  await page.getByRole("button", { name: "See what happens" }).click();
  await expect(page.getByRole("alert")).toContainText("Change its dates first");
  await expect(page.getByRole("button", { name: "Offboard Dan" })).toHaveCount(0);
  await fine(page);

  // the rest without JavaScript: what will happen, then the confirm
  const ctx = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await ctx.newPage();
  await plain.goto(`/people/${danId}/offboard?last=${iso(15)}`);
  await expect(plain.getByText("will be cancelled:")).toBeVisible();
  await plain.getByLabel(/New manager for Ruth Alvarez/).selectOption({ label: "Jordan Lee" });
  await plain.getByLabel(/New manager for Omar Haddad/).selectOption({ label: "No manager (requests come to HR)" });
  await plain.getByRole("combobox", { name: "Reason" }).selectOption("Resigned");
  await plain.getByRole("button", { name: "Offboard Dan" }).click();
  await expect(plain.getByRole("status")).toContainText(`Dan's last day is ${iso(15)}`);
  await ctx.close();

  await page.reload();
  await expect(page.getByRole("status").filter({ hasText: "Dan's last day" })).toBeVisible();
  await fine(page);
  await page.goto(`/people/${danId}`);
  await expect(page.getByRole("link", { name: `Last day ${iso(15)}` })).toBeVisible();
  await expect(page.getByText("No pending or coming leave.")).toBeVisible();

  // #204: called off without JavaScript; Dan is employed again, and his leave stays cancelled
  const off = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const bare = await off.newPage();
  await bare.goto(`/people/${danId}/offboard`);
  await expect(bare.getByText("won't be restored")).toBeVisible();
  await bare.getByRole("button", { name: "Cancel offboarding" }).click();
  await expect(bare).toHaveURL(new RegExp(`/people/${danId}$`));
  await expect(bare.getByRole("link", { name: "Offboard" })).toBeVisible();
  await off.close();
  await page.reload();
  await expect(page.getByText("No pending or coming leave.")).toBeVisible();

  // with JavaScript too, for Ruth, who has no reports or leave
  const ruthId = psql(`select id from employee where work_email = '${ruth}'`);
  await page.goto(`/people/${ruthId}/offboard?last=${iso(15)}`);
  await fine(page);
  await page.getByRole("combobox", { name: "Reason" }).selectOption("Retired");
  await page.getByRole("button", { name: "Offboard Ruth" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Ruth's last day" })).toBeVisible();
  // and called off with it
  await page.getByRole("button", { name: "Cancel offboarding" }).click();
  await expect(page).toHaveURL(new RegExp(`/people/${ruthId}$`));
  await expect(page.getByRole("link", { name: "Offboard" })).toBeVisible();
  // once the last day has passed there is nothing to cancel
  psql(`update employee set end_date = '${iso(-3)}' where id = '${ruthId}'`);
  await page.goto(`/people/${ruthId}/offboard`);
  await expect(page.getByText("can't be cancelled")).toBeVisible();
  await expect(page.getByRole("button", { name: "Cancel offboarding" })).toHaveCount(0);
  await fine(page);

  // the only HR admin can't go
  const jordanId = psql(`select manager_id from employee where work_email = '${ruth}'`);
  await page.goto(`/people/${jordanId}/offboard`);
  await expect(page.getByRole("alert")).toContainText("only HR admin");
  await fine(page);
});
