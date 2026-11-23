import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S19 Departments and Document kinds add, refuse a duplicate and archive", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-lists`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  const save = page.getByRole("button", { name: "Save", exact: true });

  // Departments: the empty state says what they're for; add, refuse a duplicate, rename, archive
  await page.goto("/settings?section=departments");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Departments");
  await expect(page.getByText("No departments yet.")).toBeVisible();
  await noAxeViolations(page);
  const names = page.getByRole("textbox", { name: "Department name" });
  await page.getByRole("button", { name: "Add a department" }).click();
  await names.nth(0).fill("Sales");
  await page.getByRole("button", { name: "Add a department" }).click();
  await names.nth(1).fill("sales");
  await save.click();
  await expect(page.getByRole("alert")).toHaveText("1 thing to fix before you continue. Nothing else was lost.");
  await expect(names.nth(1)).toHaveAccessibleDescription(/Another department is already called this/);
  await noAxeViolations(page);
  await names.nth(1).fill("Ops");
  await save.click();
  await expect(page).toHaveURL("/settings?section=departments&state=saved");
  await expect(page.getByRole("status")).toHaveText("Saved");
  await names.nth(0).fill("Operations");
  await page.getByRole("button", { name: "Remove Sales" }).click();
  await save.click();
  // "Saved" is already showing from the last save, so wait for the refetched list instead
  await expect(page.getByRole("button", { name: "Remove Operations" })).toBeVisible();
  await page.reload();
  await expect(names).toHaveCount(1);
  await expect(names).toHaveValue("Operations");

  // Document kinds: new ones start sensitive; a saved one is shown, not edited
  await page.getByRole("navigation", { name: "Settings" }).getByRole("link", { name: "Document kinds" }).click();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Document kinds");
  await expect(page.getByText("No document kinds yet.")).toBeVisible();
  await page.getByRole("button", { name: "Add a document kind" }).click();
  await page.getByRole("textbox", { name: "Document kind name" }).fill("Contract");
  await expect(page.getByLabel("new document kind is sensitive")).toBeChecked();
  await page.getByRole("button", { name: "Add a document kind" }).click();
  await page.getByRole("textbox", { name: "Document kind name" }).nth(1).fill("Payslip");
  await page.getByLabel("new document kind is sensitive").nth(1).uncheck();
  await save.click();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await expect(page.getByRole("textbox", { name: "Document kind name" })).toHaveCount(0);
  await expect(page.getByRole("row", { name: /Contract/ })).toContainText("Sensitive");
  await expect(page.getByRole("row", { name: /Payslip/ })).toContainText("Not sensitive");
  await noAxeViolations(page);
  await page.getByRole("button", { name: "Remove Payslip" }).click();
  // "Saved" is already showing, and the removed row is hidden either way, so wait for the save
  await Promise.all([page.waitForResponse((r) => r.request().method() === "POST"), save.click()]);
  await page.reload();
  await expect(page.getByRole("row", { name: /Payslip/ })).toHaveCount(0);
  await expect(page.getByRole("row", { name: /Contract/ })).toBeVisible();
});
