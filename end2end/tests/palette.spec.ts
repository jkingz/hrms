// The command palette, keyboard shortcuts and "last updated by" stamps (#128, design-system §6).
import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test.beforeEach(({}, info) => {
  test.skip(info.project.name !== "desktop", "keyboard shortcuts are for a keyboard; the palette's buttons hide on a phone");
});

test("the palette finds people and pages, and the shortcuts open it, the list and Edit", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-palette`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  // just added: nothing has been updated yet
  await expect(page.getByRole("region", { name: "Job" })).not.toContainText("Updated");

  await page.goto("/");
  await page.getByRole("navigation", { name: "Main" }).waitFor();
  await page.keyboard.press("ControlOrMeta+k");
  const palette = page.getByRole("dialog", { name: "Find a person or page" });
  const find = palette.getByRole("combobox", { name: "Find a person or page" });
  await expect(find).toBeFocused();
  await expect(palette.getByRole("option", { name: /Settings/ })).toBeVisible();
  await noAxeViolations(page);
  await find.fill("RUTH");
  await expect(palette.getByRole("option")).toHaveText(["Ruth AlvarezPerson"]);
  await find.press("Enter");
  await expect(page).toHaveURL(/\/people\/[0-9a-f-]{36}$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  await expect(palette).toBeHidden();

  // the arrow keys move the choice; a miss says so
  await page.keyboard.press("/");
  await find.fill("e");
  await find.press("ArrowDown");
  await expect(palette.getByRole("option").nth(1)).toHaveAttribute("aria-selected", "true");
  await find.fill("zzz");
  await expect(palette).toContainText('Nothing matches "zzz".');
  await page.keyboard.press("Escape");
  await expect(palette).toBeHidden();

  await page.keyboard.press("?");
  const keys = page.getByRole("dialog", { name: "Keyboard shortcuts" });
  await expect(keys).toBeVisible();
  await noAxeViolations(page);
  await page.keyboard.press("Escape");
  await expect(keys).toBeHidden();

  // E opens the first section's edit; typing an E in a field doesn't
  await page.keyboard.press("e");
  await expect(page).toHaveURL(/\?edit=job$/);
  await page.getByLabel("Job title").fill("Engineer");
  await expect(page).toHaveURL(/\?edit=job$/);
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page).toHaveURL(/\?saved=job$/);
  await expect(page.getByRole("region", { name: "Job" })).toContainText(/Updated \S+( \S+)? by Jordan Lee/);
});
