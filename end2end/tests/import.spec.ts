import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S5 imports the valid rows of a CSV and lists the rest", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-import`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // empty state, then a file that isn't a CSV is refused with nothing imported
  await page.goto("/people/import");
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Upload your staff spreadsheet");
  await noAxeViolations(page);
  await page.getByLabel("CSV file").setInputFiles({ name: "a.csv", mimeType: "text/csv", buffer: Buffer.from([0x50, 0x4b, 0x03, 0x04, 0, 0]) });
  await page.getByRole("button", { name: "Upload" }).click();
  await expect(page.getByRole("alert")).toContainText("isn't a CSV file");
  await noAxeViolations(page);

  const csv = [
    "First name,Last name,Email,Start date,Type,Pay",
    `Ruth,Alvarez,ruth-${id}@e2e.test,2026-01-05,Full-time,"3,900.00"`,
    `Sam,Lee,sam-${id}@e2e.test,2026-02-01,Contractor,`,
    "Bad,Row,not-an-email,2026-01-01,Full-time,",
  ].join("\n");
  await page.getByLabel("CSV file").setInputFiles({ name: "people.csv", mimeType: "text/csv", buffer: Buffer.from(csv) });
  await page.getByRole("button", { name: "Upload" }).click();
  await expect(page.getByText("6 columns found. 6 matched for you.")).toBeVisible();
  await noAxeViolations(page);

  await page.getByRole("button", { name: "Continue to review" }).click();
  await expect(page.getByText("Not an email address")).toBeVisible();
  await expect(page.getByRole("button", { name: "Import 2 people" })).toBeVisible();
  await noAxeViolations(page);

  await page.getByRole("button", { name: "Import 2 people" }).click();
  await expect(page.getByRole("status")).toContainText("2 people imported");
  await noAxeViolations(page);
  await page.getByRole("link", { name: "Open People" }).click();
  await expect(page.getByText("Ruth Alvarez")).toBeVisible();
});
