import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("E3: edits collect in the changes tray, go to HR as one request and show as With HR", async ({ page, browser }, info) => {
  const id = `${Date.now()}-${info.project.name}-tray`;
  const ruth = `ruth-${id}@e2e.test`;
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
  await page.getByLabel("Work email").fill(ruth);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  const login = page.getByRole("region", { name: "Login" });
  await login.getByRole("button", { name: "Invite" }).click();
  const link = await login.getByLabel("One-time link").inputValue();

  const ctx = await browser.newContext(info.project.use);
  const phone = await ctx.newPage();
  await phone.goto(link);
  await phone.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await phone.getByRole("button", { name: "Set password & continue" }).click();
  await phone.getByRole("link", { name: "Complete your profile" }).click();
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText("My profile");
  await expect(phone.getByRole("region", { name: "Changes to send" })).toHaveCount(0);

  // a saved edit is "Changed, not sent yet" and counted in the tray
  await phone.getByRole("link", { name: /^Mobile phone/ }).click();
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText("Mobile phone");
  await noAxeViolations(phone);
  await phone.getByLabel("Mobile phone").fill("+1 415 555 0247");
  await phone.getByRole("button", { name: "Save change" }).click();
  await expect(phone.getByRole("heading", { level: 1 })).toHaveText("My profile");
  const tray = phone.getByRole("region", { name: "Changes to send" });
  await expect(tray).toContainText("1 change to send");
  await phone.getByRole("link", { name: /^Home address/ }).click();
  await phone.getByLabel("Home address").fill("1 High Street");
  await phone.getByRole("button", { name: "Save change" }).click();
  await expect(tray).toContainText("2 changes to send");
  await expect(tray).toContainText("Home address · Mobile phone");
  await expect(phone.getByRole("link", { name: /^Mobile phone/ })).toContainText("Changed, not sent yet");

  // editing a field already in the tray updates it
  await phone.getByRole("link", { name: /^Mobile phone/ }).click();
  await expect(phone.getByLabel("Mobile phone")).toHaveValue("+1 415 555 0247");
  await phone.getByLabel("Mobile phone").fill("+1 415 555 0100");
  await phone.getByRole("button", { name: "Save change" }).click();
  await expect(tray).toContainText("2 changes to send");
  await expect(phone.getByRole("link", { name: /^Mobile phone/ })).toContainText("+1 415 555 0100");

  // a bad value is refused and keeps what was typed
  await phone.getByRole("link", { name: /^Personal email/ }).click();
  await phone.getByLabel("Personal email").fill("not an email");
  await phone.getByRole("button", { name: "Save change" }).click();
  await expect(phone.getByRole("alert")).toContainText("valid email");
  await expect(phone.getByLabel("Personal email")).toHaveValue("not an email");
  await phone.getByRole("link", { name: "Cancel" }).click();

  // a first emergency contact comes in the same way
  await phone.getByRole("link", { name: /^Name/ }).click();
  await phone.getByLabel("Emergency contact name").fill("Ana Alvarez");
  await phone.getByRole("button", { name: "Save change" }).click();
  await expect(tray).toContainText("3 changes to send");
  await noAxeViolations(phone);

  // the tray survives going elsewhere; without JavaScript it still sends
  await phone.goto("/");
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await ctx.storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/me");
  await expect(plain.getByRole("region", { name: "Changes to send" })).toContainText("3 changes to send");
  await plain.getByRole("button", { name: "Send to HR" }).click();
  await expect(plain.getByRole("status")).toContainText("3 changes sent to Jordan in HR");
  await noJs.close();

  // sent: pending, not editable, "With HR since … Was …"
  await phone.goto("/me");
  await expect(phone.getByRole("region", { name: "Changes to send" })).toHaveCount(0);
  const row = phone.locator(".prow", { hasText: "Mobile phone" });
  await expect(row).toContainText("+1 415 555 0100");
  await expect(row).toContainText(/With HR since .+\. Was not set/);
  await expect(row.locator(".chip")).toHaveText("With HR");
  await expect(phone.getByRole("link", { name: /^Mobile phone/ })).toHaveCount(0);
  await noAxeViolations(phone);

  // E1 lists it as waiting on someone else
  await phone.goto("/");
  const waiting = phone.locator("section", { has: phone.getByRole("heading", { name: "Waiting on someone else" }) });
  await expect(waiting).toContainText("Mobile phone");
  await expect(waiting.locator(".chip").first()).toHaveText("With HR");
  await noAxeViolations(phone);

  // the record itself is unchanged until HR approves
  await page.goto("/people");
  await page.getByRole("link", { name: /Ruth Alvarez/ }).first().click();
  await expect(page.getByText("+1 415 555 0100")).toHaveCount(0);
  await ctx.close();
});
