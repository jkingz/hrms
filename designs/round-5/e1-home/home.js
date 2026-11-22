// Shared data and tab bar for the E1 Employee home variations. Marisol Ortega on her phone, Sat 22 Nov 2025.
// views: default (1 task) · ?state=empty (no tasks) | returned (her upload was sent back with a note)
const STATE = new URLSearchParams(location.search).get('state') || 'task';
const ME = {first:'Marisol', ini:'MO'};
const TASK = STATE==='empty' ? null : STATE==='returned'
  ? {title:'Upload your work permit again', body:'"The photo is blurry, so the expiry date can\'t be read. Please take it in daylight." Jordan Lee, HR', cta:'Upload again', when:'Returned today'}
  : {title:'Upload your work permit renewal', body:'Your current permit expires on Thu 15 Jan 2026, in 54 days. Jordan Lee in HR asked for the new one.', cta:'Upload renewal', when:'Asked today'};
const BAL = [['Annual',12,20,'3 more booked for 23–27 Dec'],['Sick',8,10,'']];
const REQS = [['23–27 Dec','Annual · 3 working days','ok','Approved','By Daniel Kim on 12 Nov'],['New mobile number','+1 415 555 0247','pending','With HR','Sent 20 Nov']];
const HOLS = [['Thu 27 Nov','Thanksgiving'],['Fri 28 Nov','Day after Thanksgiving'],['Thu 25 Dec','Christmas Day']];
const tabbar = cur => {const I={Home:'<path d="M3 11l9-7 9 7v9H3z"/>',Leave:'<rect x="3.5" y="5" width="17" height="15" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/>',Profile:'<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4.4 3.6-8 8-8s8 3.6 8 8"/>',Notifications:'<path d="M6 16V11a6 6 0 1112 0v5l2 2H4zM10 20a2 2 0 004 0"/>'};
  return `<div class="tabbar"><nav aria-label="Main">${Object.keys(I).map(k=>`<a href="#" ${k===cur?'aria-current="page"':''}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">${I[k]}</svg>${k}${k==='Notifications'?'<span class="dot" aria-label="1 new"></span>':''}</a>`).join('')}</nav></div>`};
const companyTop = `<div class="ptop"><div class="co"><span aria-hidden="true">BC</span>Brightwell Co.</div><span class="av me" aria-label="Marisol Ortega">MO</span></div>`;
const taskHTML = () => TASK ? `<div class="task"><span class="from">${TASK.when}</span><b>${TASK.title}</b><p>${TASK.body}</p><a class="pbtn pri" href="#">${TASK.cta}</a></div>`
  : `<div class="pcard" style="padding:16px"><b style="font-weight:600">Nothing to do</b><p style="color:var(--color-ink-2);font-size:var(--text-sm);margin-top:2px">Your details are complete. HR will ask here if they need anything.</p></div>`;
