import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S3 works out each step's status from the data and skipping leaves a step open", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-checklist`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();

  // first time: everything open, the first step is next
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up Brightwell ${id}`);
  await expect(page.getByText("0 of 5 done · about 25 minutes left")).toBeVisible();
  await expect(page.getByRole("progressbar", { name: "Setup progress" })).toHaveAttribute("aria-valuenow", "0");
  await expect(page.getByRole("heading", { level: 2, name: "Company and formats" })).toBeVisible();
  await noAxeViolations(page);

  // skipping moves on but the step stays open
  await page.getByRole("button", { name: "Skip for now" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Leave policy" })).toBeVisible();
  await expect(page.getByRole("button", { name: /Company and formats/ })).toContainText("Next · about 2 min");
  await page.reload();
  await expect(page.getByText("0 of 5 done")).toBeVisible();

  // partial: saving the Company step marks it done, whoever saved it is shown
  await page.getByRole("link", { name: "Set company and formats" }).click();
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Leave policy");
  await page.goto("/");
  await expect(page.getByText("1 of 5 done · about 23 minutes left")).toBeVisible();
  await expect(page.getByRole("button", { name: /Company and formats/ })).toContainText("Done");
  await expect(page.getByRole("button", { name: /Leave policy/ })).toContainText("Next · about 5 min");
  await expect(page.getByRole("button", { name: /Import people/ })).toContainText("About 10 min");
  await expect(page.getByRole("button", { name: /Invite your team/ })).toContainText("About 5 min");
  await page.getByRole("button", { name: /Company and formats/ }).click();
  await expect(page.getByText(/^Done\. USD · dates like 2025-11-22/)).toBeVisible();
  await expect(page.getByText(/^You, \d{4}-\d{2}-\d{2}$/)).toBeVisible();
  await expect(page.getByRole("link", { name: "Change company and formats" })).toBeVisible();
  await noAxeViolations(page);

  // all done: leave policy and holidays saved, someone added (Import people) and invited
  await page.goto("/setup?step=leave");
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL("/setup?step=holidays");
  await page.getByRole("button", { name: "Add a holiday" }).click();
  await page.getByRole("textbox", { name: "Date" }).fill(`${new Date().getFullYear()}-12-25`);
  await page.getByRole("textbox", { name: "Name" }).fill("Christmas Day");
  await page.getByRole("button", { name: "Save & continue" }).click();
  await expect(page).toHaveURL("/setup?step=import");
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ana");
  await page.getByLabel("Last name").fill("Diaz");
  await page.getByLabel("Work email").fill(`ana-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ana Diaz");
  await page.goto("/");
  await expect(page.getByText("4 of 5 done")).toBeVisible();
  await expect(page.getByRole("button", { name: /Import people/ })).toContainText("Done");
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Sam");
  await page.getByLabel("Last name").fill("Okafor");
  await page.getByLabel("Work email").fill(`sam-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save & invite" }).click();
  await expect(page.getByRole("region", { name: "Sam Okafor is saved and invited" })).toBeVisible();

  // S7 empty state takes over once setup is done
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("You're up to date");
  await expect(page.getByText("Nothing needs you right now.")).toBeVisible();
  await expect(page.getByRole("list", { name: "Coming up" })).toContainText("Payroll export · ");
  await expect(page.getByRole("link", { name: /Setup checklist/ })).toHaveCount(0);
  await noAxeViolations(page);
});
