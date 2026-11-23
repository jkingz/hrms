import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S4 step 1 saves the Company's formats and marks a field to fix", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-setup`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  await page.goto("/setup");
  await expect(page.getByRole("heading", { name: "Company and formats" })).toBeVisible();
  // each option is labelled with a sample in its own format
  await expect(page.getByRole("radio", { name: "2025-11-22" })).toBeChecked();
  await expect(page.getByRole("radio", { name: "4,850.00" })).toBeChecked();
  await noAxeViolations(page);

  // a value the form doesn't offer comes back as the error state
  const retention = page.getByLabel("Keep records of people who leave for");
  await retention.evaluate((s: HTMLSelectElement) => (s.options[0].value = "601"));
  await retention.selectOption({ index: 0 });
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page.getByRole("alert")).toHaveText("1 thing to fix before you continue. Nothing else was lost.");
  await expect(retention).toHaveAttribute("aria-invalid", "true");
  await expect(retention).toHaveAccessibleDescription(/Choose how long to keep records/);
  await noAxeViolations(page);

  await page.reload();
  await page.getByLabel("Currency").selectOption("EUR");
  await page.getByRole("radio", { name: "22 Nov 2025" }).check();
  await page.getByRole("radio", { name: "4.850,00" }).check();
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Leave policy");
  await expect(page).toHaveURL("/setup?step=leave");

  await page.goto("/setup");
  await expect(page.getByLabel("Currency")).toHaveValue("EUR");
  await expect(page.getByRole("radio", { name: "22 Nov 2025" })).toBeChecked();
  await expect(page.getByRole("radio", { name: "4.850,00" })).toBeChecked();
});
