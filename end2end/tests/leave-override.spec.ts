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

test("S15 Override: HR decides instead of the Manager, or changes the dates", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set Ruth's manager");
  const id = `${Date.now()}-${info.project.name}-ovr`;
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

  // both of Ruth's requests wait on Dan, her Manager
  const r = await accept(browser, info, links[1]);
  await ask(r.page, "2027-03", /^1 March/, /^5 March/, "Send request · 1 Mar – 5 Mar");
  await ask(r.page, "2027-04", /^5 April/, /^6 April/, "Send request · 5 Apr – 6 Apr");
  const ids = psql(`select r.id from leave_request r join employee e on e.id = r.employee_id
    where e.work_email = '${ruth}' order by r.start_date`).split("\n");

  // HR decides instead: Dan will see that it was
  await page.goto("/leave/requests/" + ids[1]);
  const april = page.getByRole("article", { name: "Ruth Alvarez · Annual leave" });
  await expect(april).toContainText("Waiting for Dan Okafor, Ruth's manager. You can decide instead. Dan will see that you did.");
  await noAxeViolations(page);
  await april.getByText("Decline…").click();
  await april.getByLabel("Reason, which Ruth will see").fill("Audit week");
  await april.getByRole("button", { name: "Decline", exact: true }).click();
  await expect(page.getByRole("status")).toContainText("Declined Ruth's leave, 5 Apr – 6 Apr");
  await expect(april).toContainText("Declined by Jordan Lee (HR), instead of Dan Okafor: Audit week");

  // without JavaScript, HR changes March's dates: 3 working days, recounted and approved
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const hr = await plain.newPage();
  await hr.goto("/leave/requests/" + ids[0]);
  const march = hr.getByRole("article", { name: "Ruth Alvarez · Annual leave" });
  await march.getByText("Edit dates…").click();
  await march.getByLabel("Last day").fill("2027-03-03");
  await march.getByLabel("Why you're changing it").fill("Agreed with Ruth by phone");
  await expect(march.getByText("Ruth and Dan Okafor see this note")).toBeVisible();
  await march.getByRole("button", { name: "Save change and approve" }).click();
  await hr.goto("/leave/requests/" + ids[0]);
  await expect(march).toContainText("Approved.");
  await expect(march).toContainText("3 working days");
  await expect(march).toContainText("Dates changed by Jordan Lee from 1 Mar – 5 Mar to 1 Mar – 3 Mar: Agreed with Ruth by phone");
  await expect(march).toContainText("Approved by Jordan Lee (HR), instead of Dan Okafor");
  await plain.close();

  // the Manager's inbox is empty, he was told, and he can't change dates himself
  const d = await accept(browser, info, links[0]);
  await expect(d.page.getByText("No leave requests from your team")).toBeVisible();
  await d.page.goto("/notifications");
  await expect(d.page.getByText(/Jordan Lee changed Ruth Alvarez's Annual leave to 1 Mar – 3 Mar and approved, instead of you/)).toBeVisible();
  await d.page.goto("/leave/requests/" + ids[0]);
  await expect(d.page.getByRole("article", { name: "Ruth Alvarez · Annual leave" })).toContainText("Approved.");
  await expect(d.page.getByText("Edit dates…")).toHaveCount(0);
  await noAxeViolations(d.page);
  await r.page.goto("/notifications");
  await expect(r.page.getByText("Annual leave changed to 1 Mar – 3 Mar and approved: Agreed with Ruth by phone")).toBeVisible();
  await expect(r.page.getByText("Annual leave, 5 Apr – 6 Apr, declined: Audit week")).toBeVisible();
  await r.ctx.close();
  await d.ctx.close();
});
