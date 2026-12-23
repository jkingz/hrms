import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function fine(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
}

test("S19: HR closes the Company's account after typing its name", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-close`;
  const email = `jordan-${id}@e2e.test`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  // a second browser with the same session, to see it end too
  const other = await browser.newContext({ ...info.project.use, storageState: await page.context().storageState() });

  await page.goto("/settings");
  await expect(page.getByRole("heading", { name: "Close this account" })).toBeVisible();
  // the deletion date is shown: 30 days on, in the browser's time zone at sign-up
  const day = await page.evaluate(() => {
    const d = new Date();
    d.setDate(d.getDate() + 30);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  });
  await expect(page.getByText(`On ${day}, every record`)).toBeVisible();
  await fine(page);

  // the wrong name closes nothing
  const confirm = page.getByRole("textbox", { name: "To confirm, type" });
  await confirm.fill("Brightwell");
  await page.getByRole("button", { name: "Close account" }).click();
  await expect(page.getByRole("alert")).toHaveText("That doesn't match. Type the name exactly as it's shown.");
  await fine(page);

  await confirm.fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Close account" }).click();
  await expect(page).toHaveURL("/sign-in?state=closed");
  await expect(page.getByRole("status")).toContainText("account is closed");
  await fine(page);

  // no one gets back in: not the other browser, not with the right password
  const stale = await other.newPage();
  await stale.goto("/settings");
  await expect(stale.getByRole("link", { name: "Sign in to set up your company" })).toBeVisible();
  await other.close();
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(page).toHaveURL(/sign-in/);
});
