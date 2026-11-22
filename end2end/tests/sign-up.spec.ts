import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

const noViolations = async (page: Page) =>
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);

async function fill(page: Page, email: string, password: string, company: string) {
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByLabel("Company name").fill(company);
  await page.getByRole("button", { name: "Create account" }).click();
}

test("signing up lands signed in, on a page naming the Company", async ({ page, context }, info) => {
  // every run makes a new Company, so the email must be new each time
  const id = `${Date.now()}-${info.project.name}`;
  const company = `Brightwell ${id}`;
  await page.goto("/sign-up");
  await noViolations(page);

  await fill(page, `jordan-${id}@e2e.test`, "harbour-lamp-41", company);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(company);
  await noViolations(page);

  const session = (await context.cookies()).find((c) => c.name === "__Host-session");
  expect(session).toMatchObject({ httpOnly: true, secure: true, sameSite: "Lax", path: "/" });
});

test("a short password is refused with a clear message", async ({ page }) => {
  await page.goto("/sign-up");
  await fill(page, "short@e2e.test", "too-short", "Brightwell");
  await expect(page.getByRole("alert")).toHaveText(/at least 12 characters/);
  await noViolations(page);
});
