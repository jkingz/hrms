// Shared demo data and non-review states for the S5 CSV import variations.
// views: default = file read, columns matched, rows reviewed · ?state=empty | loading | error | done
const STATE = new URLSearchParams(location.search).get('state') || 'review';
const FILE = {name:'staff-2025.csv', rows:47, ready:43, problems:4};
const FIELDS = ['Name','Work email','Job title','Department','Manager','Start date','Salary, monthly','Employment type','Mobile phone','Personal email','Date of birth',"Don't import"];
// [csv column, matched field, status: auto | check | skip, note when it needs a look]
const COLS = [
  ['Full name','Name','auto'],
  ['Email','Work email','auto'],
  ['Title','Job title','auto'],
  ['Dept','Department','auto'],
  ['Reports to','Manager','auto'],
  ['Start','Start date','check','Dates like 03/04/2022 could be 3 Apr or 4 Mar. Read as day/month, because row 7 has 31/01/2021'],
  ['Monthly pay','Salary, monthly','auto'],
  ['Type','Employment type','check','FT, PT and Contract will become Full-time, Part-time and Contractor'],
  ['Mobile','Mobile phone','auto'],
  ['Notes',"Don't import",'skip','No matching field. Notes stay in your spreadsheet']
];
// row number, values in COLS order (first 9), problem: [column index, message, quick fix label]
const ROWS = [
  [2,['Marisol Ortega','marisol@brightwell.co','Operations Coordinator','Operations','Daniel Kim','14/03/2022','4,500.00','FT','+1 415 555 0182']],
  [3,['Daniel Kim','daniel@brightwell.co','Head of Operations','Operations','','02/05/2019','7,200.00','FT','+1 415 555 0140']],
  [7,['Priya Nair','priya@brightwell.co','Product Designer','Design','','31/01/2021','5,600.00','FT','+1 628 555 0101']],
  [8,['Leo Martins','leo@brightwell.co','Designer','Design','Priya Nair','09/09/2024','4,100.00','FT','+1 628 555 0177']],
  [12,['Hana Ito','','Support Specialist','Customer Support','Sam Okafor','01/08/2023','3,900.00','PT','+1 510 555 0123'],[1,'Work email is missing. Each person needs one to sign in','']],
  [19,['Leo Brandt','leo@brightwell.co','Account Manager','Sales','Lina Cho','01/12/2025','4,800.00','FT','+1 415 555 0166'],[1,'Same work email as row 8, Leo Martins','']],
  [31,['Omar Haddad','omar@brightwell.co','Warehouse Lead','Logistics','Lina Cho','31/02/2023','3,700.00','FT','+1 510 555 0190'],[5,'31 Feb 2023 isn\'t a date','']],
  [40,['Tom Becker','tom@brightwell.co','Operations Analyst','Operations','D. Kim','06/06/2023','4,300.00','FT','+1 415 555 0151'],[4,'No one called D. Kim in this file','Use Daniel Kim']]
];
const PROBLEMS = ROWS.filter(r=>r[2]);

const check='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" aria-hidden="true"><path d="M5 12l4 4 10-10"/></svg>';
const upIcon='<svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="M12 16V4M7 9l5-5 5 5M4 16v4h16v-4"/></svg>';

// Empty, loading, error and done look the same in every variation; only the review differs.
function otherState(){
  if(STATE==='empty') return `<div class="st"><div class="drop">${upIcon}<h2>Upload your staff spreadsheet</h2><p>Save it as a CSV file first, up to 10 MB. Columns are matched for you, and you check them before anything imports.</p><div class="acts"><button class="btn pri">Choose a CSV file</button><a class="btn" href="#">Download template</a></div><p class="meta">Or drag the file here</p></div><p class="alt">No spreadsheet? <a class="link" href="#">Add people one by one</a></p></div>`;
  if(STATE==='loading') return `<div class="st" aria-busy="true"><div class="drop"><h2>Reading ${FILE.name}</h2><p>Found 31 rows so far. This takes a few seconds.</p><div class="prog"><span style="width:62%"></span></div></div></div>`;
  if(STATE==='error') return `<div class="st"><div class="drop bad" role="alert"><h2>staff-2025.xlsx isn't a CSV file</h2><p>In your spreadsheet app, choose File, then Save as or Download, then CSV. Upload that file here. Nothing was imported.</p><div class="acts"><button class="btn pri">Choose a CSV file</button><a class="btn" href="#">Download template</a></div></div></div>`;
  if(STATE==='done') return `<div class="st"><div class="drop ok" role="status"><span class="okc">${check}</span><h2>43 people imported</h2><p>Their records are in People, marked "Imported from your spreadsheet" in each history. The 4 rows with problems are waiting in your inbox, so you can fix them any time.</p><div class="acts"><a class="btn pri" href="#">Invite your team</a><a class="btn" href="#">Fix 4 rows now</a><a class="btn" href="#">Open People</a></div></div></div>`;
  return '';
}
const STATE_CSS = `
  .st{max-width:640px;margin:48px auto}
  .drop{background:var(--color-surface);border:1.5px dashed var(--color-line-input);border-radius:var(--radius-lg);padding:40px;text-align:center;display:grid;justify-items:center;gap:8px}
  .drop svg{color:var(--color-ink-3)}
  .drop h2{font-size:var(--text-lg);line-height:var(--leading-lg);font-weight:600}
  .drop p{color:var(--color-ink-2);max-width:460px}
  .drop .acts{display:flex;gap:8px;margin-top:8px}
  .drop.bad{border:1px solid var(--color-danger-line);background:var(--color-danger-tint)}
  .drop.bad h2{color:var(--color-danger)}
  .drop.ok{border:1px solid var(--color-line)}
  .okc{width:40px;height:40px;border-radius:50%;background:var(--color-ok-tint);color:var(--color-ok);display:grid;place-items:center}
  .okc svg{width:20px;height:20px}
  .prog{width:280px;height:6px;border-radius:6px;background:var(--color-line-2);overflow:hidden;margin-top:8px}
  .prog span{display:block;height:100%;background:var(--color-action)}
  .alt{text-align:center;margin-top:16px;color:var(--color-ink-3)}`;
