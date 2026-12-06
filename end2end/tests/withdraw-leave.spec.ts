import { test, expect, type Page, type Browser, type TestInfo } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

const psql = (sql: string) =>
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qAtc", sql]).toString().trim();

async function accept(browser: Browser, info: TestInfo, link: string) {
  const ctx = await browser.newContext(info.project.use);
  const page = await ctx.newPage();
  await page.goto(link);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByRole("button", { name: "Set password & continue" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeAttached();
  return { ctx, page };
}

async function ask(page: Page, month: string, from: RegExp, to: RegExp, button: string) {
  await page.goto("/leave/request?m=" + month);
  await page.getByRole("link", { name: from }).click();
  await page.getByRole("link", { name: to }).click();
  await page.getByRole("button", { name: button }).click();
  await expect(page.getByRole("status")).toContainText("Annual leave");
}

test("E1 and S15: an Employee withdraws pending leave and cancels approved leave before it starts", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set Ruth's manager");
  const id = `${Date.now()}-${info.project.name}-wdr`;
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

  // Ruth asks twice; both wait on Dan, her Manager
  const r = await accept(browser, info, links[1]);
  await ask(r.page, "2099-03", /^2 March/, /^4 March/, "Send request · 2 Mar – 4 Mar");
  await ask(r.page, "2099-04", /^6 April/, /^7 April/, "Send request · 6 Apr – 7 Apr");

  // from E1, she opens March's and withdraws it
  await r.page.goto("/");
  await r.page.getByRole("link", { name: /2 Mar – 4 Mar/ }).click();
  const march = r.page.getByRole("article", { name: "Ruth Alvarez · Annual leave" });
  await march.getByText("Withdraw request…").click();
  await expect(march).toContainText("It leaves Dan Okafor's inbox.");
  await noAxeViolations(r.page);
  await march.getByRole("button", { name: "Withdraw request" }).click();
  await expect(r.page.getByRole("status")).toContainText("Withdrew your leave, 2 Mar – 4 Mar");
  await expect(march).toContainText("Withdrawn by Ruth.");

  // Dan's inbox holds April's alone; he approves it
  const d = await accept(browser, info, links[0]);
  const april = psql(`select r.id from leave_request r join employee e on e.id = r.employee_id
    where e.work_email = '${ruth}' and r.start_date = '2099-04-06'`);
  await d.page.goto("/leave/requests/" + april);
  await d.page.getByRole("button", { name: "Approve" }).click();
  await expect(d.page.getByRole("status")).toContainText("Approved");
  await expect(d.page.getByText("Cancel leave…")).toHaveCount(0);

  // without JavaScript, Ruth cancels April: its days go back, and Dan is told
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await r.ctx.storageState() });
  const nojs = await plain.newPage();
  await nojs.goto("/leave/requests/" + april);
  const art = nojs.getByRole("article", { name: "Ruth Alvarez · Annual leave" });
  await art.getByText("Cancel leave…").click();
  await art.getByRole("button", { name: "Cancel leave" }).click();
  await nojs.goto("/leave/requests/" + april);
  await expect(art).toContainText("Cancelled. Its days went back to the balance.");
  await expect(art).toContainText("Cancelled by Ruth Alvarez");
  await plain.close();

  await d.page.goto("/");
  await expect(d.page.getByText("No leave requests from your team")).toBeVisible();
  await d.page.goto("/notifications");
  await expect(d.page.getByText("Ruth Alvarez cancelled their Annual leave, 6 Apr – 7 Apr.")).toBeVisible();
  await noAxeViolations(d.page);
  await r.ctx.close();
  await d.ctx.close();
});
