// Global rail + top bar for HR admin screens. Usage: <div class="app" data-app="people" data-crumb="People / <b>Add employee</b>" data-badge="6">…main…</div>
// shortcut: prototype-only injection so new screens don't repeat the rail markup; earlier screens still inline it.
(function(){
  const I={inbox:'<path d="M4 13h4l2 3h4l2-3h4M4 13l2-8h12l2 8v6H4z"/>',people:'<circle cx="9" cy="8" r="3.5"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6M16 4.5a3.5 3.5 0 010 7M21 20c0-2.6-1.6-4.8-4-5.6"/>',
    leave:'<rect x="3.5" y="5" width="17" height="15" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/>',payroll:'<path d="M6 3h9l4 4v14H6zM14 3v5h5M9 13h7M9 17h5"/>',
    settings:'<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>'};
  const app=document.querySelector('[data-app]'), cur=app.dataset.app, badge=app.dataset.badge;
  const links=['Inbox','People','Leave','Payroll','Settings'].map(n=>{const k=n.toLowerCase();
    return `<a href="#" ${k===cur?'aria-current="page"':''}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true">${I[k]}</svg>${n}${k==='inbox'&&badge?`<span class="badge">${badge}</span>`:''}</a>`}).join('');
  app.insertAdjacentHTML('afterbegin',`<nav class="nav" aria-label="Main"><div class="logo" aria-hidden="true">B</div>${links}</nav>`);
  const col=app.children[1];
  col.insertAdjacentHTML('afterbegin',`<div class="top"><span class="crumb">${app.dataset.crumb||''}</span><div class="search" role="search"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>Find a person<kbd>/</kbd></div><button class="help" aria-label="Keyboard shortcuts">?</button></div>`);
  document.addEventListener('keydown',e=>{if(e.key==='Tab')document.body.classList.add('kb')});
  document.addEventListener('mousedown',()=>document.body.classList.remove('kb'));
})();
