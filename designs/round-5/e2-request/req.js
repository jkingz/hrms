// Shared data for the E2 Request leave variations. Marisol plans Mon 19 – Fri 23 Jan 2026; Mon 19 Jan is a company holiday.
// views: default (filled in) · ?state=short (not enough days) | overlap (clashes with booked leave) | sent
const STATE = new URLSearchParams(location.search).get('state') || 'form';
const TYPES = [['Annual','25 days left'],['Sick','10 days left'],['Unpaid','No limit']];
const R = STATE==='overlap'
  ? {from:'Mon 22 Dec 2025', to:'Fri 2 Jan 2026', range:'22 Dec – 2 Jan', counted:8, notes:['Thu 25 Dec and Thu 1 Jan are holidays','Weekends aren\'t counted']}
  : {from:'Mon 19 Jan 2026', to:'Fri 23 Jan 2026', range:'19–23 Jan', counted:4, notes:['Mon 19 Jan is a company holiday, Martin Luther King Jr. Day','Weekends aren\'t counted']};
const BAL = STATE==='short' ? {now:2, of:'for 2026'} : {now:25, of:'for 2026 (20 + 5 carried over)'};
const after = BAL.now - R.counted;
const MSG = {
  short: `<div class="pmsg warn" role="alert"><b>You have 2 annual days left, and this needs 4</b><p>Choose fewer days, or send the 2 extra days as unpaid leave. Daniel decides either way.</p><a class="pbtn" href="#">Send 2 days as unpaid</a></div>`,
  overlap: `<div class="pmsg bad" role="alert"><b>You already have leave on 23–27 Dec</b><p>Change these dates so they don't overlap, or open your booked leave to change it.</p><a class="pbtn" href="#">Open 23–27 Dec</a></div>`
};
const summary = () => `<div class="sum"><div class="row"><span>Days counted</span><b>${R.counted} working days</b></div>
  <ul>${R.notes.map(n=>`<li>${n}</li>`).join('')}</ul>
  <div class="row bal"><span>Annual balance</span><b>${BAL.now} <span class="ar" aria-label="becomes">→</span> <span class="${after<0?'neg':''}">${after<0?'short by '+(-after):after}</span></b></div>
  <p class="of">${BAL.of}</p></div>`;
const SENT = `<div class="sent" role="status"><span class="okc"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" aria-hidden="true"><path d="M5 12l4 4 10-10"/></svg></span>
  <h1>Sent to Daniel Kim</h1><p>Annual leave, 19–23 Jan, 4 working days. You'll get a notification when he decides. Until then it's marked Pending, and you can cancel it.</p>
  <a class="pbtn pri" href="#">Back to home</a><a class="pbtn" href="#">See my requests</a></div>`;
const canSend = !['short','overlap'].includes(STATE);
const E2_CSS = `
  .ehead{display:flex;align-items:center;gap:8px;padding:12px 12px 4px}
  .ehead a{width:44px;height:44px;display:grid;place-items:center;color:var(--color-ink-2);text-decoration:none;font-size:22px;border-radius:var(--radius-md)}
  .ehead h1{font-size:var(--text-lg);line-height:var(--leading-lg);font-weight:600}
  .sum{background:var(--color-surface);border:1px solid var(--color-line);border-radius:var(--radius-lg);padding:14px 16px}
  .sum .row{display:flex;justify-content:space-between;align-items:baseline}
  .sum .row span{color:var(--color-ink-3);font-size:var(--text-sm)} .sum .row b{font-weight:600;font-size:var(--text-lg)}
  .sum ul{margin:6px 0 10px;padding-left:18px;color:var(--color-ink-2);font-size:var(--text-sm)}
  .sum .bal{border-top:1px solid var(--color-line-2);padding-top:10px}
  .sum .ar{color:var(--color-ink-3);font-weight:400;margin:0 2px}
  .sum .neg{color:var(--color-pending)}
  .sum .of{font-size:var(--text-xs);color:var(--color-ink-3);text-align:right}
  .pmsg{border-radius:var(--radius-lg);padding:14px 16px;display:grid;gap:8px}
  .pmsg b{font-weight:600} .pmsg p{color:var(--color-ink-2);font-size:var(--text-sm)}
  .pmsg.warn{background:var(--color-pending-tint);border:1px solid var(--color-pending-line)} .pmsg.warn b{color:var(--color-pending)}
  .pmsg.bad{background:var(--color-danger-tint);border:1px solid var(--color-danger-line)} .pmsg.bad b{color:var(--color-danger)}
  .pmsg .pbtn{min-height:44px;font-size:var(--text-md)}
  .who{font-size:var(--text-sm);color:var(--color-ink-3);text-align:center;margin-top:8px}
  .pfoot{position:fixed;left:0;right:0;bottom:0;background:var(--color-surface);border-top:1px solid var(--color-line);display:flex;justify-content:center}
  .pfoot div{width:100%;max-width:430px;padding:12px 20px calc(12px + env(safe-area-inset-bottom))}
  .pbtn[aria-disabled="true"]{background:var(--color-line-2);border-color:var(--color-line-2);color:var(--color-ink-3)}
  .sent{padding:48px 20px;display:grid;gap:12px;justify-items:center;text-align:center}
  .sent h1{font-size:var(--text-xl);line-height:var(--leading-xl);font-weight:600} .sent p{color:var(--color-ink-2)}
  .okc{width:48px;height:48px;border-radius:50%;background:var(--color-ok-tint);color:var(--color-ok);display:grid;place-items:center} .okc svg{width:24px;height:24px}
  .fld{display:flex;flex-direction:column;gap:6px;font-size:var(--text-sm);font-weight:500;color:var(--color-ink-2)}
  .fld input,.fld textarea{width:100%;min-width:0;font:inherit;font-size:16px;font-weight:400;color:var(--color-ink);height:44px;border:1px solid var(--color-line-input);border-radius:var(--radius-sm);padding:0 12px;background:var(--color-surface)}
  .fld textarea{height:auto;min-height:72px;padding:10px 12px}
  .fld input:focus,.fld textarea:focus{outline:2px solid var(--color-action);outline-offset:0;border-color:var(--color-action)}
  .fld [aria-invalid="true"]{border-color:var(--color-danger)}
  .types{display:grid;gap:8px}
  .ty{display:flex;align-items:center;gap:12px;min-height:56px;padding:0 16px;background:var(--color-surface);border:1px solid var(--color-line-input);border-radius:var(--radius-md);cursor:pointer}
  .ty input{width:20px;height:20px;accent-color:var(--color-action);margin:0}
  .ty b{font-weight:500} .ty small{margin-left:auto;color:var(--color-ink-3);font-size:var(--text-sm)}
  .ty:has(input:checked){border-color:var(--color-action);background:var(--color-action-tint);box-shadow:inset 0 0 0 1px var(--color-action)}`;
document.head.insertAdjacentHTML('beforeend',`<style>${E2_CSS}</style>`);
const typesHTML = (cur='Annual') => `<div class="types" role="radiogroup" aria-label="Type of leave">${TYPES.map(([t,n])=>`<label class="ty"><input type="radio" name="type" ${t===cur?'checked':''}><b>${t}</b><small>${n}</small></label>`).join('')}</div>`;
const footer = label => `<div class="pfoot"><div><a class="pbtn pri" href="?state=sent" ${canSend?'':'aria-disabled="true"'}>${label}</a><p class="who">Daniel Kim, your manager, approves this</p></div></div>`;
