import { test, expect, type Locator, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

const values = (inputs: Locator) => inputs.evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value));

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S4 step 3 reads Holidays in the Company's date format and refuses a second one on a day", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-holidays`;
  const year = new Date().getFullYear();
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  await page.goto("/setup");
  await page.getByRole("radio", { name: "22 Nov 2025" }).check();
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Leave policy");

  await page.goto("/setup?step=holidays");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Holidays");
  await expect(page.getByText("Dates are read in the format you chose: 22 Nov 2025.")).toBeVisible();
  const days = page.getByRole("textbox", { name: "Date" });
  const names = page.getByRole("textbox", { name: "Name" });
  await expect(days).toHaveCount(0);
  await noAxeViolations(page);

  // error: a second Holiday on the same day is refused and names the first
  await page.getByRole("button", { name: "Add a holiday" }).click();
  await days.nth(0).fill(`25 Dec ${year}`);
  await names.nth(0).fill("Christmas Day");
  await page.getByRole("button", { name: "Add a holiday" }).click();
  await days.nth(1).fill(`25 dec ${year}`);
  await names.nth(1).fill("Boxing Day");
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page.getByRole("alert")).toHaveText("1 thing to fix before you continue. Nothing else was lost.");
  await expect(days.nth(1)).toHaveAttribute("aria-invalid", "true");
  await expect(days.nth(1)).toHaveAccessibleDescription("Also on the list as Christmas Day");
  await expect(names.nth(0)).toHaveValue("Christmas Day");
  await noAxeViolations(page);

  await days.nth(1).fill(`26 Dec ${year}`);
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL("/setup?step=import");

  await page.goto("/setup?step=holidays");
  await expect(days).toHaveCount(2);
  expect(await values(days)).toEqual([`25 Dec ${year}`, `26 Dec ${year}`]);

  // removing one takes it off the list
  await page.getByRole("button", { name: "Remove Boxing Day" }).click();
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL("/setup?step=import");
  await page.goto("/setup?step=holidays");
  await expect(names).toHaveCount(1);
  expect(await values(names)).toEqual(["Christmas Day"]);

  // the checklist counts Holidays done
  await page.goto("/");
  await expect(page.getByRole("button", { name: /holidays/i })).toContainText("Done");
});
