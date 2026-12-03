import { test, expect } from "@playwright/test";

// #121: reduced motion turns every animation off, and a submit can't fire twice.
test("reduced motion turns the skeleton shimmer off", async ({ page }) => {
  await page.goto("/sign-in");
  const shimmer = () =>
    page.evaluate(() => {
      const el = document.createElement("span");
      el.className = "sk";
      document.body.append(el);
      const name = getComputedStyle(el).animationName;
      el.remove();
      return name;
    });
  await page.emulateMedia({ reducedMotion: "no-preference" });
  expect(await shimmer()).not.toBe("none");
  await page.emulateMedia({ reducedMotion: "reduce" });
  expect(await shimmer()).toBe("none");
});

test("a submit button is pending and a second submit is not sent", async ({ page }, info) => {
  const tag = `${Date.now()}-${info.project.name}-motion`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${tag}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${tag}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  await page.goto("/settings");
  await page.locator("html[data-hydrated]").waitFor({ state: "attached" }); // pending is the app's, so wait for it
  let posts = 0;
  await page.route("**/api/save_company*", async (r) => {
    posts++;
    await new Promise((done) => setTimeout(done, 1500)); // slow enough to submit again
    await r.continue();
  });
  const save = page.locator("button.pri", { hasText: /^Sav/ }); // its label changes while pending
  await save.click({ noWaitAfter: true });
  await expect(save).toBeDisabled();
  await page.getByLabel("Company name").press("Enter"); // a disabled default button blocks Enter
  await expect(save).toBeEnabled();
  expect(posts).toBe(1);

  // a client-side navigation shows the top bar until the new page's data is in
  await page.route("**/api/**", async (r) => {
    await new Promise((done) => setTimeout(done, 1000));
    await r.continue();
  });
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "People" }).click();
  await expect(page.locator(".progress.on")).toHaveCount(1);
  await expect(page).toHaveURL(/\/people$/);
  await expect(page.locator(".progress.on")).toHaveCount(0);
});
