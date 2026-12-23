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
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail).toBeVisible();
  await rail.evaluate((node) => node.setAttribute("data-original-rail", ""));

  // The same rail stays mounted as the Settings page opens.
  await rail.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Settings");
  await expect(rail).toHaveAttribute("data-original-rail", "");
  const sections = page.getByRole("navigation", { name: "Settings" });
  await expect(sections.getByRole("link", { name: "Company and formats" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("heading", { level: 2 }).first()).toHaveText("Company and formats");
  await noAxeViolations(page);

  await page.getByLabel("Currency").selectOption("GBP");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page).toHaveURL("/settings?section=company&state=saved");
  await expect(page.getByRole("status")).toHaveText("Saved");
  await expect(page.getByLabel("Currency")).toHaveValue("GBP");
  await noAxeViolations(page);

  // a repeat save stays on the same URL and still shows what was stored (the name trimmed)
  await page.getByLabel("Company name").fill(`  Brightwell ${id}  `);
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByLabel("Company name")).toHaveValue(`Brightwell ${id}`);
  await expect(page.getByRole("status")).toHaveText("Saved");

  // Leave policy: Settings shows what is active, with no setup suggestions; saving twice in a row
  // doesn't add the same type again
  await sections.getByRole("link", { name: "Leave policy" }).click();
  await expect(page.getByRole("heading", { level: 2 })).toHaveText("Leave policy");
  await expect(page.getByRole("status")).toHaveText("");
  await expect(page.getByRole("textbox", { name: "Leave type name" })).toHaveCount(0);
  await page.getByRole("button", { name: "Add leave type" }).click();
  await page.getByRole("textbox", { name: "Leave type name" }).fill("Parental");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page).toHaveURL("/settings?section=leave&state=saved");
  await expect(page.getByLabel("Parental is paid")).toBeVisible();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole("textbox", { name: "Leave type name" })).toHaveCount(1);

  // archiving every type leaves an empty list, not setup's suggestions
  await page.getByRole("button", { name: "Remove Parental" }).click();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await expect(page.getByRole("textbox", { name: "Leave type name" })).toHaveCount(0);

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

  // a repeat save on the same URL refreshes the form, so the next save isn't seen as stale
  await page.getByRole("button", { name: "Add a holiday" }).click();
  await page.getByRole("textbox", { name: "Date" }).nth(1).fill(`${new Date().getFullYear()}-12-26`);
  await page.getByRole("textbox", { name: "Name" }).nth(1).fill("Boxing Day");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("textbox", { name: "Name" }).nth(1)).toHaveValue("Boxing Day");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");
  await expect(page.getByRole("alert")).toHaveCount(0);

  // a tab opened before another tab's save can't drop the Holiday that tab added; reloaded first
  // so the refetch after the save above can't land after that tab's save and dodge the conflict
  await page.reload();
  const other = await page.context().newPage();
  await other.goto("/settings?section=holidays");
  await other.getByRole("button", { name: "Add a holiday" }).click();
  await other.getByRole("textbox", { name: "Date" }).nth(2).fill(`${new Date().getFullYear() + 1}-01-01`);
  await other.getByRole("textbox", { name: "Name" }).nth(2).fill("New Year");
  await other.getByRole("button", { name: "Save", exact: true }).click();
  await expect(other.getByRole("status")).toHaveText("Saved");
  await page.getByRole("textbox", { name: "Name" }).first().fill("Christmas");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText("changed since you opened this page");
  await page.reload();
  await expect(page.getByRole("textbox", { name: "Name" })).toHaveCount(3);
});
