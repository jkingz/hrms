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

  // #98: the bad row waits in the HR inbox, fixed inline; a still-wrong save keeps it there
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Inbox");
  await expect(page.getByText("1 row to fix from imports")).toBeVisible();
  const row = page.getByRole("region", { name: "Row 4 · Bad Row" });
  await expect(row.getByText("Not an email address")).toBeVisible();
  await noAxeViolations(page);
  // the setup checklist stays one click away
  await page.getByRole("link", { name: /Setup checklist/ }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up Brightwell ${id}`);
  await page.goBack();
  await expect(row.getByLabel("Work email")).toBeVisible();
  await row.getByLabel("Work email").fill("still wrong");
  await row.getByRole("button", { name: "Save and add" }).click();
  await expect(page.getByRole("status")).toContainText("still has problems");
  await expect(row.getByLabel("Work email")).toHaveValue("still wrong");
  await row.getByLabel("Work email").fill(`bad-${id}@e2e.test`);
  await row.getByRole("button", { name: "Save and add" }).click();
  await expect(page.getByRole("status")).toContainText("Bad Row is added.");
  await noAxeViolations(page);
  await page.getByRole("link", { name: "Open profile" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Bad Row");
  // nothing left to fix, so home is the setup checklist again
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up Brightwell ${id}`);
});
