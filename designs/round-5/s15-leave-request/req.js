// Shared pieces for the S15 Leave request detail variations (needs ../leave-data.js first).
// views: default (pending with the manager; HR can decide) · ?state=override (editing dates) | approved | error
const OV = STATE==='override', AP = STATE==='approved', ER = STATE==='error';
const days = OV ? 3 : REQ.days, after = REQ.from - days;
const DATES = OV ? 'Mon 15 – Wed 17 Dec' : REQ.dates;
const balance = () => `<div class="bal"><div class="balrow"><span class="k">Annual balance</span><span class="v">${REQ.from} <span class="arrow" aria-label="becomes">→</span> ${after} day${after===1?'':'s'}</span></div>
  <div class="track" aria-hidden="true"><span class="used" style="width:${(REQ.allowance-REQ.from)/REQ.allowance*100}%"></span><span class="this" style="width:${days/REQ.allowance*100}%"></span></div>
  <div class="meta">${REQ.allowance-REQ.from} used · ${days} in this request · ${after} left of ${REQ.allowance} for 2025</div></div>`;
const week = () => {const ds=['Mon 15','Tue 16','Wed 17','Thu 18','Fri 19'];
  const rows=[['Tom Becker',ds.map((_,i)=>OV?(i<3?'me':''):'me')],['Sam Okafor',['','','ap','ap','']],['Marisol Ortega',['','','','','']],['Lina Cho',['','','','','']]];
  return `<div class="wk" role="img" aria-label="${REQ.overlap}"><span></span>${ds.map(d=>`<span class="d">${d}</span>`).join('')}${rows.map(([n,c])=>`<span class="p">${n}</span>${c.map(x=>`<i class="${x}"></i>`).join('')}`).join('')}</div>
  <div class="legend"><span><i class="me"></i>This request</span><span><i class="ap"></i>Approved leave</span></div>`};
const history = () => `<ol class="hist">${(AP?[['Approved by Jordan Lee (HR)','Today at 10:14. Daniel Kim was told in his inbox'],...REQ.history]:REQ.history).map(([a,b])=>`<li><b>${a}</b><small>${b}</small></li>`).join('')}</ol>`;
const waiting = () => AP ? `<p class="okn">Approved. Tom's balance is now ${after} days, and he was notified.</p>`
  : `<p class="wait">Waiting for <b>${REQ.mgr}</b>, Tom's manager, since 22 Nov. You can decide instead. Daniel will see that you did.</p>`;
const overrideForm = () => `<div class="ovf"><div class="two"><label class="fld">First day<input value="Mon 15 Dec 2025"></label><label class="fld">Last day<input value="Wed 17 Dec 2025"></label></div>
  <label class="fld">Why you're changing it<textarea>Agreed with Tom by phone: 3 days, so the team isn't short on 18 Dec.</textarea><span class="fhint">Tom and Daniel see this note. The change is logged in Tom's history</span></label></div>`;
const actions = () => AP ? `<button class="btn">Cancel this leave…</button>`
  : OV ? `<button class="btn">Cancel</button><button class="btn pri">Save change and approve</button>`
  : `<button class="btn">Edit dates</button><button class="btn">Decline…</button><button class="btn pri">Approve <kbd>A</kbd></button>`;
const errLine = () => ER ? `<p class="err" role="alert">Couldn't approve: the connection dropped. Nothing was changed. Select Approve to try again.</p>` : '';
const REQ_CSS = `
  .bal .balrow{display:flex;justify-content:space-between;align-items:baseline}
  .bal .k{font-size:var(--text-sm);color:var(--color-ink-3)} .bal .v{font-size:var(--text-lg);font-weight:600}
  .arrow{color:var(--color-ink-3);margin:0 4px;font-weight:400}
  .track{display:flex;height:8px;border-radius:8px;background:var(--color-line-2);overflow:hidden;margin:8px 0 6px}
  .track .used{background:var(--color-ink-3)} .track .this{background:var(--color-action)}
  .wk{display:grid;grid-template-columns:120px repeat(5,1fr);gap:3px;font-size:var(--text-xs);line-height:var(--leading-xs)}
  .wk .d{color:var(--color-ink-3);text-align:center} .wk .p{color:var(--color-ink-2);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .wk i{display:block;height:18px;border-radius:var(--radius-xs);background:var(--color-surface);border:1px solid var(--color-line-2)}
  i.me{background:var(--color-action);border-color:var(--color-action)} i.ap{background:var(--color-ink-2);border-color:var(--color-ink-2)}
  .legend{display:flex;gap:12px;margin-top:8px;font-size:var(--text-xs);color:var(--color-ink-3)}
  .legend i{display:inline-block;width:10px;height:10px;border-radius:2px;margin-right:4px;vertical-align:-1px}
  .ovl{font-size:var(--text-sm);color:var(--color-pending);margin-top:8px;font-weight:500}
  .hist{list-style:none;margin:0;padding:0}
  .hist li{position:relative;padding:0 0 14px 20px}
  .hist li::before{content:"";position:absolute;left:0;top:5px;width:8px;height:8px;border-radius:50%;border:2px solid var(--color-ink-3);background:var(--color-surface)}
  .hist li:first-child::before{background:var(--color-action);border-color:var(--color-action)}
  .hist li:not(:last-child)::after{content:"";position:absolute;left:5px;top:18px;bottom:0;width:2px;background:var(--color-line)}
  .hist b{font-weight:500} .hist small{display:block;color:var(--color-ink-3);font-size:var(--text-xs);line-height:var(--leading-xs)}
  .wait{background:var(--color-bg);border-radius:var(--radius-md);padding:10px 14px;font-size:var(--text-sm);color:var(--color-ink-2)} .wait b{font-weight:600;color:var(--color-ink)}
  .okn{background:var(--color-ok-tint);color:var(--color-ok);border-radius:var(--radius-md);padding:10px 14px;font-size:var(--text-sm);font-weight:500}
  .fld{display:flex;flex-direction:column;gap:6px;font-size:var(--text-sm);font-weight:500;color:var(--color-ink-2)}
  .fld input,.fld textarea{font:inherit;font-weight:400;color:var(--color-ink);border:1px solid var(--color-line-input);border-radius:var(--radius-sm);padding:0 10px;height:var(--size-input);background:var(--color-surface)}
  .fld textarea{height:auto;min-height:60px;padding:8px 10px}
  .fld input:focus,.fld textarea:focus{outline:2px solid var(--color-action);outline-offset:0;border-color:var(--color-action)}
  .fhint{font-size:var(--text-xs);line-height:var(--leading-xs);color:var(--color-ink-3);font-weight:400}
  .ovf{display:grid;gap:12px;background:var(--color-action-tint);border:1px solid var(--color-action-line);border-radius:var(--radius-md);padding:14px}
  .two{display:grid;grid-template-columns:1fr 1fr;gap:12px}
  .err{color:var(--color-danger);font-size:var(--text-sm);font-weight:500}
  .h3{font-size:var(--text-sm);font-weight:500;color:var(--color-ink-3);margin:0 0 8px}`;
document.head.insertAdjacentHTML('beforeend',`<style>${REQ_CSS}</style>`);
