import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

const noSidewaysScroll = async (page: Page) =>
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);

test("S16 Payroll readiness: flags link to their fix, values stay masked, only HR opens it", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-payroll`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const profile = page.url();

  // January 2026: Ruth is a Starter with no bank account
  await page.goto("/payroll?m=2026-01");
  await expect(page.getByRole("heading", { level: 2, name: "January 2026" })).toBeVisible();
  const ruth = page.getByRole("table", { name: "Rows" }).getByRole("row", { name: /Ruth Alvarez/ });
  await expect(ruth).toContainText("Starter");
  await expect(ruth).toContainText("Starts 2026-01-05");
  await expect(ruth.getByRole("img", { name: "Hidden", exact: true })).toBeVisible();
  await expect(ruth).toContainText("a month");
  await expect(ruth).toContainText("Missing");
  await noAxeViolations(page);
  await noSidewaysScroll(page);

  await page.getByRole("region", { name: "To fix" }).getByRole("link", { name: "Ruth Alvarez has no bank account" }).click();
  await expect(page.getByRole("form", { name: "Edit bank and ID" })).toBeVisible();
  await page.getByRole("textbox", { name: /^Account number/ }).fill("55519384412");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("region", { name: "Bank and ID" }).getByRole("status")).toHaveText("Saved");

  await page.goto("/payroll?m=2026-01");
  await expect(ruth.getByRole("img", { name: "Hidden, ends in 4412" })).toBeVisible();
  await expect(page.getByRole("region", { name: "To fix" })).toContainText("Nothing to fix.");
  const html = await (await page.request.get("/payroll?m=2026-01")).text();
  expect(html).toContain("Ruth Alvarez");
  for (const secret of ["55519384412", "3,900", "3900.00"]) expect(html).not.toContain(secret);

  // plain links, so it works without JavaScript; the month before has no one
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const p = await plain.newPage();
  await p.goto("/payroll?m=2026-02");
  await expect(p.getByText("Nothing changed in February")).toBeVisible();
  await p.goto("/payroll?m=2026-01");
  await p.getByRole("link", { name: "Previous month" }).click();
  await expect(p.getByText("No one works here in December 2025.")).toBeVisible();
  await plain.close();

  // Ruth, an Employee, gets the 403
  await page.goto(profile);
  const login = page.getByRole("region", { name: "Login" });
  await login.getByRole("button", { name: "Invite" }).click();
  const link = await login.getByLabel("One-time link").inputValue();
  await page.context().clearCookies();
  await page.goto(link);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByRole("button", { name: "Set password & continue" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeAttached();
  await page.goto("/payroll?m=2026-01");
  await expect(page.getByRole("heading", { name: "This page is for HR admins" })).toBeVisible();
  await expect(page.getByText("Ruth Alvarez has")).toHaveCount(0);
});

test("S16 Export CSV: flags are confirmed first, the file holds full values, the log records it", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-export`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  // the first Export asks for the Column mapping; the default is kept
  await page.goto("/payroll?m=2026-01");
  await page.getByRole("link", { name: "Export CSV" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Column mapping" })).toBeVisible();
  await page.getByRole("button", { name: "Save mapping" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "January 2026" })).toBeVisible();

  // a flag is open: the link asks first, and the file isn't served without the confirmation
  await page.getByRole("link", { name: "Export CSV" }).click();
  const confirm = page.getByRole("region", { name: "Export with things left to fix?" });
  await expect(confirm).toContainText("Ruth Alvarez has no bank account");
  await noAxeViolations(page);
  await noSidewaysScroll(page);
  const asked = await page.request.get("/payroll.csv?m=2026-01", { maxRedirects: 0 });
  expect(asked.status()).toBe(303);
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    confirm.getByRole("link", { name: "Export anyway" }).click(),
  ]);
  expect(file.suggestedFilename()).toBe("payroll-2026-01.csv");

  // fix it: the next Export needs no confirmation and holds the full values
  await page.goto("/payroll?m=2026-01");
  await page.getByRole("region", { name: "To fix" }).getByRole("link", { name: "Ruth Alvarez has no bank account" }).click();
  await page.getByRole("textbox", { name: /^Account number/ }).fill("55519384412");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("region", { name: "Bank and ID" }).getByRole("status")).toHaveText("Saved");
  const res = await page.request.get("/payroll.csv?m=2026-01");
  expect(res.status()).toBe(200);
  expect(res.headers()["content-type"]).toBe("text/csv; charset=utf-8");
  const body = await res.text();
  expect(body.charCodeAt(0)).toBe(0xfeff);
  expect(body).toContain('"Ruth Alvarez"');
  expect(body).toContain('"3,900.00"');
  expect(body).toContain('"55519384412"');
  expect(body).toContain('"2026-01-05"');
  // the screen stays masked
  expect(await (await page.request.get("/payroll?m=2026-01")).text()).not.toContain("55519384412");

  // each Export is in the Access log
  await page.goto("/settings?section=access_log");
  await expect(page.getByRole("list", { name: "Reveals" }).getByText("Payroll export")).toHaveCount(2);
  expect(await (await page.request.get("/access-log.csv")).text()).not.toContain("55519384412");

  // plain links, so it works without JavaScript
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const p = await plain.newPage();
  await p.goto("/payroll?m=2026-01");
  await expect(p.getByRole("link", { name: "Export CSV" })).toHaveAttribute("href", "/payroll.csv?m=2026-01");
  await plain.close();
});

const BOM = String.fromCharCode(0xfeff);

test("S17 Column mapping: names, order and columns reach the file, reset restores, masked preview, no JavaScript", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-columns`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  await page.goto("/payroll/columns?m=2026-01");
  await expect(page.getByRole("heading", { level: 1, name: "Column mapping" })).toBeVisible();
  const preview = page.getByRole("region", { name: "What the accountant receives" });
  await expect(preview).toContainText("Ruth Alvarez");
  await expect(preview).toContainText("••••");
  expect(await page.content()).not.toContain("3,900");
  await noAxeViolations(page);
  await noSidewaysScroll(page);

  // keep four columns, rename Name to something a spreadsheet would run, and put it last
  for (const f of ["Job title", "Paid", "Old pay", "New pay", "New pay from", "Starts", "Leaves", "Bank account name", "Bank", "Bank routing code", "National ID", "Tax ID"]) {
    await page.getByRole("checkbox", { name: f, exact: true }).uncheck();
  }
  await page.getByRole("textbox", { name: "Name column name", exact: true }).fill("=Employee");
  await page.getByRole("spinbutton", { name: "Name position", exact: true }).fill("20");
  await page.getByRole("textbox", { name: "Pay column name", exact: true }).fill("Gross");
  await page.getByRole("button", { name: "Save mapping" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "January 2026" })).toBeVisible();
  const head = async () => (await (await page.request.get("/payroll.csv?m=2026-01&confirm=1")).text()).split("\r\n")[0];
  expect(await head()).toBe(BOM + '"Gross","Unpaid days","Bank account number","\'=Employee"');

  // saved: S17 shows it, the preview follows it
  await page.getByRole("link", { name: "Column mapping" }).click();
  await expect(page.getByRole("textbox", { name: "Pay column name", exact: true })).toHaveValue("Gross");
  await expect(page.getByRole("region", { name: "What the accountant receives" })).toContainText("Gross");
  // a name HR left empty is refused with the form kept
  await page.getByRole("textbox", { name: "Pay column name", exact: true }).fill(" ");
  await page.getByRole("button", { name: "Save mapping" }).click();
  await expect(page.getByRole("alert")).toHaveText("Give every column a name.");
  await noAxeViolations(page);

  // reset restores the default and stays on S17
  await page.goto("/payroll/columns?m=2026-01");
  await page.getByRole("button", { name: "Reset to default" }).click();
  await expect(page.getByRole("status")).toHaveText("Back to the default columns.");
  await expect(page.getByRole("textbox", { name: "Name column name", exact: true })).toHaveValue("Name");
  expect((await head()).startsWith(BOM + '"Name","Job title","Pay"')).toBe(true);

  // plain forms: works without JavaScript
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const p = await plain.newPage();
  await p.goto("/payroll/columns?m=2026-01");
  await p.getByRole("textbox", { name: "Name column name", exact: true }).fill("Person");
  await p.getByRole("button", { name: "Save mapping" }).click();
  await expect(p.getByRole("heading", { level: 2, name: "January 2026" })).toBeVisible();
  expect((await head()).startsWith(BOM + '"Person","Job title"')).toBe(true);
  await plain.close();
});

test("S18 Export history and S16's comparison: changed cells, Download again from the saved rows, the log", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-history`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // nothing exported yet
  await page.goto("/payroll/exports");
  await expect(page.getByText("No exports yet")).toBeVisible();
  await noAxeViolations(page);
  await noSidewaysScroll(page);

  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  // the first Export, with the default mapping, while the bank account is missing
  await page.goto("/payroll/columns?m=2026-01");
  await page.getByRole("button", { name: "Save mapping" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "January 2026" })).toBeVisible();
  const first = await (await page.request.get("/payroll.csv?m=2026-01&confirm=1")).text();
  await page.goto("/payroll?m=2026-01");
  await expect(page.getByRole("region", { name: /^0 changes since the Export on/ })).toBeVisible();

  // a bank account is added: the cell is marked, and the count follows
  await page.getByRole("region", { name: "To fix" }).getByRole("link", { name: "Ruth Alvarez has no bank account" }).click();
  await page.getByRole("textbox", { name: /^Account number/ }).fill("55519384412");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("region", { name: "Bank and ID" }).getByRole("status")).toHaveText("Saved");
  await page.goto("/payroll?m=2026-01");
  await expect(page.getByRole("region", { name: /^1 change since the Export on/ })).toBeVisible();
  const ruth = page.getByRole("table", { name: "Rows" }).getByRole("row", { name: /Ruth Alvarez/ });
  await expect(ruth).toContainText("Changed");
  await expect(page.getByRole("link", { name: /^Changed · 1/ })).toHaveAttribute("aria-current", "true");
  await page.getByRole("link", { name: /^All · 1/ }).click();
  await expect(page.getByRole("link", { name: /^All · 1/ })).toHaveAttribute("aria-current", "true");
  await expect(ruth).toBeVisible();
  expect(await (await page.request.get("/payroll?m=2026-01")).text()).not.toContain("55519384412");
  await noAxeViolations(page);
  await noSidewaysScroll(page);

  // S18 flags it, and Download again returns the file as it was saved
  await page.goto("/payroll/exports");
  const line = page.getByRole("list", { name: "Exports" }).getByRole("listitem");
  await expect(line).toContainText("January 2026");
  await expect(line).toContainText("1 change since");
  await noAxeViolations(page);
  await noSidewaysScroll(page);
  const href = await line.getByRole("link", { name: "Download again, January 2026" }).getAttribute("href");
  const again = await (await page.request.get(href!)).text();
  expect(again).toBe(first);
  expect(again).not.toContain("55519384412");
  await line.getByRole("link", { name: /^View changes in January 2026/ }).click();
  await expect(page.getByRole("region", { name: /^1 change since the Export on/ })).toBeVisible();

  // a second Export replaces it as the baseline; the first is marked replaced
  await page.request.get("/payroll.csv?m=2026-01");
  await page.goto("/payroll/exports");
  await expect(line).toHaveCount(2);
  await expect(line.first()).toContainText("Up to date");
  await expect(line.nth(1)).toContainText("Replaced by a later Export");

  // the log has the download
  await page.goto("/settings?section=access_log");
  await expect(page.getByRole("list", { name: "Reveals" }).getByText("Payroll export, downloaded again")).toHaveCount(1);

  // plain links, so it works without JavaScript
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const p = await plain.newPage();
  await p.goto("/payroll?m=2026-01&view=all");
  await expect(p.getByRole("link", { name: /^Changed ·/ })).toBeVisible();
  await p.goto("/payroll/exports");
  await expect(p.getByRole("link", { name: "Download again, January 2026" }).first()).toHaveAttribute("href", /^\/payroll\/exports\.csv\?id=/);
  await plain.close();
});

test("S16 Back-dated adjustment: tagged on the next period, one line in its Export, gone after", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-backdated`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const profile = page.url();

  // January is exported, then a raise dated inside it is entered
  await page.goto("/payroll/columns?m=2026-01");
  await page.getByRole("button", { name: "Save mapping" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "January 2026" })).toBeVisible();
  await page.request.get("/payroll.csv?m=2026-01&confirm=1");
  await page.goto(`${profile}?edit=pay`);
  await page.getByRole("textbox", { name: /^New amount/ }).fill("4,250.00");
  await page.getByRole("textbox", { name: /^Starts/ }).fill("2026-01-15");
  await page.getByRole("button", { name: "Add rate" }).click();
  await expect(page.getByRole("region", { name: "Pay" }).getByRole("status")).toHaveText("Saved");

  await page.goto("/payroll?m=2026-02");
  const ruth = page.getByRole("table", { name: "Rows" }).getByRole("row", { name: /Ruth Alvarez/ });
  await expect(ruth).toContainText("Back-dated to 2026-01-15");
  await expect(page.getByRole("region", { name: "Changes", exact: true })).toContainText("Back-dated adjustments");
  const plain = await page.context().browser()!.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const p = await plain.newPage();
  await p.goto("/payroll?m=2026-02");
  await expect(p.getByText("Back-dated to 2026-01-15")).toBeVisible();
  await plain.close();
  expect(await (await page.request.get("/payroll?m=2026-02")).text()).not.toContain("4,250");
  await noAxeViolations(page);
  await noSidewaysScroll(page);

  const feb = await (await page.request.get("/payroll.csv?m=2026-02&confirm=1")).text();
  expect(feb).toContain('"3,900.00","4,250.00","2026-01-15"');
  const march = await (await page.request.get("/payroll.csv?m=2026-03&confirm=1")).text();
  expect(march).not.toContain("2026-01-15");
  await page.goto("/payroll?m=2026-03");
  await expect(ruth).not.toContainText("Back-dated");
});

test("S7 pins last month's Payroll export until it is made", async ({ page, browser }, info) => {
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to make the Company older");
  const id = `${Date.now()}-${info.project.name}-due`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  // a Company founded today is not asked for last month
  const now = new Date();
  const last = new Date(now.getFullYear(), now.getMonth() - 1, 1);
  const name = last.toLocaleString("en-US", { month: "long" });
  const month = `${last.getFullYear()}-${String(last.getMonth() + 1).padStart(2, "0")}`;
  await page.goto("/");
  await expect(page.getByRole("link", { name: `Payroll export · ${name}` })).toHaveCount(0);
  execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-qc",
    `update company set created_at = '2020-01-01' where name = 'Brightwell ${id}'`]);

  await page.goto("/");
  const item = page.getByRole("link", { name: new RegExp(`Payroll export · ${name}`) });
  await expect(item).toContainText("Period closed");
  await expect(page.getByRole("link", { name: "Open readiness check" })).toBeVisible();
  await expect(page.getByRole("link", { name: /^Payroll \d/ })).toBeVisible();
  await noAxeViolations(page);
  await noSidewaysScroll(page);
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const p = await plain.newPage();
  await p.goto("/");
  await expect(p.getByRole("link", { name: new RegExp(`Payroll export · ${name}`) })).toBeVisible();
  await plain.close();

  await item.click();
  await expect(page.getByRole("heading", { level: 2, name: `${name} ${last.getFullYear()}` })).toBeVisible();
  await page.goto(`/payroll/columns?m=${month}`);
  await page.getByRole("button", { name: "Save mapping" }).click();
  await expect(page.getByRole("heading", { level: 2 })).toContainText(name);
  expect((await page.request.get(`/payroll.csv?m=${month}&confirm=1`)).status()).toBe(200);
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(item).toHaveCount(0);
});
