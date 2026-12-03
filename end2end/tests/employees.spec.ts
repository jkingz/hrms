import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";

async function noAxeViolations(page: Page) {
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
}

test("S11 Add employee refuses every problem at once, then opens the new profile", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-add`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  await page.goto("/people/new");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Add employee");
  await expect(page.getByRole("button", { name: "Save & invite" })).toBeEnabled();
  await noAxeViolations(page);

  // no start date, and an email someone already has (in another case): both named, nothing saved
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`JORDAN-${id}@e2e.test`);
  await page.getByLabel("Salary, per month").fill("3,900.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("alert")).toHaveText("2 things to fix. Nothing was saved yet.");
  await expect(page.getByLabel("Work email")).toHaveAccessibleDescription(/Jordan Lee already uses this email/);
  await expect(page.getByRole("textbox", { name: /^Start date/ })).toHaveAccessibleDescription(/Add a start date/);
  await expect(page.getByRole("link", { name: "open Jordan Lee's profile" })).toBeVisible();
  await noAxeViolations(page);

  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page).toHaveURL(/\/people\/[0-9a-f-]{36}$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const job = page.getByRole("region", { name: "Job" });
  await expect(job).toContainText(`ruth-${id}@e2e.test`);
  await expect(job).toContainText("2026-01-05");
  await expect(job).toContainText("Full-time");
  await expect(job).not.toContainText("3,900");
  await noAxeViolations(page);
});

test("S8 People lists everyone, filters by status and search, and opens Add employee", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-people`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail).toBeVisible();

  // someone who starts next year is upcoming
  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill(`${new Date().getFullYear() + 1}-01-05`);
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  await rail.getByRole("link", { name: "People" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("People");
  const status = page.getByRole("group", { name: "Status" });
  await expect(status.getByRole("button", { name: "All 2" })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByRole("row")).toHaveCount(3);
  await expect(page.getByRole("row", { name: /Ruth Alvarez/ })).toContainText("Upcoming");
  await expect(page.getByRole("row", { name: /Jordan Lee/ })).toContainText("Employed");
  await noAxeViolations(page);

  await status.getByRole("button", { name: "Upcoming 1" }).click();
  await expect(page.getByRole("row")).toHaveCount(2);
  await status.getByRole("button", { name: "Leaving 0" }).click();
  await expect(page.getByRole("heading", { name: "No one is leaving" })).toBeVisible();

  await status.getByRole("button", { name: /^All/ }).click();
  await page.getByLabel("Filter people").fill("RUTH");
  await expect(page.getByRole("row")).toHaveCount(2);
  await page.getByLabel("Filter people").fill("Rachel");
  await expect(page.getByRole("heading", { name: 'No one matches "Rachel"' })).toBeVisible();
  await noAxeViolations(page);
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect(page.getByRole("row")).toHaveCount(3);

  await page.getByRole("link", { name: "Ruth Alvarez" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  await page.goBack();
  await page.getByRole("link", { name: "Add employee" }).click();
  await expect(page).toHaveURL(/\/people\/new$/);
  await page.getByRole("link", { name: "Cancel" }).click();
  await expect(page).toHaveURL(/\/people$/);
});

test("S9 edits Job and Personal in place, and warns when someone saved first", async ({ page, context }, info) => {
  const id = `${Date.now()}-${info.project.name}-edit`;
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
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const profile = page.url();

  // Job: edit, cancel, then a save
  const job = page.getByRole("region", { name: "Job" });
  await job.getByRole("link", { name: "Edit job" }).click();
  await expect(page.getByRole("form", { name: "Edit job details" })).toBeVisible();
  await noAxeViolations(page);
  await page.getByRole("link", { name: "Cancel" }).click();
  await expect(page.getByRole("form", { name: "Edit job details" })).toHaveCount(0);
  await job.getByRole("link", { name: "Edit job" }).click();
  await page.getByLabel("Job title").fill("Payroll lead");
  await page.getByRole("button", { name: "Save job" }).click();
  await expect(job.getByRole("status")).toHaveText("Saved");
  await expect(job).toContainText("Payroll lead");

  // Personal: every problem at once, then a save
  const personal = page.getByRole("region", { name: "Personal" });
  await personal.getByRole("link", { name: "Edit personal" }).click();
  await page.getByLabel("First name").fill("");
  await page.getByLabel("Personal email").fill("ruth-at-home");
  await page.getByRole("button", { name: "Save personal" }).click();
  await expect(page.getByRole("alert")).toHaveText("2 things to fix. Nothing was saved yet.");
  await noAxeViolations(page);
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Personal email").fill(`ruth.home-${id}@e2e.test`);
  await page.getByLabel("Mobile phone").fill("+44 7700 900123");
  await page.getByRole("button", { name: "Save personal" }).click();
  await expect(personal.getByRole("status")).toHaveText("Saved");
  await expect(personal).toContainText("+44 7700 900123");
  await noAxeViolations(page);

  // two tabs open the Job form; the second saves after the first and sees the conflict
  const other = await context.newPage();
  await other.goto(`${profile}?edit=job`);
  await page.goto(`${profile}?edit=job`);
  await other.getByLabel("Job title").fill("Head of payroll");
  await other.getByRole("button", { name: "Save job" }).click();
  await expect(other.getByRole("region", { name: "Job" })).toContainText("Head of payroll");
  await page.getByLabel("Job title").fill("Payroll manager");
  await page.getByRole("button", { name: "Save job" }).click();
  const callout = page.getByRole("alert").filter({ hasText: "changed this while you were editing" });
  await expect(callout).toContainText("Jordan Lee changed this while you were editing.");
  await expect(callout).toContainText("Job title: Head of payroll");
  await noAxeViolations(page);
  await callout.getByRole("button", { name: "Keep mine" }).click();
  await expect(job.getByRole("status")).toHaveText("Saved");
  await expect(job).toContainText("Payroll manager");
});

test("S9 Pay stays masked until revealed, and is masked again after leaving", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-pay`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail).toBeVisible();

  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,987.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  // the first render and its hydration data carry no amount
  const html = await (await page.request.get(page.url())).text();
  expect(html).toContain("Ruth Alvarez");
  expect(html).not.toMatch(/3,?987/);

  const pay = page.getByRole("region", { name: "Pay" });
  await expect(pay.getByRole("img", { name: "Hidden" })).toBeVisible();
  await expect(pay).not.toContainText("3,987");
  await noAxeViolations(page);
  await pay.getByRole("button", { name: "Reveal pay. Your name is logged" }).click();
  await expect(pay).toContainText("3,987.00 a month");
  await noAxeViolations(page);

  await rail.getByRole("link", { name: "People" }).click();
  await page.getByRole("link", { name: "Ruth Alvarez" }).click();
  await expect(pay.getByRole("img", { name: "Hidden" })).toBeVisible();
  await expect(pay).not.toContainText("3,987");
});

test("S9 HR adds a pay rate, and the series shows which one is in force", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-rate`;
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
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,987.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  const pay = page.getByRole("region", { name: "Pay" });
  await pay.getByRole("link", { name: "Edit pay" }).click();
  await expect(page.getByRole("form", { name: "Add a pay rate" })).toBeVisible();
  // the form starts empty: no amount in the page or its hydration data
  const html = await (await page.request.get(page.url())).text();
  expect(html).toContain("Add a pay rate");
  expect(html).not.toMatch(/3,?987/);
  await noAxeViolations(page);

  // a date before they started is refused, with nothing saved
  await page.getByRole("textbox", { name: /^New amount/ }).fill("4,250.00");
  await page.getByRole("textbox", { name: /^Starts/ }).fill("2025-12-01");
  await page.getByRole("button", { name: "Add rate" }).click();
  await expect(page.getByRole("alert")).toContainText("1 thing to fix. Nothing was saved yet.");
  await expect(page.getByRole("textbox", { name: /^Starts/ })).toHaveAttribute("aria-invalid", "true");
  await noAxeViolations(page);

  await page.getByRole("textbox", { name: /^Starts/ }).fill("2099-03-01");
  await page.getByRole("button", { name: "Add rate" }).click();
  await expect(pay.getByRole("status")).toHaveText("Saved");
  await expect(pay.getByRole("img", { name: "Hidden" })).toBeVisible();
  await expect(pay).not.toContainText("4,250");

  await pay.getByRole("button", { name: "Reveal pay. Your name is logged" }).click();
  const rates = pay.getByRole("listitem");
  await expect(rates).toHaveCount(2);
  await expect(rates.nth(0)).toContainText("4,250.00 a month");
  await expect(rates.nth(0)).toContainText("Starts 2099-03-01");
  await expect(rates.nth(1)).toContainText("3,987.00 a month");
  await expect(rates.nth(1)).toContainText("In force, from 2026-01-05");
  await noAxeViolations(page);
});

test("S9 HR edits Bank and ID, masked to a tail until each field is revealed", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-bank`;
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
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  const bank = page.getByRole("region", { name: "Bank and ID" });
  await expect(bank.getByText("Not set")).toHaveCount(6);
  await bank.getByRole("link", { name: "Edit bank and ID" }).click();
  await expect(page.getByRole("form", { name: "Edit bank and ID" })).toBeVisible();
  await noAxeViolations(page);
  await page.getByRole("textbox", { name: /^Account number/ }).fill("55519384412");
  await page.getByRole("textbox", { name: /^Tax ID/ }).fill("987-65-7730");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(bank.getByRole("status")).toHaveText("Saved");
  await expect(bank.getByRole("img", { name: "Hidden, ends in 4412" })).toBeVisible();
  await expect(bank.getByRole("img", { name: "Hidden, ends in 7730" })).toBeVisible();
  await expect(bank.getByText("Not set")).toHaveCount(4);

  // the stored values reach neither the page nor the edit form, only their tails
  for (const path of ["", "?edit=bank"]) {
    const html = await (await page.request.get(page.url().split("?")[0] + path)).text();
    expect(html).toContain("Bank and ID");
    expect(html).not.toContain("55519384412");
    expect(html).not.toContain("987-65-7730");
  }
  await noAxeViolations(page);

  await bank.getByRole("button", { name: "Reveal account number. Your name is logged" }).click();
  await expect(bank).toContainText("55519384412");
  await expect(bank.getByRole("img", { name: "Hidden, ends in 7730" })).toBeVisible();
  await noAxeViolations(page);
});

test("S9 HR adds, reorders, edits and removes Emergency contacts", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-sos`;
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
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  const sos = page.getByRole("region", { name: "Emergency contacts" });
  await expect(sos).toContainText("No emergency contacts yet.");
  for (const [name, relationship, phone] of [
    ["Lucía Ortega", "Sister", "+1 650 555 0119"],
    ["Ben Alvarez", "", "+1 650 555 0120"],
  ]) {
    await sos.getByRole("link", { name: "Add emergency contact" }).click();
    const form = page.getByRole("form", { name: "Add emergency contact" });
    await expect(form).toBeVisible();
    await form.getByRole("textbox", { name: "Name" }).fill(name);
    await form.getByRole("textbox", { name: /^Relationship/ }).fill(relationship);
    await form.getByRole("textbox", { name: "Phone" }).fill(phone);
    await form.getByRole("button", { name: "Save", exact: true }).click();
    await expect(sos.getByRole("status")).toHaveText("Saved");
  }
  const items = sos.getByRole("listitem");
  await expect(items).toHaveCount(2);
  await expect(items.first()).toContainText("Lucía Ortega");
  await noAxeViolations(page);

  // a name is required, and the refusal says so
  await sos.getByRole("link", { name: "Edit Ben Alvarez" }).click();
  const edit = page.getByRole("form", { name: "Edit emergency contact" });
  await expect(edit.getByRole("textbox", { name: "Phone" })).toHaveValue("+1 650 555 0120");
  await edit.getByRole("textbox", { name: "Name" }).fill("");
  await edit.getByRole("button", { name: "Save", exact: true }).click();
  await expect(edit.getByRole("alert")).toHaveText("Enter their name, up to 200 characters.");
  await noAxeViolations(page);
  await edit.getByRole("textbox", { name: "Name" }).fill("Benjamin Alvarez");
  await edit.getByRole("button", { name: "Save", exact: true }).click();
  await expect(sos.getByRole("status")).toHaveText("Saved");

  await sos.getByRole("button", { name: "Move up Benjamin Alvarez" }).click();
  await expect(items.first()).toContainText("Benjamin Alvarez");
  await expect(sos.getByRole("button", { name: "Move up Benjamin Alvarez" })).toHaveCount(0);
  await sos.getByRole("button", { name: "Remove Lucía Ortega" }).click();
  await expect(items).toHaveCount(1);
  await expect(sos).not.toContainText("Lucía Ortega");
  await noAxeViolations(page);
});

test("S9 HR uploads a document, a text file named .pdf is refused, and a download is an attachment", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-docs`;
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
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const profile = page.url();

  // no Document kinds yet: the form points to Settings instead
  const docs = page.getByRole("region", { name: "Documents" });
  await expect(docs).toContainText("No documents yet.");
  await docs.getByRole("link", { name: "Upload document" }).click();
  await expect(docs.getByRole("link", { name: "Add them in Settings" })).toBeVisible();

  await page.goto("/settings?section=document_kinds");
  await page.getByRole("button", { name: "Add a document kind" }).click();
  await page.getByRole("textbox", { name: "Document kind name" }).fill("Passport");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Saved");

  await page.goto(`${profile}?edit=documents`);
  const form = page.getByRole("form", { name: "Upload document" });
  await expect(form).toBeVisible();
  const passportId = await form.getByLabel("Document kind").inputValue();
  await noAxeViolations(page);

  // the type comes from the bytes, not the name
  await form.getByLabel("File").setInputFiles({ name: "notes.pdf", mimeType: "application/pdf", buffer: Buffer.from("just text") });
  await form.getByRole("button", { name: "Upload" }).click();
  await expect(form.getByRole("alert")).toHaveText("Upload a PDF, JPEG, PNG, WebP or HEIC file.");
  await noAxeViolations(page);

  // up to 10 MB exactly: one byte more is refused with a message, not a bare 413
  const pdf = (size: number) => Buffer.concat([Buffer.from("%PDF-1.7\n"), Buffer.alloc(size - 9)]);
  await form.getByLabel("File").setInputFiles({ name: "big.pdf", mimeType: "application/pdf", buffer: pdf(10 * 1024 * 1024 + 1) });
  await form.getByRole("button", { name: "Upload" }).click();
  await expect(form.getByRole("alert")).toHaveText("Upload a file of up to 10 MB.");
  await form.getByLabel("File").setInputFiles({ name: "scan.pdf", mimeType: "application/pdf", buffer: pdf(10 * 1024 * 1024) });
  await form.getByRole("button", { name: "Upload" }).click();
  await expect(docs.getByRole("status")).toHaveText("Saved");
  await expect(docs.getByRole("link", { name: /^Download scan\.pdf/ })).toBeVisible();

  await page.goto(`${profile}?edit=documents`);
  await form.getByLabel("File").setInputFiles({ name: "ruth passport.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7\n%%EOF\n") });
  await form.getByRole("textbox", { name: /^Expires/ }).fill("2031-05-01");
  await form.getByRole("button", { name: "Upload" }).click();
  await expect(docs.getByRole("status")).toHaveText("Saved");
  await expect(docs).toContainText("Passport");
  await expect(docs).toContainText("Expires 2031-05-01");
  await expect(docs).toContainText("Uploaded by Jordan Lee");
  const link = docs.getByRole("link", { name: "Download ruth passport.pdf. Your name is logged" });
  await expect(link).toBeVisible();
  await noAxeViolations(page);

  const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
  expect(download.suggestedFilename()).toBe("ruth passport.pdf");
  const res = await page.request.get((await link.getAttribute("href"))!);
  expect(res.headers()["content-disposition"]).toBe('attachment; filename="ruth passport.pdf"');
  expect(res.headers()["content-type"]).toBe("application/pdf");
  expect(res.headers()["cache-control"]).toBe("no-store");
  expect((await res.body()).toString()).toBe("%PDF-1.7\n%%EOF\n");

  // the form is plain HTML: what a browser without JavaScript posts is accepted, and a refusal
  // redirects back with its reason (the app itself still needs JavaScript to render)
  const origin = new URL(profile).origin;
  const post = (name: string, buffer: Buffer) =>
    page.request.post(`/api/documents/${new URL(profile).pathname.split("/").pop()}`, {
      headers: { origin },
      maxRedirects: 0,
      multipart: { kind: passportId, expires_on: "", file: { name, mimeType: "application/pdf", buffer } },
    });
  const refused = await post("text.pdf", Buffer.from("just text"));
  expect([refused.status(), refused.headers()["location"]]).toEqual([303, `${new URL(profile).pathname}?edit=documents&problem=type`]);
  const accepted = await post("plain.pdf", Buffer.from("%PDF-1.7\n%%EOF\n"));
  expect([accepted.status(), accepted.headers()["location"]]).toEqual([303, `${new URL(profile).pathname}?saved=documents`]);
});

test("S10 History lists changes newest first, filters by section, and never carries pay or bank values", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-hist`;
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
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,987.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const profile = page.url();

  await page.goto(`${profile}?edit=bank`);
  await page.getByRole("textbox", { name: /^Account number/ }).fill("55519384412");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("region", { name: "Bank and ID" }).getByRole("status")).toHaveText("Saved");

  const history = page.getByRole("region", { name: "History" });
  const list = history.getByRole("list", { name: "Change history" });
  await expect(list.getByRole("listitem").first()).toContainText("Account number: changed (hidden)");
  await expect(list.getByText("Pay amount: changed (hidden)")).toBeVisible();
  await expect(list.getByText("Start date: not set → 2026-01-05")).toBeVisible();
  await expect(list.getByText("Jordan Lee").first()).toBeVisible();
  await noAxeViolations(page);

  await history.getByLabel("Section").selectOption("Pay");
  await expect(list.getByRole("listitem")).toHaveCount(3);
  await expect(list.getByText("Account number")).toHaveCount(0);
  await history.getByLabel("Section").selectOption("Emergency");
  await expect(history.getByText("No changes in this section.")).toBeVisible();

  // neither the pay amount nor the account number is in the page. Ids are random hex, so one
  // can hold "3987" by chance: strip them first
  const html = (await (await page.request.get(profile)).text()).replace(
    /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g,
    "",
  );
  expect(html).toContain("History");
  for (const secret of ["3,987", "3987", "55519384412"]) expect(html).not.toContain(secret);
});

test("S20 Access log lists each reveal, filters by person, and exports a CSV without values", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-access`;
  await page.goto("/sign-up");
  await page.getByLabel("First name").fill("Jordan");
  await page.getByLabel("Last name").fill("Lee");
  await page.getByLabel("Work email").fill(`jordan-${id}@e2e.test`);
  await page.getByLabel("Password", { exact: true }).fill("harbour-lamp-41");
  await page.getByLabel("Company name").fill(`Brightwell ${id}`);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // nothing revealed yet: the empty state explains what the log records
  await page.goto("/settings?section=access_log");
  await expect(page.getByText(/^Nothing revealed yet\./)).toBeVisible();
  await noAxeViolations(page);

  await page.goto("/people/new");
  await page.getByLabel("First name").fill("Ruth");
  await page.getByLabel("Last name").fill("Alvarez");
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByLabel("Salary, per month").fill("3,987.00");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");
  const pay = page.getByRole("region", { name: "Pay" });
  await pay.getByRole("button", { name: "Reveal pay. Your name is logged" }).click();
  await expect(pay).toContainText("3,987.00 a month");

  await page.goto("/settings?section=access_log");
  const reveals = page.getByRole("list", { name: "Reveals" });
  await expect(reveals.getByRole("listitem")).toHaveCount(1);
  await expect(reveals).toContainText("Ruth Alvarez: Pay");
  await expect(reveals).toContainText("Revealed by Jordan Lee");
  await expect(reveals).not.toContainText("3,987");
  await noAxeViolations(page);

  const filter = page.getByRole("form", { name: "Filter the access log" });
  await filter.getByLabel("Person").selectOption({ label: "Ruth Alvarez" });
  await filter.getByRole("button", { name: "Filter" }).click();
  await expect(page).toHaveURL(/person=[0-9a-f-]{36}/);
  await expect(reveals.getByRole("listitem")).toHaveCount(1);
  await page.goto("/settings?section=access_log&viewer=00000000-0000-0000-0000-000000000000");
  await expect(page.getByText("No reveals match these filters.")).toBeVisible();

  const csv = await page.request.get("/access-log.csv");
  expect(csv.headers()["content-disposition"]).toBe('attachment; filename="access-log.csv"');
  const body = await csv.text();
  expect(body).toContain("Ruth Alvarez");
  expect(body).toContain("Jordan Lee");
  expect(body).not.toMatch(/3,?987/);
  expect(body.trim().split("\n")).toHaveLength(2);
});

test("S9 and S8 show what is missing, put incomplete people first and dot recent changes", async ({ page }, info) => {
  const id = `${Date.now()}-${info.project.name}-complete`;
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
  await page.getByLabel("Work email").fill(`ruth-${id}@e2e.test`);
  await page.getByRole("textbox", { name: /^Start date/ }).fill("2026-01-05");
  await page.getByRole("button", { name: "Save without invite" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ruth Alvarez");

  // only what S11 asks for (Employment type): 9%, and the dot waits for a change
  await expect(page.getByRole("progressbar", { name: "Profile completeness" })).toHaveAttribute("aria-valuenow", "9");
  await expect(page.getByText(/^Profile 9% complete\. Missing: Job title, Department/)).toBeVisible();
  await expect(page.getByText("changed recently")).toHaveCount(0);

  const job = page.getByRole("region", { name: "Job" });
  await job.getByRole("link", { name: "Edit job" }).click();
  await page.getByLabel("Job title").fill("Payroll lead");
  await page.getByRole("button", { name: "Save job" }).click();
  await expect(job.getByRole("status")).toHaveText("Saved");
  await expect(page.getByText(/^Profile 18% complete\. Missing: Department/)).toBeVisible();
  await expect(job.getByText("changed recently")).toHaveCount(1);
  await noAxeViolations(page);

  // both are incomplete: by name, with the flag on each row
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "People" }).click();
  await expect(page.getByRole("row", { name: /Jordan Lee/ })).toContainText("Incomplete");
  await expect(page.getByRole("row", { name: /Ruth Alvarez/ })).toContainText("Incomplete");
  await noAxeViolations(page);
});
