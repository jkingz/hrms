import { test, expect, type Page, type Browser, type TestInfo } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

const psql = (sql: string) =>
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qAtc", sql]).toString().trim();

/** Opens a one-time link in a fresh context, as its own User. */
async function accept(browser: Browser, info: TestInfo, link: string) {
  const ctx = await browser.newContext(info.project.use);
  const page = await ctx.newPage();
  await page.goto(link);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByRole("button", { name: "Set password & continue" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeAttached();
  return { ctx, page };
}

/** Asks for Annual leave on E2, as page's User. */
async function ask(page: Page, month: string, from: RegExp, to: RegExp, button: string) {
  await page.goto("/leave/request?m=" + month);
  await page.getByRole("link", { name: from }).click();
  await page.getByRole("link", { name: to }).click();
  await page.getByRole("button", { name: button }).click();
  await expect(page.getByRole("status")).toContainText("Annual leave");
}

test("S7 and S15: the approver on record decides leave, and the Employee is told", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set Ruth's manager");
  const id = `${Date.now()}-${info.project.name}-s15`;
  const [jordan, dan, ruth] = [`jordan-${id}@e2e.test`, `dan-${id}@e2e.test`, `ruth-${id}@e2e.test`];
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

  const links: string[] = [];
  for (const [first, last, email] of [["Dan", "Okafor", dan], ["Ruth", "Alvarez", ruth]]) {
    await page.goto("/people/new");
    await page.getByLabel("First name").fill(first);
    await page.getByLabel("Last name").fill(last);
    await page.getByLabel("Work email").fill(email);
    await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
    await page.getByRole("button", { name: "Save without invite" }).click();
    const login = page.getByRole("region", { name: "Login" });
    await login.getByRole("button", { name: "Invite" }).click();
    links.push(await login.getByLabel("One-time link").inputValue());
  }
  psql(`
    with j as (select company_id from app_user where email = '${jordan}'),
    r as (update employee set manager_id = (select id from employee where work_email = '${dan}') where work_email = '${ruth}')
    update company set date_format = 'D MMM YYYY' where id = (select company_id from j)`);

  // Ruth asks; she reports to Dan. Dan asks too; he has no Manager, so his goes to HR.
  const r = await accept(browser, info, links[1]);
  await ask(r.page, "2027-03", /^1 March/, /^5 March/, "Send request · 1 Mar – 5 Mar");
  const d = await accept(browser, info, links[0]);
  await ask(d.page, "2027-04", /^5 April/, /^6 April/, "Send request · 5 Apr – 6 Apr");

  // S7 for a Manager: his Direct report's leave only, with what the decision needs
  await d.page.goto("/");
  await expect(d.page.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
  await expect(d.page.getByRole("link", { name: /Ruth Alvarez wants 1 Mar – 5 Mar off/ })).toBeVisible();
  await expect(d.page.getByText("Dan Okafor has no manager")).toHaveCount(0);
  const pane = d.page.getByRole("article", { name: "Ruth Alvarez · Annual leave" });
  await expect(pane).toContainText("5 working days");
  await expect(pane).toContainText("15 days left for 2027");
  await expect(pane).toContainText("Nobody else on the team is off");
  await expect(pane).toContainText("Requested by Ruth Alvarez");
  await noAxeViolations(d.page);

  // declining needs a reason
  await pane.getByText("Decline…").click();
  await pane.getByRole("button", { name: "Decline", exact: true }).click();
  await expect(pane.getByRole("alert")).toContainText("give a reason");
  await noAxeViolations(d.page);
  await pane.getByRole("button", { name: "Approve" }).click();
  await expect(d.page.getByRole("status")).toContainText("Approved Ruth's leave, 1 Mar – 5 Mar");
  await expect(d.page.getByText("No leave requests from your team")).toBeVisible();
  await noAxeViolations(d.page);

  // HR, without JavaScript: Dan has no Manager, so his request is Blocking, declined with a reason
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const hr = await plain.newPage();
  await hr.goto("/?type=leave");
  await expect(hr.getByRole("link", { name: /Dan Okafor has no manager/ })).toBeVisible();
  const his = hr.getByRole("article", { name: "Dan Okafor · Annual leave" });
  await expect(his).toContainText("Dan has no manager, so this request came to HR.");
  await his.getByText("Decline…").click();
  await his.getByLabel("Reason, which Dan will see").fill("Stocktake that week");
  await his.getByRole("button", { name: "Decline", exact: true }).click();
  await hr.goto("/?type=leave");
  await expect(hr.getByText("Dan Okafor has no manager")).toHaveCount(0);
  await plain.close();

  // each is told, and S15 shows the decision in the request's history
  await r.page.goto("/notifications");
  await expect(r.page.getByText("Annual leave, 1 Mar – 5 Mar, approved.")).toBeVisible();
  await d.page.goto("/notifications");
  await expect(d.page.getByText("Annual leave, 5 Apr – 6 Apr, declined: Stocktake that week")).toBeVisible();
  const request = psql(`select r.id from leave_request r join employee e on e.id = r.employee_id where e.work_email = '${ruth}'`);
  await r.page.goto("/leave/requests/" + request);
  await expect(r.page.getByText("Approved.", { exact: true })).toBeVisible();
  await expect(r.page.getByText("Approved by Dan Okafor")).toBeVisible();
  await noAxeViolations(r.page);
  await r.ctx.close();
  await d.ctx.close();
});
