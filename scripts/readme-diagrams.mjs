#!/usr/bin/env node
// Renders the README's live diagrams, so they follow what's delivered instead of going stale:
//   roadmap.svg    milestones from docs/implementation-plan.md, each one's status from GitHub issues
//   data-model.svg every table in the migrated schema at DATABASE_URL, grouped by area
// Usage: DATABASE_URL=... node scripts/readme-diagrams.mjs <out-dir>   (needs gh and psql)
// CI runs it on every merge and issue change (.github/workflows/readme-diagrams.yml) and
// publishes the SVGs to the readme-assets branch, which the README links to.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = process.argv[2];
if (!out) throw new Error("usage: readme-diagrams.mjs <out-dir>");
const run = (cmd, args) => execFileSync(cmd, args, { encoding: "utf8", maxBuffer: 64 << 20 });

// colours: designs/tokens.css
const C = { paper: "#F2F4F7", surface: "#FFFFFF", ink: "#141C29", ink2: "#3F4A5C", ink3: "#5B6576",
  line: "#E1E5EC", lineInput: "#C5CCD8", action: "#2A55BD", actionTint: "#EAF0FC",
  ok: "#1D7349", pending: "#855000", pendingTint: "#FFF7E6" };
const SANS = "'IBM Plex Sans', -apple-system, 'Segoe UI', system-ui, sans-serif";
const MONO = "ui-monospace, 'SF Mono', Menlo, Consolas, monospace";
const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const svg = (slug, w, h, title, desc, css, body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-labelledby="${slug}-title ${slug}-desc">
<title id="${slug}-title">${esc(title)}</title>
<desc id="${slug}-desc">${esc(desc)}</desc>
<style>
${css}
@media (prefers-reduced-motion: reduce) { * { animation: none !important; } }
</style>
<rect width="100%" height="100%" fill="${C.paper}"/>
${body}
</svg>
`;

// ---------- roadmap ----------
// the milestone an issue belongs to: its GitHub milestone ("M5 · Leave"), else its body's
// "## Parent" line ("M5 · Leave"), a leading "M3. …", or "Part of M9"
// shortcut: issues filed before tickets named their milestone; new ones carry a "## Parent" line
const LEGACY = { M0: [1, 2, 3, 4, 5, 6, 20], M1: [21, 22, 23, 24, 25], M2: [35, 36, 37, 38, 39, 40, 41, 42, 56], M2b: [47, 48, 49], M3: [78] };

function milestoneOf(issue) {
  const legacy = Object.keys(LEGACY).find((id) => LEGACY[id].includes(issue.number));
  if (legacy) return legacy;
  const fromTitle = issue.milestone?.title?.match(/^(M\d+b?)\b/);
  if (fromTitle) return fromTitle[1];
  const b = issue.body || "";
  const m = b.match(/##\s*Parent\s*\n+\s*(M\d+b?)\b/) || b.match(/^(M\d+b?)\.\s/m) || b.match(/Part of (M\d+b?)\b/);
  return m ? m[1] : null;
}

function wrap(s, n) {
  const lines = [""];
  for (const w of s.split(" ")) {
    const l = lines.length - 1;
    if (lines[l] && (lines[l] + " " + w).length > n) lines.push(w);
    else lines[l] = (lines[l] + " " + w).trim();
  }
  return lines.slice(0, 3);
}

function roadmap() {
  const plan = readFileSync("docs/implementation-plan.md", "utf8");
  const ms = [...plan.matchAll(/^## (M\d+b?) · (.+)$/gm)].map(([, id, name]) => ({ id, name, open: 0, closed: 0 }));
  const issues = JSON.parse(run("gh", ["issue", "list", "--state", "all", "--limit", "1000", "--json", "number,state,body,milestone"]));
  for (const i of issues) {
    const m = ms.find((x) => x.id === milestoneOf(i));
    if (m) m[i.state === "OPEN" ? "open" : "closed"]++;
  }
  for (const m of ms) m.status = m.open + m.closed === 0 ? "planned" : m.open === 0 ? "shipped" : "progress";

  const W = 1280, x0 = 80, step = (W - 2 * x0) / (ms.length - 1), y = 96;
  const look = { shipped: [C.ok, C.ok, "SHIPPED"], progress: [C.action, C.actionTint, "IN PROGRESS"], planned: [C.lineInput, C.surface, "PLANNED"] };
  let body = `<line x1="${x0}" y1="${y}" x2="${W - x0}" y2="${y}" stroke="${C.lineInput}" stroke-width="2"/>`;
  // the track is solid up to the last shipped milestone
  const last = ms.map((m) => m.status).lastIndexOf("shipped");
  if (last > 0) body += `<line class="fill" x1="${x0}" y1="${y}" x2="${x0 + last * step}" y2="${y}" stroke="${C.ok}" stroke-width="3" pathLength="1"/>`;
  ms.forEach((m, k) => {
    const x = Math.round(x0 + k * step), [stroke, fill, word] = look[m.status];
    const count = m.status === "planned" ? word : word + " · " + m.closed + "/" + (m.open + m.closed);
    const pulse = m.status === "progress" ? `<circle class="pulse" cx="${x}" cy="${y}" r="11" fill="none" stroke="${C.action}" stroke-width="2"/>` : "";
    const tick = m.status === "shipped" ? `<path d="M ${x - 4},${y} l 3,3 l 5,-6" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>` : "";
    const name = wrap(m.name.replace(/ \(hero\)$/, ""), 16)
      .map((l, j) => `<text x="${x}" y="${y + 34 + j * 16}" text-anchor="middle" font-family="${SANS}" font-size="12" font-weight="600" fill="${C.ink}">${esc(l)}</text>`).join("");
    body += `
<g class="st" style="animation-delay:${(k * 0.08).toFixed(2)}s">
  ${pulse}<circle cx="${x}" cy="${y}" r="10" fill="${fill}" stroke="${stroke}" stroke-width="2"/>${tick}
  <text x="${x}" y="${y - 22}" text-anchor="middle" font-family="${MONO}" font-size="11" font-weight="600" fill="${C.ink}">${m.id}</text>
  ${name}
  <text x="${x}" y="${y + 92}" text-anchor="middle" font-family="${MONO}" font-size="9" letter-spacing="0.06em" fill="${m.status === "planned" ? C.ink3 : stroke}">${count}</text>
</g>`;
  });
  body += `<line x1="40" y1="228" x2="${W - 40}" y2="228" stroke="${C.line}"/>`;
  [["shipped", "Shipped: every issue closed"], ["progress", "In progress"], ["planned", "Planned: no issues yet"]].forEach(([s, t], k) => {
    const [stroke, fill] = look[s], lx = 40 + k * 240;
    body += `<circle cx="${lx + 6}" cy="252" r="6" fill="${fill}" stroke="${stroke}" stroke-width="2"/><text x="${lx + 20}" y="256" font-family="${MONO}" font-size="10" fill="${C.ink2}">${t}</text>`;
  });
  body += `<text x="${W - 40}" y="256" text-anchor="end" font-family="${MONO}" font-size="10" fill="${C.ink3}">From docs/implementation-plan.md and GitHub issues</text>`;
  const css = [
    ".st { animation: pop .5s ease-out both; }",
    "@keyframes pop { from { opacity: 0; transform: translateY(6px); } to { opacity: 1; transform: none; } }",
    ".fill { stroke-dasharray: 1; animation: grow 1.2s ease-out both; }",
    "@keyframes grow { from { stroke-dashoffset: 1; } to { stroke-dashoffset: 0; } }",
    ".pulse { transform-box: fill-box; transform-origin: center; opacity: 0; animation: pulse 1.6s ease-out 1s 4; }",
    "@keyframes pulse { from { opacity: .7; transform: scale(1); } to { opacity: 0; transform: scale(2.2); } }",
  ].join("\n");
  const list = (s) => ms.filter((m) => m.status === s).map((m) => m.id).join(", ") || "none";
  return svg("roadmap", W, 280, "HRMS roadmap", "Milestones in build order. Shipped: " + list("shipped") + ". In progress: " + list("progress") + ". Planned: " + list("planned") + ".", css, body);
}

// ---------- data model ----------
// shortcut: areas are listed by hand; a new table shows under "Not grouped yet" until it's added here
const AREAS = [
  ["Company and access", ["company", "app_user", "session", "sign_in_failure", "invite"]],
  ["People", ["employee", "department", "employee_sensitive", "emergency_contact", "pay_rate"]],
  ["Leave", ["leave_type", "holiday", "leave_allowance", "leave_request", "leave_request_month"]],
  ["Changes and audit", ["change_request", "change_request_item", "field_change", "sensitive_view", "ask", "notification"]],
  ["Documents, import, payroll", ["document_kind", "document", "import_job", "import_row", "column_mapping", "payroll_export"]],
];

function dataModel() {
  const q = "select coalesce(json_agg(t), '[]') from (" +
    " select c.relname as name, c.relrowsecurity as rls," +
    " coalesce((select json_agg(distinct f.relname order by f.relname) from pg_constraint k join pg_class f on f.oid = k.confrelid" +
    "  where k.conrelid = c.oid and k.contype = 'f' and f.relname <> c.relname), '[]') as refs" +
    " from pg_class c join pg_namespace n on n.oid = c.relnamespace" +
    " where n.nspname = 'public' and c.relkind = 'r' and c.relname not like '\\_sqlx%' order by c.relname) t";
  const tables = JSON.parse(run("psql", [process.env.DATABASE_URL, "-Atc", q]));
  const byName = new Map(tables.map((t) => [t.name, t]));
  const known = new Set(AREAS.flatMap(([, l]) => l));
  const cols = AREAS.map(([a, l]) => [a, l.filter((t) => byName.has(t)).map((t) => byName.get(t))]);
  const extra = tables.filter((t) => !known.has(t.name));
  if (extra.length) cols.push(["Not grouped yet", extra]);
  const shown = cols.filter(([, l]) => l.length);
  const W = 1280, pad = 40, gap = 16, cw = Math.floor((W - 2 * pad - gap * (shown.length - 1)) / shown.length);
  const top = 84, ch = 48, rgap = 10, rows = Math.max(...shown.map(([, l]) => l.length));
  const H = top + rows * (ch + rgap) + 56;
  let body = "", n = 0;
  shown.forEach(([area, list], i) => {
    const x = pad + i * (cw + gap), fresh = area === "Not grouped yet";
    body += `<text x="${x}" y="${top - 30}" font-family="${SANS}" font-size="14" font-weight="600" fill="${fresh ? C.action : C.ink}">${esc(area)}</text>
<text x="${x}" y="${top - 14}" font-family="${MONO}" font-size="10" fill="${C.ink3}">${list.length} table${list.length === 1 ? "" : "s"}</text>`;
    list.forEach((t, j) => {
      const y = top + j * (ch + rgap), refs = t.refs.length ? "→ " + t.refs.join(", ") : "no foreign keys";
      const room = Math.floor((cw - 24) / 5.6), line = refs.length > room ? refs.slice(0, room - 1) + "…" : refs;
      const badge = t.rls ? "" : `<rect x="${x + cw - 54}" y="${y + 8}" width="44" height="16" rx="2" fill="${C.pendingTint}"/><text x="${x + cw - 32}" y="${y + 20}" text-anchor="middle" font-family="${MONO}" font-size="9" fill="${C.pending}">no RLS</text>`;
      body += `
<g class="card" style="animation-delay:${(n++ * 0.035).toFixed(3)}s">
  <rect x="${x}" y="${y}" width="${cw}" height="${ch}" rx="6" fill="${fresh ? C.actionTint : C.surface}" stroke="${fresh ? C.action : C.lineInput}"/>
  <text x="${x + 12}" y="${y + 20}" font-family="${MONO}" font-size="12" font-weight="600" fill="${C.ink}">${esc(t.name)}</text>
  <text x="${x + 12}" y="${y + 37}" font-family="${SANS}" font-size="10" fill="${C.ink3}">${esc(line)}</text>
  ${badge}
</g>`;
    });
  });
  body += `<line x1="${pad}" y1="${H - 40}" x2="${W - pad}" y2="${H - 40}" stroke="${C.line}"/>
<text x="${pad}" y="${H - 16}" font-family="${MONO}" font-size="10" fill="${C.ink2}">${tables.length} tables. Row-level security keeps each Company's rows apart; "no RLS" tables are read before a Company is known (sign-in, invites).</text>
<text x="${W - pad}" y="${H - 16}" text-anchor="end" font-family="${MONO}" font-size="10" fill="${C.ink3}">From the migrated schema</text>`;
  const css = [
    ".card { animation: rise .45s ease-out both; }",
    "@keyframes rise { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }",
  ].join("\n");
  return svg("data-model", W, H, "HRMS data model", tables.length + " tables in " + shown.length + " areas: " + shown.map(([a, l]) => a + " (" + l.length + ")").join(", ") + ".", css, body);
}

mkdirSync(out, { recursive: true });
writeFileSync(join(out, "roadmap.svg"), roadmap());
writeFileSync(join(out, "data-model.svg"), dataModel());
console.log("wrote " + join(out, "roadmap.svg") + " and " + join(out, "data-model.svg"));
