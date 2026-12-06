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

test("S7 and S15: pending leave of an approver whose login is disabled goes to HR, flagged", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to set Ruth's manager and disable Dan's login");
  const id = `${Date.now()}-${info.project.name}-reroute`;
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
  psql(`update employee set manager_id = (select id from employee where work_email = '${dan}') where work_email = '${ruth}'`);

  // Ruth asks; it waits on Dan, her Manager
  const r = await accept(browser, info, links[1]);
  await r.page.goto("/leave/request?m=2027-03");
  await r.page.getByRole("link", { name: /^1 March/ }).click();
  await r.page.getByRole("link", { name: /^5 March/ }).click();
  await r.page.getByRole("button", { name: /^Send request/ }).click();
  await expect(r.page.getByRole("status")).toContainText("Annual leave");
  await r.ctx.close();
  await page.goto("/?type=leave");
  await expect(page.getByText(/Ruth Alvarez/)).toHaveCount(0);

  // offboarding (M7) will disable Dan's login; here, SQL. HR has it now, flagged with why
  psql(`update app_user set disabled_at = now() where email = '${dan}'`);
  await page.goto("/?type=leave");
  await expect(page.getByRole("link", { name: /Dan Okafor's login is disabled/ })).toBeVisible();
  const pane = page.getByRole("article", { name: "Ruth Alvarez · Annual leave" });
  await expect(pane).toContainText("Dan Okafor's login is disabled, so this request came to HR.");
  await noAxeViolations(page);
});
