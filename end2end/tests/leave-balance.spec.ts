import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S9 Leave: HR sets a starter's first-year Allowance and adds an Adjustment with a reason", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-bal`;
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

  // Ruth starts today, so this is her first Leave year; Dan started years ago
  const today = new Date().toLocaleDateString("en-CA");
  const profiles: Record<string, string> = {};
  for (const [first, last, start] of [["Ruth", "Alvarez", today], ["Dan", "Okafor", "2024-01-08"]]) {
    await page.goto("/people/new");
    await page.getByLabel("First name").fill(first);
    await page.getByLabel("Last name").fill(last);
    await page.getByLabel("Work email").fill(`${first.toLowerCase()}-${id}@e2e.test`);
    await page.getByRole("textbox", { name: /^Start date/ }).fill(start);
    await page.getByRole("button", { name: "Save without invite" }).click();
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(`${first} ${last}`);
    profiles[first] = page.url();
  }

  await page.goto(profiles.Ruth);
  await page.getByRole("region", { name: "Leave" }).getByRole("link", { name: "Edit balances" }).click();
  await expect(page.getByRole("form", { name: "Annual allowance" })).toBeVisible();
  await noAxeViolations(page);

  // without JavaScript
  const plain = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const hr = await plain.newPage();
  await hr.goto(`${profiles.Ruth}?edit=leave`);
  const allowance = hr.getByRole("form", { name: "Annual allowance" });
  await allowance.getByLabel(/^Allowance this first Leave year/).fill("15");
  await allowance.getByRole("button", { name: "Save allowance" }).click();
  const leave = hr.getByRole("region", { name: "Leave" });
  await expect(leave.getByRole("status")).toHaveText("Balance saved");
  await expect(leave).toContainText("15 of 15 days left");

  await hr.goto(`${profiles.Ruth}?edit=leave`);
  let adjust = hr.getByRole("form", { name: "Annual adjustment" });
  await adjust.getByLabel(/^Adjustment, in days/).fill("2");
  await adjust.getByRole("button", { name: "Add adjustment" }).click();
  await expect(hr.getByRole("alert")).toHaveText("Say why the Balance changes.");
  await hr.goto(`${profiles.Ruth}?edit=leave`);
  adjust = hr.getByRole("form", { name: "Annual adjustment" });
  await adjust.getByLabel(/^Adjustment, in days/).fill("2");
  await adjust.getByLabel(/^Reason/).fill("Worked the stocktake weekend");
  await adjust.getByRole("button", { name: "Add adjustment" }).click();
  await expect(leave.getByRole("status")).toHaveText("Balance saved");
  await expect(leave).toContainText("17 of 17 days left");
  await plain.close();

  // both in S9's History, with the reason
  await page.goto(profiles.Ruth);
  const list = page.getByRole("region", { name: "History" }).getByRole("list", { name: "Change history" });
  await expect(list.getByText(/Annual adjustment reason \d{4}: not set → Worked the stocktake weekend/)).toBeVisible();
  await expect(list.getByText(/Annual adjustment \d{4}: 0 → 2/)).toBeVisible();
  await expect(list.getByText(/Annual allowance \d{4}: 20 → 15/)).toBeVisible();
  await noAxeViolations(page);

  // past his first Leave year, Dan's Allowance isn't editable; an Adjustment still is
  await page.goto(`${profiles.Dan}?edit=leave`);
  await expect(page.getByRole("form", { name: "Annual adjustment" })).toBeVisible();
  await expect(page.getByRole("form", { name: "Annual allowance" })).toHaveCount(0);
});
