import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S19 Settings saves each section on its own and shows it saved", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-settings`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // reached from the rail; opens on Company and formats
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Settings");
  const sections = page.getByRole("navigation", { name: "Settings" });
  await expect(sections.getByRole("link", { name: "Company and formats" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Company and formats");
  await noAxeViolations(page);

  await page.getByLabel("Currency").selectOption("GBP");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page).toHaveURL("/settings?section=company&state=saved");
  await expect(page.getByRole("status")).toHaveText("Saved");
  await expect(page.getByLabel("Currency")).toHaveValue("GBP");
  await noAxeViolations(page);

  // Leave policy: saving twice in a row doesn't add the same type again
  await sections.getByRole("link", { name: "Leave policy" }).click();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Leave policy");
  await expect(page.getByRole("status")).toHaveText("");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page).toHaveURL("/settings?section=leave&state=saved");
  await expect(page.getByRole("status")).toHaveText("Saved");
  await page.getByRole("button", { name: "Add leave type" }).click();
  await page.getByRole("textbox", { name: "Leave type name" }).nth(3).fill("Parental");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByLabel("Parental is paid")).toBeVisible();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole("textbox", { name: "Leave type name" })).toHaveCount(4);

  // Holidays: an error clears the saved state
  await sections.getByRole("link", { name: "Holidays" }).click();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Holidays");
  await page.getByRole("button", { name: "Add a holiday" }).click();
  await page.getByRole("textbox", { name: "Date" }).fill("not a date");
  await page.getByRole("textbox", { name: "Name" }).fill("Christmas Day");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("alert")).toHaveText("1 thing to fix before you continue. Nothing else was lost.");
  await page.getByRole("textbox", { name: "Date" }).fill(`${new Date().getFullYear()}-12-25`);
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page).toHaveURL("/settings?section=holidays&state=saved");
  await expect(page.getByRole("status")).toHaveText("Saved");
  await noAxeViolations(page);
});
