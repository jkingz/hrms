// Shared fields and states for the S11 Add employee variations.
// views: default (filled in) · ?state=error (missing start date + email in use) | saved (invite link to copy)
const STATE = new URLSearchParams(location.search).get('state') || 'form';
const ERR = STATE==='error';
const inp = (label,val,o={}) => `<label class="fld ${o.cls||''}">${label}${o.opt?' <span class="opt">optional</span>':''}<input value="${val}" ${o.type?`type="${o.type}"`:''} ${o.err?`aria-invalid="true" aria-describedby="e-${o.id}"`:''} ${o.ph?`placeholder="${o.ph}"`:''}>${o.err?`<span class="ferr" id="e-${o.id}">${o.err}</span>`:o.hint?`<span class="fhint">${o.hint}</span>`:''}</label>`;
const sel = (label,opts,cur,o={}) => `<label class="fld ${o.cls||''}">${label}<select>${opts.map(x=>`<option ${x===cur?'selected':''}>${x}</option>`).join('')}</select>${o.hint?`<span class="fhint">${o.hint}</span>`:''}</label>`;
const seg = (legend,opts,cur) => `<fieldset class="fld"><legend>${legend}</legend><div class="segs">${opts.map(x=>`<label class="sg"><input type="radio" name="${legend}" ${x===cur?'checked':''}>${x}</label>`).join('')}</div></fieldset>`;
const F = {
  first: inp('First name','Ruth'),
  last: inp('Last name','Alvarez'),
  email: inp('Work email', ERR?'ruth@brightwell.co':'ruth.alvarez@brightwell.co',{type:'email',id:'email',
    err: ERR?'Ruth Chen in Sales already uses this email. Use a different one, or open Ruth Chen\'s profile':'',hint:'Ruth signs in with this'}),
  title: inp('Job title','Support Specialist'),
  dept: sel('Department',['Customer Support','Design','Logistics','Operations','Sales'],'Customer Support'),
  mgr: sel('Manager',['Sam Okafor','Daniel Kim','Lina Cho','Priya Nair','No manager'],'Sam Okafor',{hint:'Sam approves her leave'}),
  start: inp('Start date', ERR?'':'Mon 5 Jan 2026',{id:'start',ph:'e.g. 5 Jan 2026',err: ERR?'Add a start date. It sets when her leave and pay begin':''}),
  type: seg('Employment',['Full-time','Part-time','Contractor'],'Full-time'),
  pay: inp('Salary, per month','3,900.00',{hint:'USD'}),
  eff: inp('Pay starts', ERR?'':'Mon 5 Jan 2026',{hint:'Same as the start date unless you change it'})
};
const SAVED = `<div class="saved" role="status"><span class="okc"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" aria-hidden="true"><path d="M5 12l4 4 10-10"/></svg></span>
  <h2>Ruth Alvarez is added</h2><p>Copy her invite link and send it to her the way you usually do. It works until Sat 29 Nov.</p>
  <div class="linkrow"><input value="https://brightwell.hr/join/q4f8-ruth" readonly aria-label="Invite link for Ruth"><button class="btn pri">Copy link</button></div>
  <p class="meta">She sets a password, then adds her personal, bank and emergency details. Her submission comes to your inbox.</p>
  <div class="acts"><a class="btn" href="#">Open Ruth's profile</a><a class="btn" href="#">Add another person</a></div></div>`;
const FORM_CSS = `
  .fld{display:flex;flex-direction:column;gap:6px;font-size:var(--text-sm);font-weight:500;color:var(--color-ink-2);border:0;padding:0;margin:0;min-width:0}
  .fld legend{padding:0;margin-bottom:6px}
  .fld input,.fld select{font:inherit;font-size:var(--text-md);font-weight:400;color:var(--color-ink);height:var(--size-input);border:1px solid var(--color-line-input);border-radius:var(--radius-sm);padding:0 10px;background:var(--color-surface);width:100%}
  .fld input:focus,.fld select:focus{outline:2px solid var(--color-action);outline-offset:0;border-color:var(--color-action)}
  .fld [aria-invalid="true"]{border-color:var(--color-danger)}
  .opt{color:var(--color-ink-3);font-weight:400}
  .fhint{font-size:var(--text-xs);line-height:var(--leading-xs);color:var(--color-ink-3);font-weight:400}
  .ferr{font-size:var(--text-xs);line-height:var(--leading-xs);color:var(--color-danger);font-weight:500}
  .segs{display:flex;gap:6px}
  .sg{flex:1;display:flex;align-items:center;justify-content:center;gap:6px;height:var(--size-input);border:1px solid var(--color-line-input);border-radius:var(--radius-sm);color:var(--color-ink);cursor:pointer;font-weight:500}
  .sg input{position:absolute;opacity:0;width:1px;height:1px}
  .sg:has(input:checked){border-color:var(--color-action);background:var(--color-action-tint);color:var(--color-action);box-shadow:inset 0 0 0 1px var(--color-action)}
  .sg:has(input:focus-visible){outline:2px solid var(--color-action);outline-offset:2px}
  .alert{background:var(--color-danger-tint);border:1px solid var(--color-danger-line);color:var(--color-danger);border-radius:var(--radius-md);padding:12px 16px;font-size:var(--text-sm);font-weight:500}
  .saved{display:grid;gap:10px;justify-items:start}
  .saved h2{font-size:var(--text-xl);line-height:var(--leading-xl);font-weight:600}
  .saved p{color:var(--color-ink-2)}
  .okc{width:40px;height:40px;border-radius:50%;background:var(--color-ok-tint);color:var(--color-ok);display:grid;place-items:center}
  .okc svg{width:20px;height:20px}
  .linkrow{display:flex;gap:8px;width:100%;max-width:520px}
  .linkrow input{flex:1;font:inherit;height:var(--size-control);border:1px solid var(--color-line-input);border-radius:var(--radius-sm);padding:0 10px;background:var(--color-bg);color:var(--color-ink-2)}
  .saved .acts{display:flex;gap:8px;margin-top:6px}`;
