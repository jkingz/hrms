// Shared data for the S12 Review submission variations: Ana Petrova's completed profile, submitted 21 Nov.
// views: default · ?state=returning (one field sent back, note required) | error (approve failed) | done
const STATE = new URLSearchParams(location.search).get('state') || 'review';
// id, section, label, before ('' = new), after, flags
const FIELDS = [
  ['dob','Personal','Date of birth','','3 Jun 1996'],
  ['pemail','Personal','Personal email','','ana.petrova@proton.me'],
  ['mobile','Personal','Mobile phone','','+1 628 555 0148'],
  ['address','Personal','Home address','','455 Valencia Street, Apt 3, San Francisco, CA 94103'],
  ['ename','Emergency contact','Name','','Ilya Petrov, partner'],
  ['ephone','Emergency contact','Phone','','+1 628 555 0163'],
  ['taxid','ID','Tax ID','','•••–••–2208',{hidden:'Hidden, ends in 2208'}],
  ['passport','Documents','Passport','','passport-scan.pdf · 1.2 MB',{doc:true,sub:'Expires 14 Aug 2031'}],
  ['contract','Documents','Signed contract','','contract-signed.pdf · 340 KB',{doc:true,sub:'Signed 15 Nov 2025'}]
];
const MISSING = 'Bank account not added yet. Ana can add it later; it stays a payroll flag until she does.';
const RETURNED = STATE==='returning' ? new Set(['passport']) : new Set();
const RET_NOTE = 'The photo page is cut off at the bottom. Please upload a scan that shows the whole page.';
const SUBMITTED = 'Submitted by Ana from her phone on Fri 21 Nov at 18:42';
const ERRMSG = "Couldn't approve: the connection dropped. Nothing was changed. Select Approve to try again.";
const nApprove = () => FIELDS.length - RETURNED.size;
const approveLabel = () => RETURNED.size ? `Approve ${nApprove()}, return ${RETURNED.size}` : `Approve all ${FIELDS.length}`;
const eye = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" aria-hidden="true"><path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>';
const docIcon = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M6 3h9l4 4v14H6zM14 3v5h5"/></svg>';
const value = f => f[5]&&f[5].hidden ? `<span class="mask" role="img" aria-label="${f[5].hidden}">${f[4]}</span><button class="reveal" type="button" aria-label="Reveal tax ID. Your name is logged">${eye}Reveal</button>`
  : f[5]&&f[5].doc ? `<a class="doc" href="#">${docIcon}${f[4]}</a>` : f[4];
const DONE_HTML = `<div class="done" role="status"><h2>Ana's profile is approved</h2><p>9 fields are now part of her record, each logged as submitted by Ana and approved by you. Her profile is 92% complete: only the bank account is missing.</p><div class="acts"><a class="btn pri" href="#">Back to inbox</a><a class="btn" href="#">Open Ana's profile</a><button class="btn">Ask Ana for her bank account</button></div></div>`;
