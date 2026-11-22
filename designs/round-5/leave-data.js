// Shared leave data for S14 (team calendar) and S15 (leave request detail). December 2025.
const MONTH = {name:'December 2025', days:31, firstDow:1}; // 1 Dec 2025 is a Monday (0 = Sun)
const HOLIDAYS = {25:'Christmas Day'};
// name, department, first day, last day, status (approved | pending), type, request id
const TEAM = [
  ['Daniel Kim','Operations'],['Marisol Ortega','Operations'],['Tom Becker','Operations'],
  ['Priya Nair','Design'],['Leo Martins','Design'],
  ['Lina Cho','Logistics'],['Omar Haddad','Logistics'],
  ['Sam Okafor','Customer Support'],['Ana Petrova','Customer Support']
];
const LEAVE = [
  ['Priya Nair',8,12,'pending','Annual','priya'],
  ['Tom Becker',15,19,'pending','Annual','tom'],
  ['Sam Okafor',17,18,'approved','Annual'],
  ['Lina Cho',22,23,'approved','Annual'],
  ['Marisol Ortega',23,27,'approved','Annual'],
  ['Leo Martins',29,31,'approved','Annual'],
  ['Daniel Kim',2,2,'approved','Sick'],
  ['Omar Haddad',29,31,'pending','Annual','omar']
];
const dow = d => (MONTH.firstDow + d - 1) % 7;
const isWeekend = d => [0,6].includes(dow(d));
const DOW = ['Sun','Mon','Tue','Wed','Thu','Fri','Sat'];
// The request S15 is about
const REQ = {id:'tom', who:'Tom Becker', ini:'TB', title:'Operations Analyst', dept:'Operations', mgr:'Daniel Kim',
  type:'Annual leave', dates:'Mon 15 – Fri 19 Dec', days:5, from:6, to:1, allowance:20,
  note:'"Moving flat. Can be reached by phone."', requested:'Sat 22 Nov at 08:40',
  overlap:'Sam Okafor is off Wed 17 – Thu 18 Dec, so 2 of Daniel Kim\'s 4 reports would be off on those days',
  team:['Marisol Ortega','Tom Becker','Sam Okafor','Lina Cho'],
  history:[['Requested','Tom, 22 Nov at 08:40'],['Waiting for Daniel Kim','His manager. Sent to his inbox']],
  thisYear:[['3–7 Aug','5 days, approved by Daniel Kim'],['22–26 Jun','5 days, approved by Daniel Kim'],['14–17 Apr','4 days, approved by Daniel Kim'],['2 Feb','1 day sick']]};
const STATE = new URLSearchParams(location.search).get('state') || 'pending';

// Month grid used by S14 and S15 C. Bars of 1–2 days are too narrow for a label: they keep the aria-label and a tooltip. sel = request id to highlight.
function calendarHTML(team, sel){
  const days=[...Array(MONTH.days)].map((_,i)=>i+1);
  let h=`<div class="corner"></div>`+days.map(d=>`<div class="hd ${isWeekend(d)?'we':''} ${HOLIDAYS[d]?'hol':''}" role="columnheader">${DOW[dow(d)].slice(0,2)}<b>${d}</b></div>`).join('');
  let row=2, dept='';
  team.forEach(([n,dp])=>{
    if(dp!==dept){dept=dp;h+=`<div class="dept" style="grid-row:${row}"><span>${dp}</span></div>`;row++}
    h+=`<div class="name" style="grid-row:${row}" role="rowheader"><span class="av" aria-hidden="true">${n.split(' ').map(x=>x[0]).join('')}</span>${n}</div>`;
    h+=days.map(d=>`<div class="cell ${isWeekend(d)?'we':''} ${HOLIDAYS[d]?'hol':''}" style="grid-row:${row};grid-column:${d+1}"></div>`).join('');
    LEAVE.filter(l=>l[0]===n).forEach(([,a,b,st,ty,id])=>{
      const wd=days.filter(d=>d>=a&&d<=b&&!isWeekend(d)&&!HOLIDAYS[d]).length;
      h+=`<button class="bar ${st}${id&&id===sel?' sel':''}" style="grid-row:${row};grid-column:${a+1}/${b+2}" aria-label="${n}, ${ty} leave ${a}–${b} Dec, ${wd} working days, ${st}" title="${ty} · ${a}–${b} Dec">${b-a<2?(st==='pending'?'P':''):`${st==='pending'?'Pending · ':''}${ty} · ${wd} day${wd>1?'s':''}`}</button>`;
    });
    row++;
  });
  Object.entries(HOLIDAYS).forEach(([d,name])=>h+=`<span class="holname" style="grid-column:${+d+1};grid-row:2/${row}">${name}</span>`);
  return h;
}
