// Shared data for the S16 Payroll readiness variations. Period: November 2025 (1–30 Nov), closes in 8 days.
// views: default (2 flags) · ?state=clean (no flags) | confirm (export with flags) | exported | changed (1 change since export)
const STATE = new URLSearchParams(location.search).get('state') || 'flags';
const CLEAN = STATE==='clean', EXPORTED = STATE==='exported'||STATE==='changed';
const PERIOD = {name:'November 2025', range:'1–30 Nov', closes:'Sun 30 Nov, in 8 days', rows:43, last:'October, exported by you on 31 Oct · 42 rows'};
// flags: who, problem, fix label
const FLAGS = CLEAN ? [] : [
  ['Ana Petrova','No bank account. She started on 17 Nov and hasn\'t added it','Ask Ana'],
  ['Sam Okafor','Bank account removed on 19 Nov. No new one added','Ask Sam']
];
// change groups: key, title, items [who, what, detail]
const CHANGES = [
  ['pay','Pay changes',[['Daniel Kim','7,000.00 → 7,200.00','From 1 Nov. Set by you on 28 Oct'],['Leo Martins','3,900.00 → 4,100.00','From 1 Nov. Set by you on 30 Oct'],['Omar Haddad','3,500.00 → 3,700.00','From 15 Nov. Set by you on 12 Nov']]],
  ['new','New hires',[['Ana Petrova','Started 17 Nov','USD 3,900.00 per month · Support Specialist']]],
  ['leave','Leavers',[['Ben Hart','Last day 28 Nov','4 unused annual days · Driver']]],
  ['unpaid','Unpaid leave',[['Tom Becker','2 days','Mon 10 – Tue 11 Nov. Approved by Daniel Kim']]],
  ['back','Back-dated',[['Lina Cho','3,600.00 → 3,800.00 from 1 Oct','Set on 18 Nov. October was already exported, so this is an adjustment']]]
];
const NEXT = 'Marisol Ortega\'s raise to 4,850.00 starts 1 Dec, so it goes in the December export';
const SINCE = ['Tom Becker','Unpaid leave changed from 2 days to 1 day','By Daniel Kim, today at 09:12'];
const nChanges = CHANGES.reduce((a,c)=>a+c[2].length,0);
const exportBtn = () => EXPORTED ? (STATE==='changed'?`<button class="btn pri">Export again</button>`:`<button class="btn edit">Download again</button>`)
  : `<button class="btn pri" data-export>Export CSV · ${PERIOD.rows} rows</button>`;
const exportedNote = () => STATE==='changed'
  ? `<div class="since" role="status"><b>1 change since you exported on 22 Nov</b><span>${SINCE[0]}: ${SINCE[1]}. ${SINCE[2]}</span></div>`
  : STATE==='exported' ? `<div class="okn" role="status"><b>Exported today at 10:21</b><span>november-2025.csv · ${PERIOD.rows} rows · saved in Export history. Changes after this show up here</span></div>` : '';
const DIALOG = `<dialog class="dlg" data-dlg aria-labelledby="dh"><h2 id="dh">Export with 2 flags?</h2><p>These rows will have an empty bank account column:</p>
  <ul>${['Ana Petrova','Sam Okafor'].map(n=>`<li>${n}</li>`).join('')}</ul><p>You can export again after they're fixed. Each export is kept in Export history.</p>
  <form method="dialog" class="dacts"><button class="btn">Go back and fix</button><button class="btn pri">Export anyway</button></form></dialog>`;
const PAY_CSS = `
  .flag{display:grid;grid-template-columns:32px minmax(0,1fr) auto;gap:12px;align-items:center;padding:10px 0;border-top:1px solid var(--color-pending-line)}
  .flag:first-of-type{border-top:0}
  .flag b{font-weight:500;display:block} .flag small{color:var(--color-pending);font-size:var(--text-xs);line-height:var(--leading-xs)}
  .flags{background:var(--color-pending-tint);border:1px solid var(--color-pending-line);border-radius:var(--radius-md);padding:8px 16px}
  .flags h3{font-size:var(--text-sm);font-weight:600;color:var(--color-pending);padding:6px 0 2px}
  .clean{background:var(--color-ok-tint);color:var(--color-ok);border-radius:var(--radius-md);padding:12px 16px;font-weight:500}
  .okn,.since{border-radius:var(--radius-md);padding:12px 16px;display:grid;gap:2px}
  .okn{background:var(--color-ok-tint);color:var(--color-ok)} .okn span{color:var(--color-ink-2);font-size:var(--text-sm)}
  .since{background:var(--color-pending-tint);border:1px solid var(--color-pending-line);color:var(--color-pending)} .since span{color:var(--color-ink-2);font-size:var(--text-sm)}
  .chg{display:grid;grid-template-columns:32px 160px minmax(0,1fr);gap:12px;align-items:center;padding:10px 0;border-top:1px solid var(--color-line-2)}
  .chg b{font-weight:500} .chg .w{font-weight:600} .chg small{display:block;color:var(--color-ink-3);font-size:var(--text-xs);line-height:var(--leading-xs)}
  .next{font-size:var(--text-sm);color:var(--color-ink-3)}
  .dlg{border:1px solid var(--color-line);border-radius:var(--radius-lg);padding:20px 24px;width:420px;color:var(--color-ink);box-shadow:var(--shadow-dialog)}
  .dlg::backdrop{background:rgba(20,28,41,.35)} .dlg h2{font-size:var(--text-lg);line-height:var(--leading-lg);margin:0 0 8px}
  .dlg p{color:var(--color-ink-2);margin:0 0 8px} .dlg ul{margin:0 0 12px;padding-left:20px}
  .dacts{display:flex;gap:8px;justify-content:flex-end;margin-top:8px}`;
const av = n => `<span class="av" aria-hidden="true">${n.split(' ').map(x=>x[0]).join('')}</span>`;
function payInit(){
  document.head.insertAdjacentHTML('beforeend',`<style>${PAY_CSS}</style>`);
  document.body.insertAdjacentHTML('beforeend',DIALOG);
  const d=document.querySelector('[data-dlg]');
  document.addEventListener('click',e=>{if(e.target.closest('[data-export]')&&FLAGS.length)d.showModal()});
  if(STATE==='confirm')d.showModal();
}
