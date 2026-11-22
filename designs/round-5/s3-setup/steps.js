// Shared demo data for the S3 setup checklist variations.
// views: ?state=first (nothing done) | partial (default: 2 of 5 done) | done (all done, checklist collapses)
const STATE = new URLSearchParams(location.search).get('state') || 'partial';
const STEPS = [
  {id:'company', name:'Company and formats', min:2, what:'Currency, date and number format, and how long to keep records of people who leave.',
   need:'Nothing. Sensible defaults are filled in for you', cta:'Set company and formats',
   summary:'USD · dates like 22 Nov 2025 · records kept 7 years after someone leaves', by:'You, today at 10:02'},
  {id:'leave', name:'Leave policy', min:5, what:'The kinds of leave people can take, how many days each gets a year, and whether unused days carry over.',
   need:'Your current leave rules, if they\'re written down', cta:'Set leave policy',
   summary:'Annual 20 days · Sick 10 days · Unpaid. Up to 5 annual days carry over', by:'You, today at 10:09'},
  {id:'holidays', name:'Holidays', min:3, what:'The days your company is closed. They aren\'t counted when people request leave.',
   need:'Your company\'s list of days off for 2025 and 2026. You can paste it', cta:'Add holidays',
   summary:'11 days in 2025, 11 in 2026', by:'You, today at 10:15'},
  {id:'import', name:'Import people', min:10, what:'Upload the spreadsheet you use now. Columns are matched to fields for you, valid rows import straight away, and rows with problems wait in your inbox to fix.',
   need:'Your staff spreadsheet as a CSV file, up to 10 MB', cta:'Import people', alt:'Or add people one by one',
   summary:'43 people imported · 4 rows to fix in your inbox', by:'You, today at 10:31'},
  {id:'invite', name:'Invite your team', min:5, what:'Copy a link for each person so they can set a password and add their own personal, bank and emergency details from their phone.',
   need:'People in Brightwell HR first. Import them in the step before', cta:'Invite your team',
   summary:'41 of 43 invited', by:'You, today at 10:38'}
];
const doneCount = STATE==='first' ? 0 : STATE==='done' ? 5 : 2;
STEPS.forEach((s,i)=>{ s.done = i < doneCount; });
const nextStep = STEPS.find(s=>!s.done);
const minutesLeft = STEPS.filter(s=>!s.done).reduce((a,s)=>a+s.min,0);
const progressText = doneCount===5 ? 'Setup done' : `${doneCount} of 5 done · about ${minutesLeft} minutes left`;
