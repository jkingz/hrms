import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S5 imports the valid rows of a CSV and lists the rest", async ({ page, browser }, info) => {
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
  await expect(page.getByText("1 thing needs you.")).toBeVisible();
  // #104: chips per type with counts, import rows under Blocking, the count on the rail
  const chips = page.getByRole("group", { name: "Filter by type" });
  await expect(chips.getByRole("link")).toHaveText(["All 1", "Imports 1"]);
  await expect(chips.getByRole("link", { name: "All 1" })).toHaveAttribute("aria-current", "true");
  await expect(page.getByRole("heading", { name: "Blocking" })).toBeVisible();
  await expect(page.getByRole("link", { name: /^Inbox\s*, 1 need you$/ })).toBeVisible();
  // a chip is a plain link: it filters without JavaScript, and the filter hides the checklist
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/");
  await plain.getByRole("link", { name: "Imports 1" }).click();
  await expect(plain).toHaveURL(/\?type=imports/);
  await expect(plain.getByRole("link", { name: "Imports 1" })).toHaveAttribute("aria-current", "true");
  await expect(plain.getByRole("link", { name: /Setup checklist/ })).toHaveCount(0);
  await expect(plain.getByRole("region", { name: "Row 4 · Bad Row" })).toBeVisible();
  await noJs.close();
  const row = page.getByRole("region", { name: "Row 4 · Bad Row" });
  await expect(row.getByText("Not an email address")).toBeVisible();
  await noAxeViolations(page);
  // the setup checklist stays one click away
  await page.getByRole("link", { name: /Setup checklist/ }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up Brightwell ${id}`);
  await page.goBack();
  await expect(row.getByLabel("Work email")).toBeVisible();
  // a save that fails marks its item and keeps it
  await page.route(/fix_import_row/, (r) => r.fulfill({ status: 500, body: "down" }));
  await row.getByRole("button", { name: "Save and add" }).click();
  const item = page.getByRole("link", { name: /Import · people\.csv/ });
  await expect(item.getByText("Save failed")).toBeVisible();
  await noAxeViolations(page);
  await page.unroute(/fix_import_row/);
  await row.getByLabel("Work email").fill("still wrong");
  await row.getByRole("button", { name: "Save and add" }).click();
  await expect(page.getByRole("status")).toContainText("still has problems");
  await expect(row.getByLabel("Work email")).toHaveValue("still wrong");
  await row.getByLabel("Work email").fill(`bad-${id}@e2e.test`);
  await row.getByRole("button", { name: "Save and add" }).click();
  await expect(page.getByRole("status")).toContainText("Bad Row is added.");
  await noAxeViolations(page);
  await expect(page.getByRole("link", { name: "Inbox", exact: true })).toBeVisible();
  await page.getByRole("link", { name: "Open profile" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Bad Row");
  // nothing left to fix, so home is the setup checklist again
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up Brightwell ${id}`);
});
