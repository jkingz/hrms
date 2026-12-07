#!/usr/bin/env node
// Renders the README's live diagrams, so they follow what's delivered instead of going stale:
//   roadmap.svg    milestones from docs/implementation-plan.md, each one's status from GitHub issues
//   data-model.svg every table in the migrated schema at DATABASE_URL, grouped by area
//   erd.svg        the same tables with their keys, and a line for each foreign key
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

// tables grouped as AREAS lists them, empty areas dropped, unlisted tables last
function byArea(tables) {
  const byName = new Map(tables.map((t) => [t.name, t]));
  const known = new Set(AREAS.flatMap(([, l]) => l));
  const cols = AREAS.map(([a, l]) => [a, l.filter((t) => byName.has(t)).map((t) => byName.get(t))]);
  const extra = tables.filter((t) => !known.has(t.name));
  if (extra.length) cols.push(["Not grouped yet", extra]);
  return cols.filter(([, l]) => l.length);
}

function dataModel() {
  const q = "select coalesce(json_agg(t), '[]') from (" +
    " select c.relname as name, c.relrowsecurity as rls," +
    " coalesce((select json_agg(distinct f.relname order by f.relname) from pg_constraint k join pg_class f on f.oid = k.confrelid" +
    "  where k.conrelid = c.oid and k.contype = 'f' and f.relname <> c.relname), '[]') as refs" +
    " from pg_class c join pg_namespace n on n.oid = c.relnamespace" +
    " where n.nspname = 'public' and c.relkind = 'r' and c.relname not like '\\_sqlx%' order by c.relname) t";
  const tables = JSON.parse(run("psql", [process.env.DATABASE_URL, "-Atc", q]));
  const shown = byArea(tables);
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

// ---------- ERD ----------
// every table with its keys, and a line from each foreign key to the table it points at.
// company_id is left out: every table carries it and row-level security keys on it.
// Columns are ordered so the hub tables (employee, app_user) sit in the middle.
const ERD_ORDER = ["Leave", "People", "Company and access", "Changes and audit", "Documents, import, payroll", "Not grouped yet"];

function erd() {
  const q = "select coalesce(json_agg(t), '[]') from (" +
    " select c.relname as name, (select count(*) from pg_attribute a where a.attrelid = c.oid and a.attnum > 0 and not a.attisdropped) as ncols," +
    " coalesce((select json_agg(a.attname order by a.attnum) from pg_constraint k join pg_attribute a on a.attrelid = c.oid and a.attnum = any(k.conkey)" +
    "  where k.conrelid = c.oid and k.contype = 'p'), '[]') as pk," +
    " coalesce((select json_agg(json_build_object('to', f.relname, 'cols', (select json_agg(a.attname order by a.attnum) from pg_attribute a" +
    "   where a.attrelid = c.oid and a.attnum = any(k.conkey) and a.attname <> 'company_id')) order by k.conname)" +
    "  from pg_constraint k join pg_class f on f.oid = k.confrelid where k.conrelid = c.oid and k.contype = 'f'), '[]') as fks" +
    " from pg_class c join pg_namespace n on n.oid = c.relnamespace" +
    " where n.nspname = 'public' and c.relkind = 'r' and c.relname not like '\\_sqlx%' order by c.relname) t";
  const tables = JSON.parse(run("psql", [process.env.DATABASE_URL, "-Atc", q]));
  const cols = byArea(tables).sort(([a], [b]) => ERD_ORDER.indexOf(a) - ERD_ORDER.indexOf(b));

  // rows: primary key columns (company_id only when it's the whole key), then foreign keys
  for (const t of tables) {
    const pk = t.pk.length > 1 ? t.pk.filter((c) => c !== "company_id") : t.pk;
    const rows = new Map(pk.map((c) => [c, { col: c, pk: true, to: null }]));
    for (const f of t.fks) for (const c of f.cols || []) {
      const r = rows.get(c) || { col: c, pk: false, to: null };
      r.to = f.to;
      rows.set(c, r);
    }
    t.rows = [...rows.values()];
  }

  const W = 1280, pad = 40, gap = 64, cw = Math.floor((W - 2 * pad - gap * (cols.length - 1)) / cols.length);
  const top = 84, head = 26, rh = 16, vgap = 14, pos = new Map();
  let H = 0;
  cols.forEach(([, list], i) => {
    let y = top;
    for (const t of list) {
      const h = head + Math.max(t.rows.length, 1) * rh + 6;
      pos.set(t.name, { x: pad + i * (cw + gap), y, h, col: i });
      y += h + vgap;
    }
    H = Math.max(H, y);
  });
  H += 56;

  const hue = (to) => (to === "employee" ? C.action : to === "app_user" ? C.ink2 : C.ok);
  let edges = "", ends = "", flows = "", cards = "", e = 0, n = 0;
  cols.forEach(([area, list], i) => {
    const x = pad + i * (cw + gap);
    cards += `<text x="${x}" y="${top - 30}" font-family="${SANS}" font-size="14" font-weight="600" fill="${area === "Not grouped yet" ? C.action : C.ink}">${esc(area)}</text>
<text x="${x}" y="${top - 14}" font-family="${MONO}" font-size="10" fill="${C.ink3}">${list.length} table${list.length === 1 ? "" : "s"}</text>`;
    for (const t of list) {
      const p = pos.get(t.name), delay = (n++ * 0.04).toFixed(2);
      const room = Math.floor((cw - 34) / 6.1); // characters of 10px mono beside the PK/FK tag
      const rows = t.rows.map((r, j) => {
        const y = p.y + head + j * rh + 12, tag = r.pk ? "PK" : "FK";
        const to = r.to ? "→ " + r.to : "", name = r.col.length + to.length + 2 > room ? r.col.slice(0, Math.max(4, room - to.length - 3)) + "…" : r.col;
        return `<text x="${p.x + 8}" y="${y}" font-family="${MONO}" font-size="8" font-weight="600" fill="${r.pk ? C.pending : C.ink3}">${tag}</text>` +
          `<text x="${p.x + 26}" y="${y}" font-family="${MONO}" font-size="10" fill="${C.ink}">${esc(name)}</text>` +
          (to ? `<text x="${p.x + cw - 8}" y="${y}" text-anchor="end" font-family="${MONO}" font-size="10" fill="${hue(r.to)}">${esc(to)}</text>` : "");
      }).join("") || `<text x="${p.x + 8}" y="${p.y + head + 12}" font-family="${MONO}" font-size="10" fill="${C.ink3}">no keys</text>`;
      cards += `
<g class="card" style="animation-delay:${delay}s">
  <rect x="${p.x}" y="${p.y}" width="${cw}" height="${p.h}" rx="6" fill="${C.surface}" stroke="${C.lineInput}"/>
  <path d="M ${p.x} ${p.y + head} h ${cw}" stroke="${C.line}"/>
  <text x="${p.x + 8}" y="${p.y + 17}" font-family="${MONO}" font-size="12" font-weight="600" fill="${C.ink}">${esc(t.name)}</text>
  ${t.name.length * 7.3 + 64 < cw ? `<text x="${p.x + cw - 8}" y="${p.y + 17}" text-anchor="end" font-family="${MONO}" font-size="9" fill="${C.ink3}">${t.ncols} cols</text>` : ""}
  ${rows}
</g>`;

      // one line per foreign key row, from that row to the target's header; self-references stay as text
      t.rows.forEach((r, j) => {
        if (!r.to || r.to === t.name || !pos.has(r.to)) return;
        const q = pos.get(r.to), y1 = p.y + head + j * rh + 8, y2 = q.y + head / 2;
        let d;
        if (q.col === p.col) { const lx = p.x - 26 - (e % 3) * 6; d = `M ${p.x} ${y1} C ${lx} ${y1}, ${lx} ${y2}, ${q.x} ${y2}`; }
        else {
          const right = q.col > p.col, x1 = right ? p.x + cw : p.x, x2 = right ? q.x : q.x + cw, k = right ? 48 : -48;
          d = `M ${x1} ${y1} C ${x1 + k} ${y1}, ${x2 - k} ${y2}, ${x2} ${y2}`;
        }
        const at = (1.2 + e++ * 0.05).toFixed(2), c = hue(r.to);
        edges += `
<path class="edge" style="animation-delay:${at}s" d="${d}" fill="none" stroke="${c}" stroke-width="1.25" stroke-opacity=".6" pathLength="1"/>`;
        // a dot runs each line on a loop, toward the table it points at, as in docs/diagrams/architecture.svg
        const start = (3 + (e * 0.37) % 4).toFixed(2);
        flows += `
<g class="flow"><circle r="3" fill="${c}" opacity="0"><animateMotion path="${d}" dur="4s" begin="${start}s" repeatCount="indefinite" keyPoints="0;1;1" keyTimes="0;0.4;1" calcMode="linear"/><animate attributeName="opacity" values="0;1;1;0;0" keyTimes="0;0.05;0.35;0.4;1" dur="4s" begin="${start}s" repeatCount="indefinite"/></circle></g>`;
        // the ends go over the cards, so the crow's foot shows at the box edge
        ends += `
<path class="ends" style="animation-delay:${(+at + 0.6).toFixed(2)}s" d="${d}" fill="none" stroke="none" marker-start="url(#many)" marker-end="url(#one)"/>`;
      });
    }
  });

  const defs = `<defs>
  <marker id="many" viewBox="0 0 12 12" refX="11" refY="6" markerWidth="12" markerHeight="12" orient="auto-start-reverse" markerUnits="userSpaceOnUse"><path d="M 1 6 L 11 1 M 1 6 L 11 6 M 1 6 L 11 11" fill="none" stroke="${C.ink2}" stroke-width="1.25"/></marker>
  <marker id="one" viewBox="0 0 12 12" refX="11" refY="6" markerWidth="12" markerHeight="12" orient="auto" markerUnits="userSpaceOnUse"><path d="M 7 1 L 7 11" fill="none" stroke="${C.ink2}" stroke-width="1.5"/></marker>
</defs>`;
  const foot = `<line x1="${pad}" y1="${H - 40}" x2="${W - pad}" y2="${H - 40}" stroke="${C.line}"/>
<text x="${pad}" y="${H - 16}" font-family="${MONO}" font-size="10" fill="${C.ink2}">${e} foreign keys. Lines run from the many side to the one side: <tspan fill="${C.action}">employee</tspan>, <tspan fill="${C.ink2}">app_user</tspan>, <tspan fill="${C.ok}">other tables</tspan>. Every table also carries company_id.</text>
<text x="${W - pad}" y="${H - 16}" text-anchor="end" font-family="${MONO}" font-size="10" fill="${C.ink3}">From the migrated schema</text>`;
  const css = [
    ".card { animation: rise .45s ease-out both; }",
    "@keyframes rise { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }",
    ".edge { stroke-dasharray: 1; animation: draw .7s ease-in-out both; }",
    "@keyframes draw { from { stroke-dashoffset: 1; } to { stroke-dashoffset: 0; } }",
    ".ends { animation: show .3s ease-out both; }",
    "@keyframes show { from { opacity: 0; } to { opacity: 1; } }",
    "@media (prefers-reduced-motion: reduce) { .flow { display: none; } }",
  ].join("\n");
  return svg("erd", W, H, "HRMS entity-relationship diagram", tables.length + " tables and " + e + " foreign keys between them, grouped by area; company_id, on every table, is left out.", css, defs + edges + flows + cards + ends + foot);
}

mkdirSync(out, { recursive: true });
writeFileSync(join(out, "roadmap.svg"), roadmap());
writeFileSync(join(out, "data-model.svg"), dataModel());
writeFileSync(join(out, "erd.svg"), erd());
console.log("wrote roadmap.svg, data-model.svg and erd.svg to " + out);
