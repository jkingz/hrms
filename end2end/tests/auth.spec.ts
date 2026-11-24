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
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up ${company}`);
  await noViolations(page);

  const session = (await context.cookies()).find((c) => c.name === "__Host-session");
  expect(session).toMatchObject({ httpOnly: true, secure: true, sameSite: "Lax", path: "/" });
});

test("once signed in, Back and the sign-in pages lead home, not to a form", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-back`;
  const company = `Backwell ${id}`;
  await page.goto("/sign-in");
  await page.getByRole("link", { name: "Create an account" }).click();
  await fill(page, `back-${id}@e2e.test`, "harbour-lamp-41", company);
  const home = page.getByRole("heading", { level: 1 });
  await expect(home).toHaveText(`Set up ${company}`);

  // Back walks over /sign-up, then /sign-in, each of which sends a signed-in User home
  for (let i = 0; i < 2; i++) {
    await page.goBack();
    await expect(page).toHaveURL("/");
    await expect(home).toHaveText(`Set up ${company}`);
  }
  // and a fresh load of either form page is redirected by the server
  for (const form of ["/sign-up", "/sign-in"]) {
    await page.goto(form);
    await expect(page).toHaveURL("/");
    await expect(page.getByLabel("Work email")).toHaveCount(0);
  }
});

test("a short password is refused with a clear message", async ({ page }) => {
  await page.goto("/sign-up");
  await fill(page, "short@e2e.test", "too-short", "Brightwell");
  await expect(page.getByRole("alert")).toHaveText(/at least 12 characters/);
  await noViolations(page);
});

test("sign up, sign out, then sign back in", async ({ page, context }, info) => {
  const id = `${Date.now()}-${info.project.name}-again`;
  const email = `jordan-${id}@e2e.test`;
  const company = `Brightwell ${id}`;
  await page.goto("/sign-up");
  await fill(page, email, "harbour-lamp-41", company);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up ${company}`);

  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign in");
  expect((await context.cookies()).find((c) => c.name === "__Host-session")).toBeUndefined();
  await noViolations(page);

  const signIn = async (e: string, p: string) => {
    await page.getByLabel("Work email").fill(e);
    await page.getByLabel("Password", { exact: true }).fill(p);
    await page.getByRole("button", { name: "Sign in" }).click();
  };
  // the same message as an unknown email (checked in server/src/db.rs)
  await signIn(email, "harbour-lamp-42");
  await expect(page.getByRole("alert")).toHaveText(/don't match/);
  await noViolations(page);

  await signIn(email, "harbour-lamp-41");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(`Set up ${company}`);
});

test.describe("while a form is sending", () => {
  // its own address, so its failed sign-in doesn't count against the rest of the suite's
  test.use({ extraHTTPHeaders: { "x-forwarded-for": `198.51.100.${1 + Math.floor(Math.random() * 254)}` } });

  for (const [form, idle, busy] of [
    ["/sign-in", "Sign in", "Signing in"],
    ["/sign-up", "Create account", "Creating your account"],
  ]) {
    test(`${form}: the button shows a loader and extra clicks send nothing`, async ({ page }) => {
      const api = form === "/sign-in" ? "/api/sign_in" : "/api/sign_up";
      let sent = 0;
      let answer = () => {};
      // hold the answer back, so the form stays sending while we click
      await page.route(`**${api}*`, async (route) => {
        sent++;
        await new Promise<void>((r) => (answer = r));
        await route.continue();
      });
      await page.goto(form);
      if (form === "/sign-up") {
        await page.getByLabel("First name").fill("Jordan");
        await page.getByLabel("Last name").fill("Lee");
        await page.getByLabel("Company name").fill("Brightwell");
      }
      await page.getByLabel("Work email").fill("spam@e2e.test");
      await page.getByLabel("Password", { exact: true }).fill("too-short");
      await page.getByRole("button", { name: idle }).click();

      const button = page.getByRole("button", { name: busy });
      await expect(button).toBeDisabled();
      await expect(button).toHaveAttribute("aria-busy", "true");
      await button.click({ force: true });
      await page.getByLabel("Password", { exact: true }).press("Enter");
      expect(sent).toBe(1);

      answer();
      await expect(page.getByRole("alert")).toBeVisible();
      await expect(page.getByRole("button", { name: idle })).toBeEnabled();
      expect(sent).toBe(1);
    });
  }
});

test.describe("login throttling", () => {
  // its own address, so these failures don't count against the rest of the suite's
  test.use({ extraHTTPHeaders: { "x-forwarded-for": `198.51.100.${1 + Math.floor(Math.random() * 254)}` } });

  test("after 5 wrong passwords, even the right one is refused for a while", async ({ page }, info) => {
    const id = `${Date.now()}-${info.project.name}-lockout`;
    const email = `jordan-${id}@e2e.test`;
    await page.goto("/sign-up");
    await fill(page, email, "harbour-lamp-41", `Brightwell ${id}`);
    await page.getByRole("button", { name: "Sign out" }).click();
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign in");

    // one attempt at a time: wait for each answer before the next
    const signIn = async (p: string) => {
      await page.getByLabel("Work email").fill(email);
      await page.getByLabel("Password", { exact: true }).fill(p);
      const [answer] = await Promise.all([
        page.waitForResponse((r) => r.url().includes("/api/sign_in")),
        page.getByRole("button", { name: "Sign in" }).click(),
      ]);
      return answer.ok();
    };
    for (let i = 0; i < 5; i++) expect(await signIn("harbour-lamp-42")).toBe(false);
    // the right password now reads exactly like a wrong one
    expect(await signIn("harbour-lamp-41")).toBe(false);
    await expect(page.getByRole("alert")).toHaveText(/don't match/);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign in");
    await noViolations(page);
  });
});
