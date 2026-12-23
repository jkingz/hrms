#!/usr/bin/env node
// Load test against the TRD §13 targets (#225): p95 under 300 ms at 200 Employees, and no N+1 queries.
// Signs up two throwaway Companies on a running release server, fills them with 20 and 200 Employees,
// then for each page and server function:
//   queries  statements for one request in each Company; more in the larger one is an N+1 query
//   p50/p95  time to the last byte in the 200-Employee Company, REQUESTS requests, CONCURRENCY at once
// Usage: OWNER_DATABASE_URL=... node scripts/load-test.mjs   (needs psql)
// The database must be a throwaway one with shared_preload_libraries=pg_stat_statements.
// Prints a Markdown table; exits 1 when anything misses a target or fails.
import { execFileSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";

const BASE = process.env.BASE_URL ?? "http://127.0.0.1:3000";
const DB = process.env.OWNER_DATABASE_URL;
const REQUESTS = Number(process.env.REQUESTS ?? 200);
const CONCURRENCY = Number(process.env.CONCURRENCY ?? 10);
const TARGET_MS = 300;
if (!DB) throw new Error("OWNER_DATABASE_URL is not set");
// it writes made-up people and resets query statistics, so never against a shared server
for (const url of [BASE, DB])
  if (!["127.0.0.1", "localhost"].includes(new URL(url).hostname)) throw new Error("local servers only");

const sql = (q) =>
  execFileSync("psql", [DB, "-qAtX", "-v", "ON_ERROR_STOP=1"], { input: q, encoding: "utf8" }).trim();
sql("set client_min_messages = warning; create extension if not exists pg_stat_statements");

// a server function's path ends in a hash that changes with the code; the WebAssembly bundle names them all
const wasm = Buffer.from(await (await fetch(`${BASE}/pkg/hrms.wasm`)).arrayBuffer()).toString("latin1");
const fnPath = (name) => {
  const path = wasm.match(new RegExp(`/api/${name}\\d+`))?.[0];
  if (!path) throw new Error(`no server function ${name}`);
  return path;
};

async function send(cookie, { page, fn, body = {} }) {
  const res = await fetch(BASE + (page ?? fnPath(fn)), {
    method: fn ? "POST" : "GET",
    headers: { cookie, origin: BASE, accept: fn ? "application/json" : "text/html" },
    body: fn ? new URLSearchParams(body) : undefined,
    redirect: "manual",
  });
  const text = await res.text();
  const cookies = res.headers.getSetCookie();
  if (res.status !== 200 && !cookies.length)
    throw new Error(`${page ?? fn}: ${res.status} ${res.headers.get("location") ?? text.slice(0, 200)}`);
  // a page streams its errors with a 200
  if (page && /Something went wrong on our side|This page didn.t load/.test(text)) throw new Error(`${page}: shows an error`);
  return { text, cookies };
}

const run = randomBytes(4).toString("hex");
const PASSWORD = randomBytes(12).toString("hex");

/** A Company of `n` Employees with two years of data; pending work grows with `n`. */
async function company(n) {
  const email = `hr-${n}-${run}@load.test`;
  const { cookies } = await send("", {
    fn: "sign_up",
    body: { first_name: "Hana", last_name: "Kim", email, password: PASSWORD, company_name: `Load ${n}`, time_zone: "UTC" },
  });
  const hr = cookies[0].split(";")[0];
  const id = sql(`select company_id from app_user where email = '${email}'`);
  const session = (who) => {
    const token = randomBytes(32).toString("hex");
    sql(`insert into session (token_hash, user_id, expires_at)
         select '\\x${createHash("sha256").update(token).digest("hex")}', u.id, now() + interval '8 hours'
         from app_user u where u.company_id = '${id}' and u.email = '${who}-${run}-${n}@load.test'`);
    return `__Host-session=${token}`;
  };
  // Employees 1-10 are Managers with no Manager; everyone else reports to one of them. Every 5th
  // has pending leave (half of it waiting on HR), every 10th a Proposed change.
  sql(`
    begin;
    create temp table co on commit drop as
      select c.id, u.id as hr from company c join app_user u on u.company_id = c.id where c.id = '${id}';
    update employee set start_date = current_date - 1000 where company_id = '${id}';
    insert into department (company_id, name) select id, 'Department ' || g from co, generate_series(1, 8) g;
    insert into document_kind (company_id, name, sensitive) select id, k, k <> 'Contract' from co, unnest('{Contract,Visa,ID scan}'::text[]) k;
    insert into leave_type (company_id, name, paid, yearly_allowance, carry_over)
      select id, k, k <> 'Unpaid', a, k = 'Annual' from co, (values ('Annual', 25), ('Sick', null), ('Training', 5), ('Unpaid', null)) v(k, a);
    insert into holiday (company_id, day, name) select id, current_date + g * 30, 'Holiday ' || g from co, generate_series(-12, 12) g;
    create temp table p on commit drop as
      select g as i, gen_random_uuid() as id from generate_series(1, ${n - 1}) g;
    insert into employee (id, company_id, first_name, last_name, work_email, personal_email, phone, address, date_of_birth,
                          job_title, department_id, start_date, employment_type)
      select p.id, co.id, 'First' || i, 'Last' || i, 'e' || i || '-${run}-${n}@load.test', 'home' || i || '@load.test', '555-' || i,
             i || ' High Street', '1990-01-01', case when i % 7 <> 0 then 'Engineer' end,
             (select d.id from department d where d.company_id = co.id and d.name = 'Department ' || (1 + i % 8)),
             current_date - 900 + i % 200, 'full_time' from p, co;
    update employee e set manager_id = m.id from p, p m where e.id = p.id and p.i > 10 and m.i = 1 + p.i % 10;
    insert into app_user (company_id, employee_id, email, password_hash)
      select co.id, p.id, 'e' || i || '-${run}-${n}@load.test', 'not a hash' from p, co;
    insert into employee_sensitive (employee_id, company_id, bank_account_name, bank_name, bank_account_number, national_id)
      select p.id, co.id, 'First' || i, 'Bank', '5550' || i, 'N' || i from p, co where i % 9 <> 0;
    insert into pay_rate (company_id, employee_id, amount, frequency, effective_date, created_at)
      select co.id, p.id, 3000 + i + 100 * k, 'monthly', e.start_date + k * 300, e.start_date + k * 300
      from p join employee e using (id), co, generate_series(0, 2) k;
    insert into emergency_contact (company_id, employee_id, name, phone) select co.id, p.id, 'Contact', '555' from p, co;
    insert into document (company_id, employee_id, kind_id, filename, mime_type, size_bytes, storage_key, expires_on)
      select co.id, p.id, k.id, 'file.pdf', 'application/pdf', 1000, gen_random_uuid(),
             case when k.name = 'Visa' then current_date + 10 + i * 5 end
      from p, co join document_kind k on k.company_id = co.id;
    -- six past approved requests each, then one pending for every 5th
    create temp table l on commit drop as
      select gen_random_uuid() as id, p.id as employee, i, k,
             case when k = 0 then current_date + 10 + i % 7 else current_date - 45 * k - i % 20 end as day
      from p, generate_series(0, 6) k where k > 0 or i % 5 = 0;
    insert into leave_request (id, company_id, employee_id, leave_type_id, start_date, end_date, days, status, approver_id)
      select l.id, co.id, l.employee, t.id, l.day, l.day + 2, 3, case when k = 0 then 'pending' else 'approved' end::leave_status,
             case when i % 10 <> 0 then e.manager_id end
      from l join employee e on e.id = l.employee, co join leave_type t on t.company_id = co.id and t.name = 'Annual';
    insert into leave_request_month (company_id, request_id, month, days)
      select co.id, l.id, date_trunc('month', l.day), 3 from l, co;
    insert into field_change (company_id, employee_id, entity, entity_id, field, new_value, source, changed_by, changed_by_name)
      select co.id, l.employee, 'leave_request', l.id, 'status', 'pending', 'self_service', co.hr, 'Hana Kim' from l, co;
    insert into field_change (company_id, employee_id, entity, entity_id, field, old_value, new_value, source, changed_by, changed_by_name, changed_at)
      select co.id, p.id, 'employee', p.id, 'phone', '1', '2', 'manual', co.hr, 'Hana Kim', now() - k * interval '20 days'
      from p, co, generate_series(1, 30) k;
    insert into sensitive_view (company_id, employee_id, field, viewed_by, viewed_by_name)
      select co.id, p.id, 'pay', co.hr, 'Hana Kim' from p, co, generate_series(1, 5);
    -- half of the changes are stale: the record no longer holds the old value
    with r as (insert into change_request (company_id, employee_id) select co.id, p.id from p, co where i % 10 = 3 returning *)
      insert into change_request_item (company_id, request_id, field, old_value, new_value)
      select r.company_id, r.id, 'phone', case when p.i % 20 = 3 then e.phone else '000' end, '777'
      from r join p on p.id = r.employee_id join employee e on e.id = p.id;
    with j as (insert into import_job (company_id, filename, status, header_matching)
               select id, 'people.csv', 'imported', '[{"header": "Work email", "field": "work_email"}]' from co returning *)
      insert into import_row (company_id, job_id, row_number, data, errors)
      select j.company_id, j.id, p.i, '["not an email"]', '[{"field": "work_email", "message": "Enter an email."}]' from j, p where p.i % 20 = 1;
    insert into notification (company_id, user_id, kind, body)
      select co.id, u.id, 'leave_decided', 'Your leave was approved.' from co join app_user u on u.company_id = co.id, generate_series(1, 10);
    commit;
    analyze;`);
  await send(hr, { fn: "reset_payroll_columns" });
  for (let back = 6; back > 0; back--) {
    const d = new Date();
    d.setUTCDate(1);
    d.setUTCMonth(d.getUTCMonth() - back);
    await send(hr, { page: `/payroll.csv?m=${d.toISOString().slice(0, 7)}&confirm=1` });
  }
  const one = (q) => sql(`${q} limit 1`);
  return {
    email,
    // Manager 6 has the Direct reports whose pending leave waits on a Manager
    cookies: { hr, manager: session("e6"), employee: session("e15") },
    ids: {
      employee: one(`select id from employee where company_id = '${id}' and first_name = 'First15'`),
      leave: one(`select id from leave_request where company_id = '${id}' and status = 'pending' and approver_id is null`),
      change: one(`select id from change_request where company_id = '${id}'`),
    },
  };
}

const small = await company(20);
const large = await company(200);

const page = (who, path) => ({ who, name: path, at: (c) => ({ page: path.replace(/\{(\w+)\}/, (_, k) => c.ids[k]) }) });
const fn = (who, name, body = () => ({})) => ({ who, name: `${name}()`, at: (c) => ({ fn: name, body: body(c) }) });
const employee = (c) => ({ id: c.ids.employee });
const TARGETS = [
  ...["/", "/people", "/people/{employee}", "/people/{employee}/offboard", "/people/new", "/people/invite", "/leave",
    "/leave/requests/{leave}", "/inbox/requests/{change}", "/payroll", "/payroll/columns", "/payroll/exports", "/settings",
    "/payroll.csv?confirm=1", "/access-log.csv"].map((p) => page("hr", p)),
  ...["/", "/team", "/leave"].map((p) => page("manager", p)),
  ...["/", "/me", "/me/documents", "/leave/request", "/notifications"].map((p) => page("employee", p)),
  ...["signed_in", "people", "inbox_count", "leave_queue", "approvals", "rows_to_fix", "payroll_due", "payroll_readiness", "team_leave"]
    .map((n) => fn("hr", n)),
  fn("hr", "employee_profile", employee),
  fn("hr", "reveal_pay", employee),
  fn("hr", "access_log", () => ({ person: "", viewer: "" })),
  fn("manager", "leave_queue"),
  fn("employee", "my_home"),
  fn("employee", "leave_form"),
  // 4 at once: 5 unfinished attempts for one email lock it (TRD §3)
  { ...fn("hr", "sign_in", (c) => ({ email: c.email, password: PASSWORD })), concurrency: 4 },
];

// shortcut: counts every statement on the server, so nothing else may use this database meanwhile
const queries = async (c, t) => {
  const counts = [];
  // the lowest of five: a new connection also looks up its types
  for (let i = 0; i < 5; i++) {
    sql("select pg_stat_statements_reset()");
    await send(c.cookies[t.who], t.at(c));
    counts.push(Number(sql("select coalesce(sum(calls), 0) from pg_stat_statements where userid = 'hrms_app'::regrole")));
  }
  return Math.min(...counts);
};

let missed = 0;
console.log("| As | Page or server function | Queries at 20 | at 200 | p50 ms | p95 ms | |\n|---|---|---|---|---|---|---|");
for (const t of TARGETS) {
  const [few, many] = [await queries(small, t), await queries(large, t)];
  const times = [];
  let left = REQUESTS;
  const client = async () => {
    while (left-- > 0) {
      const start = performance.now();
      await send(large.cookies[t.who], t.at(large));
      times.push(performance.now() - start);
    }
  };
  await Promise.all(Array.from({ length: t.concurrency ?? CONCURRENCY }, client));
  times.sort((a, b) => a - b);
  const at = (q) => times[Math.ceil(times.length * q) - 1];
  const why = [many > few && "N+1", at(0.95) >= TARGET_MS && "slow"].filter(Boolean).join(", ");
  if (why) missed++;
  console.log(`| ${t.who} | \`${t.name}\` | ${few} | ${many} | ${at(0.5).toFixed(0)} | ${at(0.95).toFixed(0)} | ${why || "ok"} |`);
}
console.log(`\n${TARGETS.length - missed} of ${TARGETS.length} within target (p95 under ${TARGET_MS} ms, no more queries at 200 Employees than at 20)`);
process.exitCode = missed ? 1 : 0;
