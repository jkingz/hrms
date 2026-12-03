import { test, expect, type Page } from "@playwright/test";

// #122: every page shows its skeleton while loading, an error with Retry when its data fails,
// and its content or empty state once loaded. The browser fetches a page's data only on a
// client-side move, so the error is tested that way. A move to another page keeps the old one
// up (under the top progress bar) until the new one is ready, so a page's skeleton is checked in
// the HTML the server streams first; a Settings section's shows in the browser too. The pages
// rendered in order (/, /me and its edits) arrive complete, with no skeleton to show.

async function signUp(page: Page, tag: string) {
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${tag}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${tag}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
  await page.locator("html[data-hydrated]").waitFor({ state: "attached" });
}

/** Signs up a Company, adds Ruth as an Employee and signs in as her. */
async function asEmployee(page: Page, tag: string) {
  await signUp(page, tag);
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${tag}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save & invite" }).click();
  const link = await page
    .getByRole("region", { name: "Ruth Alvarez is saved and invited" })
    .getByLabel("Ruth Alvarez", { exact: true })
    .inputValue();
  await page.context().clearCookies();
  await page.goto(link);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByRole("button", { name: "Set password & continue" }).click();
  await expect(page.getByRole("link", { name: "Complete your profile" })).toBeVisible();
  await page.locator("html[data-hydrated]").waitFor({ state: "attached" });
}

/** A client-side move: the router handles a click on any same-origin link. */
async function go(page: Page, href: string) {
  await page.evaluate((h) => {
    const a = document.createElement("a");
    a.href = h;
    document.body.append(a);
    a.click();
    a.remove();
  }, href);
}

/** Skeleton, then the error with Retry while `fn` fails, then `ready` once it answers. */
async function states(page: Page, href: string, fn: string, ready: string, inOrder = false) {
  const html = await (await page.request.get(href)).text();
  // an HR-only page waits for the signed-in check (blocking, so a 403 can be sent), by which time
  // its data may be in too: then the first HTML is the content, not the skeleton
  if (inOrder || (HR_ONLY.has(href.split("?")[0]) && !html.includes('aria-busy="true"')))
    expect(html).toContain(ready);
  else expect(html).toContain('aria-busy="true"');
  // server function addresses end in a hash, so match the name and digits only
  const call = new RegExp(`/api/${fn}\\d+$`);
  await page.route(call, async (r) => {
    await new Promise((done) => setTimeout(done, 1000));
    await r.fulfill({ status: 500, body: "" });
  });
  await go(page, href);
  if (href.includes("?section=")) await expect(page.locator('[aria-busy="true"]').first()).toBeVisible();
  const retry = page.getByRole("button", { name: "Retry" });
  await expect(retry).toBeVisible();
  await expect(page.getByText(/Nothing you saved is affected/).first()).toBeVisible();

  await page.unroute(call);
  await retry.click();
  await expect(retry).toHaveCount(0);
  await expect(page.getByText(ready).first()).toBeVisible();
}

// (address, server function it loads, what shows once loaded: the empty state where it has one;
// the forms have none)
const HR_ONLY = new Set([
  "/people/new",
  "/people/import",
  "/people/invite",
  "/setup",
  "/settings",
  // S12 for a request that isn't there: HR gets its not-found state
  "/inbox/requests/00000000-0000-0000-0000-000000000000",
]);

const HR_PAGES: [string, string, string][] = [
  ["/people", "people", "Jordan Lee"],
  ["/people/new", "new_employee_form", "Work email"],
  ["/people/invite", "invite_team_list", "Everyone's invited"],
  ["/setup", "company_settings", "Company name"],
  ["/settings", "company_settings", "Company name"],
  ["/settings?section=leave", "leave_policy", "Add leave type"],
  ["/settings?section=holidays", "company_holidays", "Holidays"],
  ["/settings?section=departments", "company_list", "No departments yet"],
  ["/settings?section=document_kinds", "company_list", "No document kinds yet"],
  ["/settings?section=history", "company_history", "No changes yet"],
  ["/settings?section=access_log", "access_log", "Nothing revealed yet"],
];

for (const [href, fn, ready] of HR_PAGES) {
  test(`${href} shows its skeleton, then an error with Retry, then its content`, async ({ page }, info) => {
    await signUp(page, `${Date.now()}-${info.project.name}-states-${fn}`);
    await states(page, href, fn, ready);
  });
}

test("HR's home and an Employee's profile show their loading and error states", async ({ page }, info) => {
  await signUp(page, `${Date.now()}-${info.project.name}-states-home`);
  await go(page, "/people");
  const profile = await page.getByRole("link", { name: "Jordan Lee" }).getAttribute("href");
  await states(page, "/", "setup_status", "Company and formats", true);
  await states(page, profile!, "employee_profile", "Jordan Lee");
});

test("People's empty state names the next step", async ({ page }, info) => {
  await signUp(page, `${Date.now()}-${info.project.name}-states-empty`);
  await go(page, "/people");
  await page.getByRole("button", { name: /^Upcoming/ }).click();
  await expect(page.getByText("No one is about to start")).toBeVisible();
});

test("an Employee's pages show their loading and error states", async ({ page }, info) => {
  await asEmployee(page, `${Date.now()}-${info.project.name}-states-employee`);
  await states(page, "/me", "my_profile", "Bank and ID", true);
  await states(page, "/me/edit/phone", "my_profile", "Save change", true);
  await states(page, "/", "my_home", "Complete your profile", true);
});

test("an HR-only page opened by someone else is the 403", async ({ page }, info) => {
  await signUp(page, `${Date.now()}-${info.project.name}-states-403`);
  // the signed-in User as an Employee, as the server would answer for one
  await page.route(/\/api\/signed_in\d+$/, async (r) => {
    const real = await r.fetch();
    const [name] = await real.json();
    await r.fulfill({ json: [name, false, false] });
  });
  await go(page, "/settings");
  await expect(page.getByRole("heading", { name: "This page is for HR admins" })).toBeVisible();
});

test("the server answers 403 for an HR-only page and 200 for HR", async ({ page }, info) => {
  await signUp(page, `${Date.now()}-${info.project.name}-states-403-hr`);
  for (const href of HR_ONLY) expect((await page.request.get(href)).status(), href).toBe(200);
  await page.context().clearCookies();
  await asEmployee(page, `${Date.now()}-${info.project.name}-states-403-employee`);
  for (const href of HR_ONLY) {
    const res = await page.request.get(href);
    expect(res.status(), href).toBe(403);
    expect(await res.text()).toContain("This page is for HR admins");
  }
});

test("the offline banner shows while the connection is down", async ({ page, context }) => {
  await page.goto("/sign-in");
  await page.locator("html[data-hydrated]").waitFor({ state: "attached" });
  const banner = page.getByText("You're offline");
  await context.setOffline(true);
  await expect(banner).toBeVisible();
  await context.setOffline(false);
  await expect(banner).toHaveCount(0);
});

test("a failed submit keeps what was typed", async ({ page }, info) => {
  await signUp(page, `${Date.now()}-${info.project.name}-states-keep`);
  await go(page, "/settings");
  const name = page.getByLabel("Company name");
  await name.fill("Kept after a failure");
  await page.route(/\/api\/save_company\d+$/, (r) => r.fulfill({ status: 500, body: "" }));
  await page.getByRole("button", { name: /^Save/ }).click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(name).toHaveValue("Kept after a failure");
});
