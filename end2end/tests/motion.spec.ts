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
  let posts = 0;
  await page.route("**/api/save_company*", async (r) => {
    posts++;
    await new Promise((done) => setTimeout(done, 1500)); // slow enough to submit again
    await r.continue();
  });
  const save = page.locator("button.pri", { hasText: /^Sav/ }); // its label changes while pending
  await save.click({ noWaitAfter: true });
  await expect(save).toBeDisabled();
  await expect(page.locator(".progress.on")).toHaveCount(1);
  await page.getByLabel("Company name").evaluate((el) => (el as HTMLInputElement).form!.requestSubmit());
  await expect(save).toBeEnabled();
  await expect(page.locator(".progress.on")).toHaveCount(0);
  expect(posts).toBe(1);
});
