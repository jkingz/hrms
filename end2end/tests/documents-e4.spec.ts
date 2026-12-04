import { test, expect, type Browser, type Page, type TestInfo } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

// #112 E4: an Employee sends a document to HR, who checks it beside its file on S12 and approves
// it onto the record or returns it with a note the Employee sees on E1 and E3.

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

const PNG = Buffer.from("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360000002000154a24f5d0000000049454e44ae426082", "hex");
const PDF = Buffer.from("%PDF-1.7\n%%EOF\n");

/** HR (Jordan) signs up, adds a Work permit kind (not sensitive) and a Passport kind
 * (sensitive), and adds Ruth; returns Ruth signed in on her own phone. */
async function setUp(page: Page, browser: Browser, info: TestInfo) {
  const id = `${Date.now()}-${info.project.name}-e4`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  await page.goto("/settings?section=document_kinds");
  for (const [name, sensitive] of [["Work permit", false], ["Passport", true]] as const) {
    await page.getByRole("button", { name: "Add a document kind" }).click();
    await page.getByRole("textbox", { name: "Document kind name" }).last().fill(name);
    await page.getByRole("checkbox", { name: /is sensitive/ }).last().setChecked(sensitive);
  }
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");

  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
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
  await expect(phone.getByRole("link", { name: "Complete your profile" })).toBeVisible();
  return phone;
}

/** Ruth sends one file from E4. */
async function send(phone: Page, kind: string, file: { name: string; mimeType: string; buffer: Buffer }, expires = "") {
  await phone.goto("/me/documents");
  const form = phone.getByRole("form", { name: "Send a document" });
  await form.getByLabel("What it is").selectOption({ label: kind });
  if (expires) await form.getByLabel("Expires (optional)").fill(expires);
  await form.getByLabel("File").setInputFiles(file);
  await form.getByRole("button", { name: "Send to HR" }).click();
}

test("E4: an upload goes to HR, who approves one and returns one with a note", async ({ page, browser }, info) => {
  const phone = await setUp(page, browser, info);

  // E4 from E3, empty at first
  await phone.goto("/me");
  await phone.getByRole("link", { name: "Upload a document" }).click();
  await expect(phone.getByRole("heading", { name: "Documents", level: 1 })).toBeVisible();
  await expect(phone.getByText("No documents yet. Send your first one below.")).toBeVisible();
  await noAxeViolations(phone);

  // the wrong type and too large are refused, and nothing is sent
  await send(phone, "Work permit", { name: "permit.pdf", mimeType: "application/pdf", buffer: Buffer.from("just text") });
  await expect(phone.getByRole("alert")).toContainText("Choose a PDF or a photo");
  await send(phone, "Work permit", { name: "big.pdf", mimeType: "application/pdf", buffer: Buffer.concat([PDF, Buffer.alloc(10 * 1024 * 1024)]) });
  await expect(phone.getByRole("alert")).toContainText("over 10 MB");
  await noAxeViolations(phone);

  // a work permit photo, then a passport
  await send(phone, "Work permit", { name: "permit.png", mimeType: "image/png", buffer: PNG }, "2027-01-15");
  await expect(phone.getByRole("status")).toContainText("Sent to HR");
  await expect(phone.locator(".prow", { hasText: "Work permit · permit.png" }).locator(".chip")).toHaveText("With HR");
  await send(phone, "Passport", { name: "passport.pdf", mimeType: "application/pdf", buffer: PDF });
  await expect(phone.getByRole("status")).toContainText("Sent to HR");
  await noAxeViolations(phone);

  // HR: the work permit opens S12 with its photo beside what Ruth typed
  await page.goto("/");
  await page.getByRole("link", { name: /Ruth Alvarez sent a work permit/ }).click();
  await expect(page.getByRole("heading", { name: "Ruth Alvarez sent a work permit", level: 1 })).toBeVisible();
  await expect(page.locator("li", { hasText: "Work permit" })).toContainText("permit.png, expires");
  await expect(page.getByRole("img", { name: "The uploaded file" })).toBeVisible();
  const permitFile = await page.getByRole("link", { name: "Open the file", exact: true }).getAttribute("href");
  const shown = await page.request.get(permitFile!);
  expect(shown.headers()["content-type"]).toBe("image/png");
  expect(shown.headers()["content-disposition"]).toMatch(/^inline/);
  await noAxeViolations(page);

  // returned with a note: its file is no longer served
  await page.getByRole("radio", { name: "Decline" }).check();
  await page.getByLabel("Note for Ruth, who will see it").fill("The photo is blurry. Please take it again in daylight.");
  await page.getByRole("button", { name: "Decline" }).click();
  await expect(page.getByRole("status")).toContainText("1 declined");
  expect((await page.request.get(permitFile!)).status()).toBe(404);

  // the passport is sensitive: no preview, and opening it is a logged reveal
  await page.goto("/");
  await page.getByRole("link", { name: /Ruth Alvarez sent a passport/ }).click();
  await expect(page.getByRole("img", { name: "The uploaded file" })).toHaveCount(0);
  const passportFile = await page.getByRole("link", { name: "Open the file. Your name is logged" }).getAttribute("href");
  expect((await page.request.get(passportFile!)).headers()["content-type"]).toBe("application/pdf");
  await page.getByRole("button", { name: "Approve" }).click();
  await expect(page.getByRole("status")).toContainText("1 change joined Ruth Alvarez's record");
  await page.goto("/settings?section=access_log");
  await expect(page.getByRole("list", { name: "Reveals" }).getByRole("listitem")).toHaveCount(1);

  // on Ruth's record, uploaded by her
  await page.goto("/people");
  await page.getByRole("link", { name: /Ruth Alvarez/ }).first().click();
  await expect(page.getByRole("link", { name: /Download passport.pdf/ })).toBeVisible();
  await expect(page.getByText("Uploaded by Ruth Alvarez").first()).toBeVisible();

  // Ruth: the returned task on E3 and E1, with HR's note and Upload again
  for (const path of ["/me", "/"]) {
    await phone.goto(path);
    const ret = phone.getByRole("alert").filter({ hasText: "Your work permit was returned" });
    await expect(ret).toContainText("The photo is blurry");
    await expect(ret.getByRole("link", { name: "Upload again" })).toHaveAttribute("href", /\/me\/documents\?kind=/);
    await noAxeViolations(phone);
  }
  await phone.goto("/me/documents");
  await expect(phone.locator(".prow", { hasText: "Passport" })).toBeVisible();

  // Upload again, without JavaScript: the kind is picked, and sending clears the task
  const noJs = await browser.newContext({ ...info.project.use, javaScriptEnabled: false, storageState: await phone.context().storageState() });
  const plain = await noJs.newPage();
  await plain.goto("/me");
  await plain.getByRole("link", { name: "Upload again" }).click();
  await expect(plain.getByLabel("What it is")).toHaveValue(/.+/);
  await expect(plain.getByLabel("What it is").locator("option:checked")).toHaveText("Work permit");
  await plain.getByLabel("File").setInputFiles({ name: "permit2.jpg", mimeType: "image/jpeg", buffer: Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 0]) });
  await plain.getByRole("button", { name: "Send to HR" }).click();
  await expect(plain.getByRole("status")).toContainText("Sent to HR");
  await plain.goto("/me");
  await expect(plain.getByText("Your work permit was returned")).toHaveCount(0);
  await noJs.close();
  await phone.context().close();
});
