import { test, expect, type Locator, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

const values = (inputs: Locator) => inputs.evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value));

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S4 step 2 saves Leave types, refuses a duplicate name and archives a removed one", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-leave`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // first time: three suggestions, nothing saved yet
  await page.goto("/setup?step=leave");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Leave policy");
  const names = page.getByRole("textbox", { name: "Leave type name" });
  await expect(names).toHaveCount(3);
  await expect(names.nth(0)).toHaveValue("Annual");
  await expect(page.getByLabel("Annual days a year")).toHaveValue("20");
  await noAxeViolations(page);

  // error: a second "annual" is refused and marked, nothing else is lost
  await page.getByRole("button", { name: "Add leave type" }).click();
  await names.nth(3).fill("annual");
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page.getByRole("alert")).toHaveText("1 thing to fix before you continue. Nothing else was lost.");
  await expect(names.nth(3)).toHaveAttribute("aria-invalid", "true");
  await expect(names.nth(3)).toHaveAccessibleDescription(/already called this/);
  await expect(names.nth(0)).toHaveValue("Annual");
  await noAxeViolations(page);

  // saved: the duplicate renamed, Sick removed before it was ever saved
  await names.nth(3).fill("Parental");
  await page.getByLabel("New leave type days a year").fill("10");
  await page.getByRole("button", { name: "Remove Sick" }).click();
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL("/setup?step=holidays");

  await page.goto("/setup?step=leave");
  await expect(names).toHaveCount(3);
  expect(await values(names)).toEqual(["Annual", "Parental", "Unpaid"]);
  await expect(page.getByLabel("Parental days a year")).toHaveValue("10");
  await expect(page.getByLabel("Unpaid is paid")).not.toBeChecked();

  // archiving a saved type takes it off the list
  await page.getByRole("button", { name: "Remove Parental" }).click();
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL("/setup?step=holidays");
  await page.goto("/setup?step=leave");
  await expect(names).toHaveCount(2);
  expect(await values(names)).toEqual(["Annual", "Unpaid"]);

  // the checklist counts Leave policy done
  await page.goto("/");
  await expect(page.getByRole("button", { name: /Leave policy/ })).toContainText("Done");
});
