import { test, expect, type Page } from "@playwright/test";

// #125: the unsaved-changes guard and the session-timeout warning (app/src/session.rs).
async function signUp(page: Page, tag: string) {
  const email = `jordan-${tag}@e2e.test`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${tag}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  return email;
}

test("leaving a form with unsaved changes asks first", async ({ page }, info) => {
  test.skip(info.project.name !== "desktop", "the rail link is the desktop way out");
  await signUp(page, `${Date.now()}-guard`);
  await page.goto("/settings");
  await page.locator("html[data-hydrated]").waitFor({ state: "attached" }); // the guard is the app's
  await page.getByLabel("Company name").fill("Changed but not saved");

  const asked: string[] = [];
  page.once("dialog", (d) => {
    asked.push(d.message());
    return d.dismiss();
  });
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "People" }).click();
  expect(asked).toEqual(["You have changes that aren't saved. Leave this page?"]);
  await expect(page).toHaveURL(/\/settings/);

  page.once("dialog", (d) => d.accept());
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "People" }).click();
  await expect(page).toHaveURL("/people");
});

test("two minutes before the session ends a dialog offers Stay signed in", async ({ page }) => {
  await signUp(page, `${Date.now()}-warn`);
  await page.route("**/api/session/left", (r) => r.fulfill({ json: { seconds: 90 } }));
  let kept = 0;
  await page.route("**/api/session/keep", (r) => {
    kept++;
    return r.fulfill({ json: true });
  });
  await page.goto("/settings");
  const dialog = page.getByRole("dialog", { name: "Still there?" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("You'll be signed out in 1:");

  await page.route("**/api/session/left", (r) => r.fulfill({ json: { seconds: 28800 } }));
  await dialog.getByRole("button", { name: "Stay signed in" }).click();
  await expect(dialog).toBeHidden();
  expect(kept).toBe(1);
});

test("when the session ends the person is sent to sign in and their draft comes back", async ({ page }) => {
  const email = await signUp(page, `${Date.now()}-expiry`);
  await page.clock.install();
  await page.goto("/settings");
  await page.locator("html[data-hydrated]").waitFor({ state: "attached" }); // the guard is the app's
  await page.getByLabel("Company name").fill("Draft Co");

  await page.route("**/api/session/left", (r) => r.fulfill({ json: { seconds: 0 } }));
  await page.context().clearCookies(); // as an expired session leaves it, or /sign-in sends a signed-in User home
  await page.clock.runFor(31_000);
  await expect(page).toHaveURL("/sign-in");

  await page.getByLabel("Work email").fill(email);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.unroute("**/api/session/left");
  await page.goto("/settings");
  await expect(page.getByLabel("Company name")).toHaveValue("Draft Co");
});
