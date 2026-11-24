import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

// UTC+14, so a History day is never UTC's by accident
test.use({ timezoneId: "Pacific/Kiritimati" });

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

  // sign-up took the browser's Time zone; a date format and Time zone change, then a Department
  await page.goto("/settings?section=company");
  const zone = page.getByLabel("Time zone");
  await expect(zone).toHaveValue("Pacific/Kiritimati");
  await expect(zone).toHaveAccessibleDescription(/Set from your browser when you signed up/);
  await noAxeViolations(page);
  await page.getByLabel("22/11/2025").check();
  await zone.selectOption("Pacific/Auckland");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await page.goto("/settings?section=departments");
  await page.getByRole("button", { name: "Add a department" }).click();
  await page.getByRole("textbox", { name: "Department name" }).fill("Sales");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");

  await page.getByRole("link", { name: "History" }).click();
  const entries = page.getByRole("listitem");
  // days are the Company's Time zone's
  const day = new Intl.DateTimeFormat("en-GB", { timeZone: "Pacific/Auckland" }).format(new Date());
  await expect(entries).toHaveCount(3);
  await expect(entries.nth(0)).toHaveText(`Department Sales · NameSalesJordan Lee · ${day}`);
  await expect(entries.nth(1)).toContainText(/Company · Time zonePacific\/Kiritimati → +changed to Pacific\/Auckland/);
  await expect(entries.nth(2)).toContainText("Company · Date format");
  // the old and new formats, each as a sample date
  await expect(entries.nth(2)).toContainText(/2025-11-22 → +changed to 22\/11\/2025/);
  await expect(entries.nth(2)).toContainText(`Jordan Lee · ${day}`);
  await noAxeViolations(page);
});
