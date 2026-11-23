import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S19 History lists Company-level changes, newest first, in the Company's formats", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-history`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // nothing saved yet: the empty state says what will appear
  await page.goto("/settings?section=history");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("History");
  await expect(page.getByText("No changes yet.")).toBeVisible();
  await noAxeViolations(page);

  // a date format change, then a Department
  await page.goto("/settings?section=company");
  await page.getByLabel("22/11/2025").check();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await page.goto("/settings?section=departments");
  await page.getByRole("button", { name: "Add a department" }).click();
  await page.getByRole("textbox", { name: "Department name" }).fill("Sales");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");

  await page.getByRole("link", { name: "History" }).click();
  const entries = page.getByRole("listitem");
  // days are UTC until the Company has a time zone
  const [y, m, d] = new Date().toISOString().slice(0, 10).split("-");
  const day = `${d}/${m}/${y}`;
  await expect(entries).toHaveCount(2);
  await expect(entries.nth(0)).toHaveText(`Department Sales · NameSalesJordan Lee · ${day}`);
  await expect(entries.nth(1)).toContainText("Company · Date format");
  // the old and new formats, each as a sample date
  await expect(entries.nth(1)).toContainText(/2025-11-22 → +changed to 22\/11\/2025/);
  await expect(entries.nth(1)).toContainText(`Jordan Lee · ${day}`);
  await noAxeViolations(page);
});
