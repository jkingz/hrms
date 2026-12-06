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

test("S14 Team leave: Managers see their Direct reports, HR everyone, by team and month", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set Ruth's manager");
  const id = `${Date.now()}-${info.project.name}-cal`;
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

  // Ruth asks twice in March 2027; she has no Direct reports, so no calendar of her own
  const r = await accept(browser, info, links[1]);
  await ask(r.page, "2027-03", /^1 March/, /^5 March/, "Send request · 1 Mar – 5 Mar");
  await ask(r.page, "2027-03", /^15 March/, /^16 March/, "Send request · 15 Mar – 16 Mar");
  await r.page.goto("/leave");
  await expect(r.page.getByText("The team calendar is for managers and HR.")).toBeVisible();
  await r.ctx.close();
  const ids = psql(`select r.id from leave_request r join employee e on e.id = r.employee_id
    where e.work_email = '${ruth}' order by r.start_date`).split("\n");

  // Dan approves the first, then sees his team: Ruth alone, approved and pending told apart in words
  const d = await accept(browser, info, links[0]);
  await d.page.goto("/leave/requests/" + ids[0]);
  await d.page.getByRole("button", { name: "Approve" }).click();
  await expect(d.page.getByRole("status")).toContainText("Approved");
  await d.page.goto("/leave?m=2027-03");
  const march = d.page.getByRole("region", { name: "Leave in March 2027" });
  await expect(march.getByRole("rowheader")).toHaveText(["Ruth Alvarez", "Off"]);
  await expect(march.getByRole("link", { name: "Ruth Alvarez, Annual leave, 1 Mar – 5 Mar, approved" })).toBeVisible();
  const pending = march.getByRole("link", { name: "Ruth Alvarez, Pending · Annual leave, 15 Mar – 16 Mar" });
  await expect(pending).toContainText("Pending · Annual");
  await noAxeViolations(d.page);
  // the month scrolls inside its region; the page itself never scrolls sideways (§13)
  expect(await d.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
  await pending.click();
  await expect(d.page).toHaveURL(new RegExp(ids[1]));
  await expect(d.page.getByRole("article", { name: "Ruth Alvarez · Annual leave" })).toBeVisible();

  // an empty month says so, and the month links move on
  await d.page.goto("/leave?m=2027-05");
  await expect(d.page.getByText("No one is off in May 2027.")).toBeVisible();
  await d.page.getByRole("link", { name: "Previous month" }).click();
  await expect(d.page.getByRole("heading", { name: "April 2027" })).toBeVisible();
  await noAxeViolations(d.page);
  await d.ctx.close();

  // HR sees everyone, and without JavaScript narrows it to Dan's team
  await page.goto("/leave?m=2027-03");
  await expect(page.getByRole("rowheader")).toHaveText(["Dan Okafor", "Jordan Lee", "Ruth Alvarez", "Off"]);
  await noAxeViolations(page);
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const hr = await plain.newPage();
  await hr.goto("/leave?m=2027-03");
  await hr.getByLabel("Team").selectOption({ label: "Dan Okafor's team" });
  await hr.getByRole("button", { name: "Show" }).click();
  await expect(hr).toHaveURL(/team=/);
  await expect(hr.getByRole("rowheader")).toHaveText(["Ruth Alvarez", "Off"]);
  await plain.close();
});
