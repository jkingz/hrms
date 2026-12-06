import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

const psql = (sql: string) =>
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qAtc", sql]).toString().trim();

test("S9 Leave: HR records leave on someone's behalf; their Manager sees it read-only", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set Ruth's manager");
  const id = `${Date.now()}-${info.project.name}-rec`;
  const [jordan, dan, ruth] = [`jordan-${id}@e2e.test`, `dan-${id}@e2e.test`, `ruth-${id}@e2e.test`];
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(jordan);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/setup?step=leave");
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL(/step=holidays/);

  let danLink = "";
  for (const [first, last, email] of [["Dan", "Okafor", dan], ["Ruth", "Alvarez", ruth]]) {
    await page.goto("/people/new");
    await page.getByLabel("First name").fill(first);
    await page.getByLabel("Last name").fill(last);
    await page.getByLabel("Work email").fill(email);
    await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
    await page.getByRole("button", { name: "Save without invite" }).click();
    const login = page.getByRole("region", { name: "Login" });
    if (first === "Dan") {
      await login.getByRole("button", { name: "Invite" }).click();
      danLink = await login.getByLabel("One-time link").inputValue();
    } else {
      await expect(login).toBeVisible();
    }
  }
  psql(`
    with r as (update employee set manager_id = (select id from employee where work_email = '${dan}') where work_email = '${ruth}')
    update company set date_format = 'D MMM YYYY' where id = (select company_id from app_user where email = '${jordan}')`);
  const ruthId = psql(`select id from employee where work_email = '${ruth}'`);

  // S9's Leave section before anything is booked
  await page.goto("/people/" + ruthId);
  const leave = page.getByRole("region", { name: "Leave" });
  await expect(leave).toContainText("No pending or coming leave.");
  await expect(leave).toContainText("Annual");
  await noAxeViolations(page);

  // without JavaScript, HR records Ruth's week: approved as it's entered
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const hr = await plain.newPage();
  await hr.goto("/people/" + ruthId);
  await hr.getByRole("region", { name: "Leave" }).getByRole("link", { name: "Record leave" }).click();
  await expect(hr.getByRole("heading", { name: "Record leave for Ruth Alvarez" })).toBeVisible();
  await hr.goto(`/leave/request?for=${ruthId}&m=2027-03`);
  await hr.getByRole("link", { name: /^1 March/ }).click();
  await hr.getByRole("link", { name: /^5 March/ }).click();
  await expect(hr.getByText("Approved as you record it, and taken from Ruth Alvarez's balance")).toBeVisible();
  // axe runs in the page, so it checks the same form where JavaScript is on
  await page.goto(`/leave/request?for=${ruthId}&from=2027-03-01&to=2027-03-05&m=2027-03`);
  await expect(page.getByText("Approved as you record it, and taken from Ruth Alvarez's balance")).toBeVisible();
  await noAxeViolations(page);
  await hr.getByRole("button", { name: "Record leave · 1 Mar – 5 Mar" }).click();
  await expect(hr).toHaveURL(new RegExp(`/people/${ruthId}\\?saved=leave`));
  const recorded = hr.getByRole("region", { name: "Leave" });
  await expect(recorded.getByRole("status")).toHaveText("Leave recorded");
  await expect(recorded).toContainText("1 Mar – 5 Mar");
  await expect(recorded).toContainText("Annual · 5 working days");
  await expect(recorded).toContainText("Approved");

  // the same rules as E2: overlapping it is refused
  await hr.goto(`/leave/request?for=${ruthId}&m=2027-03`);
  await hr.getByRole("link", { name: /^4 March/ }).click();
  await hr.getByRole("link", { name: /^8 March/ }).click();
  await expect(hr.getByRole("alert")).toContainText("Ruth Alvarez already has leave on 1 Mar – 5 Mar");
  await plain.close();
  expect(psql(`select status || ' ' || (created_by = decided_by) from leave_request r join employee e on e.id = r.employee_id
    where e.work_email = '${ruth}'`)).toBe("approved true");

  // Dan, her Manager, sees it on S9 but can't record leave
  const ctx = await browser.newContext(info.project.use);
  const d = await ctx.newPage();
  await d.goto(danLink);
  await d.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await d.getByRole("button", { name: "Set password & continue" }).click();
  await expect(d.getByRole("navigation", { name: "Main" })).toBeAttached();
  await d.goto("/people/" + ruthId);
  const his = d.getByRole("region", { name: "Leave" });
  await expect(his).toContainText("1 Mar – 5 Mar");
  await expect(his.getByRole("link", { name: "Record leave" })).toHaveCount(0);
  await noAxeViolations(d);
  await d.goto("/leave/request?for=" + ruthId);
  await expect(d.getByText("Only HR admins can record leave for someone else.")).toBeVisible();
  await ctx.close();
});
