import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { execFileSync } from "node:child_process";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("#116: HR downloads an archived Employee's data from S9", async ({ page, browser }, info) => {
  // archiving arrives with offboarding (M7), so the archived Employee goes in with SQL
  test.skip(!process.env.DATABASE_URL, "needs DATABASE_URL, a superuser, to add an archived Employee");
  const id = `${Date.now()}-${info.project.name}-arch`;
  const hr = `jordan-${id}@e2e.test`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(hr);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  const [ruth, sam] = execFileSync("psql", [process.env.DATABASE_URL!, "-v", "ON_ERROR_STOP=1", "-Atqc", `
    with j as (select company_id from app_user where email = '${hr}')
    insert into employee (company_id, first_name, last_name, work_email, start_date, end_date)
    select company_id, n, 'Okafor', lower(n) || '-${id}@e2e.test', current_date - 400,
           case when n = 'Ruth' then current_date - 30 end
    from j, unnest('{Ruth,Sam}'::text[]) n order by n returning id`]).toString().trim().split("\n");

  await page.goto(`/people/${ruth}`);
  const link = page.getByRole("link", { name: "Download their data" });
  await expect(link).toBeVisible();
  await noAxeViolations(page);
  const zip = await page.request.get(await link.getAttribute("href") as string);
  expect(zip.status()).toBe(200);
  expect(zip.headers()["cache-control"]).toBe("no-store");
  const body = await zip.body();
  expect(body.subarray(0, 2).toString()).toBe("PK");
  for (const f of ["record.json", "history.json", "leave.json", "requests.json"]) expect(body.includes(f)).toBe(true);
  expect(body.includes(`ruth-${id}@e2e.test`)).toBe(true);

  // still employed: no link, and the URL refuses
  await page.goto(`/people/${sam}`);
  await expect(page.getByRole("heading", { level: 1, name: "Sam Okafor" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Download their data" })).toHaveCount(0);
  expect((await page.request.get(`/people/${sam}/data.zip`, { failOnStatusCode: false })).status()).toBe(404);
  // signed out: refused
  expect((await (await browser.newContext()).request.get(`/people/${ruth}/data.zip`, { failOnStatusCode: false })).status()).toBe(404);

  // the download is in the Access log
  await page.goto("/settings?section=access_log");
  await expect(page.getByText("Ruth Okafor: Data download").first()).toBeVisible();

  // the download is a plain link in the server's HTML, so it needs no JavaScript
  // shortcut: S9 streams out of order, so without JavaScript the page itself stays blank; render it in order (M9)
  const html = await (await page.request.get(`/people/${ruth}`)).text();
  expect(html).toContain(`href="/people/${ruth}/data.zip"`);
});
