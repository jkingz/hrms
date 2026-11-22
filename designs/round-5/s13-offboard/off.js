// Shared data for the S13 Offboard variations: Lina Cho, Logistics Lead, resigning. She manages 3 people.
// views: default · ?state=blocked (reports not reassigned) | confirm (dialog open) | done (scheduled, can cancel until last day)
const STATE = new URLSearchParams(location.search).get('state') || 'form';
const BLOCKED = STATE==='blocked';
const P = {name:'Lina Cho', first:'Lina', title:'Logistics Lead', dept:'Logistics', mgr:'Daniel Kim', since:'2 Feb 2021', ini:'LC'};
const LAST = 'Fri 19 Dec 2025', DELETE = '19 Dec 2032';
const REPORTS = [['Omar Haddad','Warehouse Lead'],['Ben Hart','Driver · leaving 28 Nov'],['Leo Brandt','Account Manager · starts 1 Dec']];
const MGRS = ['Choose a manager','Daniel Kim','Omar Haddad','Sam Okafor','Priya Nair','No manager (requests come to you)'];
const field = {
  last: `<label class="fld">Last working day<input value="${LAST}"><span class="fhint">Her login keeps working until the end of this day</span></label>`,
  reason: `<label class="fld">Reason<select><option>Resigned</option><option>Contract ended</option><option>Dismissed</option><option>Retired</option><option>Other</option></select><span class="fhint">Only HR sees this</span></label>`,
  note: `<label class="fld">Note <span class="opt">optional</span><input placeholder="For your records" value="Moving to Portland. Gave notice on 21 Nov"></label>`
};
const reassign = (cls='') => REPORTS.map(([n,t],i)=>`<div class="rep ${cls}"><span class="av" aria-hidden="true">${n.split(' ').map(x=>x[0]).join('')}</span><span class="who"><b>${n}</b><small>${t}</small></span>
  <select aria-label="New manager for ${n}" ${BLOCKED&&i>0?'aria-invalid="true"':''}>${MGRS.map((m,j)=>`<option ${(BLOCKED?(i===0&&j===1):j===1)?'selected':''}>${m}</option>`).join('')}</select></div>`).join('');
const LEAVE = {left:'7 of 20 annual days', note:'Listed in the December payroll export so your payroll provider can settle them', after:'Her approved leave on 22–23 Dec is after her last day and will be cancelled'};
const PENDING = '1 leave request waiting for Lina (Omar Haddad, 5–9 Jan) moves to his new manager';
const BLOCK_MSG = 'Choose a new manager for Ben Hart and Leo Brandt before you confirm. Their leave requests need someone to approve them.';
const DIALOG = `<dialog class="dlg" data-dlg aria-labelledby="dlg-h"><h2 id="dlg-h">Offboard Lina Cho on 19 Dec?</h2>
  <ul><li>Her login stops working at the end of Fri 19 Dec</li><li>Omar, Ben and Leo will report to Daniel Kim</li><li>Her leave on 22–23 Dec is cancelled</li></ul>
  <p>You can cancel this until 19 Dec. After that her record is read-only.</p>
  <form method="dialog" class="dacts"><button class="btn">Go back</button><button class="btn danger">Offboard Lina</button></form></dialog>`;
const DONE = `<div class="done" role="status"><h2>Lina's offboarding is scheduled for 19 Dec</h2><p>Omar Haddad, Ben Hart and Leo Brandt now report to Daniel Kim. Her login stops at the end of 19 Dec, and her record will be read-only from then.</p>
  <div class="acts"><a class="btn" href="#">Back to Lina's profile</a><button class="btn">Cancel offboarding</button></div></div>`;
const OFF_CSS = `
  .fld{display:flex;flex-direction:column;gap:6px;font-size:var(--text-sm);font-weight:500;color:var(--color-ink-2);min-width:0}
  .fld input,.fld select,.rep select{font:inherit;font-size:var(--text-md);font-weight:400;color:var(--color-ink);height:var(--size-input);border:1px solid var(--color-line-input);border-radius:var(--radius-sm);padding:0 10px;background:var(--color-surface);width:100%}
  input:focus,select:focus{outline:2px solid var(--color-action);outline-offset:0;border-color:var(--color-action)}
  [aria-invalid="true"]{border-color:var(--color-danger)!important}
  .opt{color:var(--color-ink-3);font-weight:400}
  .fhint{font-size:var(--text-xs);line-height:var(--leading-xs);color:var(--color-ink-3);font-weight:400}
  .rep{display:grid;grid-template-columns:32px minmax(0,1fr) 240px;gap:12px;align-items:center;padding:8px 0;border-top:1px solid var(--color-line-2)}
  .rep:first-child{border-top:0}
  .rep .who b{font-weight:500;display:block}.rep .who small{color:var(--color-ink-3);font-size:var(--text-xs)}
  .alert{background:var(--color-danger-tint);border:1px solid var(--color-danger-line);color:var(--color-danger);border-radius:var(--radius-md);padding:12px 16px;font-size:var(--text-sm);font-weight:500}
  .btn.danger{background:var(--color-danger);border-color:var(--color-danger);color:#fff}
  .btn.danger:hover{background:#9A1E14}
  .btn[aria-disabled="true"]{background:var(--color-surface);border-color:var(--color-line);color:var(--color-ink-3);cursor:not-allowed}
  .dlg{border:1px solid var(--color-line);border-radius:var(--radius-lg);padding:20px 24px;width:420px;color:var(--color-ink);box-shadow:var(--shadow-dialog)}
  .dlg::backdrop{background:rgba(20,28,41,.35)}
  .dlg h2{font-size:var(--text-lg);line-height:var(--leading-lg);margin:0 0 12px}
  .dlg ul{margin:0 0 12px;padding-left:20px;color:var(--color-ink-2)} .dlg li{margin:4px 0}
  .dlg p{color:var(--color-ink-3);font-size:var(--text-sm);margin:0 0 16px}
  .dacts{display:flex;gap:8px;justify-content:flex-end}
  .done{padding:24px}
  .done h2{font-size:var(--text-xl);line-height:var(--leading-xl);font-weight:600;margin-bottom:6px}
  .done p{color:var(--color-ink-2);max-width:560px}
  .done .acts{display:flex;gap:8px;margin-top:16px}`;
function offInit(){
  document.head.insertAdjacentHTML('beforeend',`<style>${OFF_CSS}</style>`);
  document.body.insertAdjacentHTML('beforeend',DIALOG);
  const d=document.querySelector('[data-dlg]');
  document.addEventListener('click',e=>{if(e.target.closest('[data-confirm]')&&!BLOCKED)d.showModal()});
  if(STATE==='confirm')d.showModal();
}
