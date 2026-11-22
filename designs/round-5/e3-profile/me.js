// Shared data for the E3 My profile variations: Marisol's own record on her phone.
// views: default (1 change with HR) · ?state=editing (changing her address) | returned (work permit sent back) | sent
const STATE = new URLSearchParams(location.search).get('state') || 'view';
const EDIT = STATE==='editing', RET = STATE==='returned', SENT = STATE==='sent';
// section, [label, value, status: '' | 'pending' | 'returned' | 'hidden', sub]
const SECTIONS = [
  ['Personal',[['Mobile phone','+1 415 555 0247','pending','With HR since 20 Nov. Was +1 415 555 0182'],['Personal email','marisol.ortega@fastmail.com'],['Home address', EDIT?'2140 Larkin Street, Apt 4':'2140 Larkin Street, San Francisco, CA 94109', EDIT||SENT?'pending':'', EDIT?'Changing now':SENT?'Sent to HR just now':''],['Date of birth','9 Aug 1994']]],
  ['Emergency contact',[['Name','Lucía Ortega, sister'],['Phone','+1 650 555 0119']]],
  ['Bank and ID',[['Bank account','•••• 4412','hidden','Only you and HR can see this'],['Tax ID','•••–••–7730','hidden','']]],
  ['Documents',[['Work permit', RET?'Returned: photo is blurry':'Expires 15 Jan 2026', RET?'returned':'todo', RET?'"The expiry date can\'t be read. Please take it in daylight." Jordan Lee':'Upload the renewal'],['Passport','Expires 2031'],['Contract','Signed 10 Mar 2022']]]
];
const HR_OWNED = [['Job title','Operations Coordinator'],['Manager','Daniel Kim'],['Start date','14 Mar 2022']];
const statusChip = s => s==='todo'?'<span class="chip pending">To do</span>':s==='pending'?'<span class="chip">With HR</span>':s==='returned'?'<span class="chip danger">Returned</span>':'';
const E3_CSS = `
  .ehead{display:flex;align-items:center;gap:8px;padding:12px 12px 4px}
  .ehead a{width:44px;height:44px;display:grid;place-items:center;color:var(--color-ink-2);text-decoration:none;font-size:22px;border-radius:var(--radius-md)}
  .ehead h1{font-size:var(--text-lg);line-height:var(--leading-lg);font-weight:600}
  .me{display:flex;gap:12px;align-items:center;padding:8px 20px 0}
  .me .av{width:56px;height:56px;font-size:18px;border-radius:var(--radius-lg)}
  .me h2{font-size:var(--text-xl);line-height:var(--leading-xl);font-weight:600} .me p{color:var(--color-ink-2);font-size:var(--text-sm)}
  .mask{letter-spacing:.14em;color:var(--color-ink-2)}
  .fv{font-weight:500;overflow-wrap:anywhere} .fl{font-size:var(--text-xs);color:var(--color-ink-3)}
  .fsub{display:block;font-size:var(--text-xs);line-height:var(--leading-xs);color:var(--color-ink-3);margin-top:2px}
  .fsub.p{color:var(--color-pending)} .fsub.r{color:var(--color-danger)}
  .fld{display:flex;flex-direction:column;gap:6px;font-size:var(--text-sm);font-weight:500;color:var(--color-ink-2)}
  .fld input{width:100%;min-width:0;font:inherit;font-size:16px;font-weight:400;color:var(--color-ink);height:44px;border:1px solid var(--color-line-input);border-radius:var(--radius-sm);padding:0 12px;background:var(--color-surface)}
  .fld input:focus{outline:2px solid var(--color-action);outline-offset:0;border-color:var(--color-action)}
  .fld input:disabled{background:var(--color-bg);color:var(--color-ink-3)}
  .hint{font-size:var(--text-xs);color:var(--color-ink-3);font-weight:400}
  .pfoot{position:fixed;left:0;right:0;bottom:0;background:var(--color-surface);border-top:1px solid var(--color-line);display:flex;justify-content:center;z-index:5}
  .pfoot > div{width:100%;max-width:430px;padding:12px 20px calc(12px + env(safe-area-inset-bottom));display:grid;gap:8px}
  .okbar{background:var(--color-ok-tint);color:var(--color-ok);border-radius:var(--radius-lg);padding:12px 16px;font-size:var(--text-sm);font-weight:500}
  .hrowned{font-size:var(--text-xs);color:var(--color-ink-3);padding:10px 16px}`;
document.head.insertAdjacentHTML('beforeend',`<style>${E3_CSS}</style>`);
const meHead = `<div class="me"><span class="av" aria-hidden="true">MO</span><div><h2>Marisol Ortega</h2><p>Operations Coordinator · Operations</p></div></div>`;
const valueHTML = ([l,v,s,sub]) => `${s==='hidden'?`<span class="fv mask" role="img" aria-label="Hidden, ends in ${v.slice(-4)}">${v}</span>`:`<span class="fv">${v}</span>`}${sub?`<span class="fsub ${s==='todo'?'p':s==='returned'?'r':''}">${sub}</span>`:''}`;
const addressForm = `<div style="display:grid;gap:12px"><label class="fld">Street<input value="2140 Larkin Street, Apt 4"></label><div style="display:grid;grid-template-columns:2fr 1fr;gap:12px"><label class="fld">City<input value="San Francisco"></label><label class="fld">ZIP<input value="94109" inputmode="numeric"></label></div><p class="hint">HR checks address changes before they're on your record. Payroll uses the approved one.</p></div>`;
// tab bar from E1 (kept here so the profile screens stand alone)
function tabbar(cur){const I={Home:'<path d="M3 11l9-7 9 7v9H3z"/>',Leave:'<rect x="3.5" y="5" width="17" height="15" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/>',Profile:'<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4.4 3.6-8 8-8s8 3.6 8 8"/>',Notifications:'<path d="M6 16V11a6 6 0 1112 0v5l2 2H4zM10 20a2 2 0 004 0"/>'};
 return `<div class="tabbar"><nav aria-label="Main">${Object.keys(I).map(k=>`<a href="#" ${k===cur?'aria-current="page"':''}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">${I[k]}</svg>${k}</a>`).join('')}</nav></div>`}
