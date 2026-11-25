import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S11 Add employee refuses every problem at once, then opens the new profile", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-add`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  await page.goto("/people/new");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Add employee");
  await expect(page.getByRole("button", { name: "Save & invite" })).toBeDisabled();
  await noAxeViolations(page);

  // no start date, and an email someone already has (in another case): both named, nothing saved
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`JORDAN-${id}@e2e.test`);
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("alert")).toHaveText("2 things to fix. Nothing was saved yet.");
  await expect(page.getByLabel("Work email")).toHaveAccessibleDescription(/Jordan Lee already uses this email/);
  await expect(page.getByRole("textbox", { name: /^Start date/ })).toHaveAccessibleDescription(/Add a start date/);
  await expect(page.getByRole("link", { name: "open Jordan Lee's profile" })).toBeVisible();
  await noAxeViolations(page);

  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page).toHaveURL(/\/people\/[0-9a-f-]{36}$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const job = page.getByRole("region", { name: "Job" });
  await expect(job).toContainText(`ruth-${id}@e2e.test`);
  await expect(job).toContainText("2026-01-05");
  await expect(job).toContainText("Full-time");
  await expect(job).not.toContainText("3,900");
  await noAxeViolations(page);
});

test("S8 People lists everyone, filters by status and search, and opens Add employee", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-people`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail).toBeVisible();

  // someone who starts next year is upcoming
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill(`${new Date().getFullYear() + 1}-01-05`);
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  await rail.getByRole("link", { name: "People" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("People");
  const status = page.getByRole("group", { name: "Status" });
  await expect(status.getByRole("button", { name: "All 2" })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByRole("row")).toHaveCount(3);
  await expect(page.getByRole("row", { name: /Ruth Alvarez/ })).toContainText("Upcoming");
  await expect(page.getByRole("row", { name: /Jordan Lee/ })).toContainText("Employed");
  await noAxeViolations(page);

  await status.getByRole("button", { name: "Upcoming 1" }).click();
  await expect(page.getByRole("row")).toHaveCount(2);
  await status.getByRole("button", { name: "Leaving 0" }).click();
  await expect(page.getByRole("heading", { name: "No one is leaving" })).toBeVisible();

  await status.getByRole("button", { name: /^All/ }).click();
  await page.getByLabel("Filter people").fill("RUTH");
  await expect(page.getByRole("row")).toHaveCount(2);
  await page.getByLabel("Filter people").fill("Rachel");
  await expect(page.getByRole("heading", { name: 'No one matches "Rachel"' })).toBeVisible();
  await noAxeViolations(page);
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect(page.getByRole("row")).toHaveCount(3);

  await page.getByRole("link", { name: "Ruth Alvarez" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  await page.goBack();
  await page.getByRole("link", { name: "Add employee" }).click();
  await expect(page).toHaveURL(/\/people\/new$/);
  await page.getByRole("link", { name: "Cancel" }).click();
  await expect(page).toHaveURL(/\/people$/);
});
