//! The public pages: P1 Homepage at `/` (#47), P2 Privacy and P3 Terms (#48). Styles in
//! `style/home.css`. All complete without JavaScript; once hydrated, P1's Reveal and "View as"
//! work on the sample data only, never the database. Brightwell is fictional.

use leptos::prelude::*;
use leptos_meta::Title;

fn eye(size: &'static str) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="2.2" stroke-linecap="round" aria-hidden="true">
            <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>
        </svg>
    }
}

#[component]
pub fn Homepage() -> impl IntoView {
    let open = RwSignal::new(false);
    let manager = RwSignal::new(false);
    // each Reveal adds a line to both sample logs, as a real reveal would
    let reveals = RwSignal::new(0);
    let reveal = move |_| {
        open.update(|o| *o = !*o);
        if open.get_untracked() {
            reveals.update(|n| *n += 1);
        }
    };
    let salary = move || {
        if open.get() {
            "USD 4,850.00"
        } else {
            "USD ••••••"
        }
    };
    view! {
        <Title text="HRMS — your people’s records in one place"/>
        <div class="home">
        {header()}
        <main id="main">
        <div class="ink"><div class="wrap">
            <div class="hero">
                <div>
                    <h1>"Your people’s records, in one place you can trust."</h1>
                    <p>"Not three spreadsheets and a chat thread. HRMS keeps each person’s job, pay and documents in one record, and turns the month’s changes into your payroll export."</p>
                    <div class="act"><a class="cta" href="/sign-up">"Create account"</a><small>"Free while in early access"</small></div>
                </div>
                <div class="field" aria-labelledby="flab">
                    <div class="who"><span class="ini" aria-hidden="true">"MO"</span><span><b>"Marisol Ortega"</b>"Operations Coordinator · sample record"</span></div>
                    <div class="seg" role="group" aria-label="View this record as">
                        <button type="button" aria-pressed=move || (!manager.get()).to_string()
                            on:click=move |_| manager.set(false)>"HR admin"</button>
                        <button type="button" aria-pressed=move || manager.get().to_string()
                            on:click=move |_| manager.set(true)>"Manager"</button>
                    </div>
                    <p class="lab" id="flab">"Salary"</p>
                    <p class="none" hidden=move || !manager.get()>"Not shown. Managers see job, leave and contact details, never pay, bank or ID."</p>
                    <div class="val" hidden=move || manager.get()>
                        <span class="amt" class:msk=move || !open.get() id="amt" role="img"
                            aria-label=move || if open.get() { "USD 4,850.00 per month" } else { "Hidden" }>
                            {salary}{move || open.get().then(|| view! { " " <small>"per month"</small> })}
                        </span>
                        <button class="rvb" type="button" aria-controls="amt" on:click=reveal>
                            {eye("16")}<span>{move || if open.get() { "Hide" } else { "Reveal" }}</span>
                        </button>
                    </div>
                    <p class="sub">{move || if manager.get() {
                        "This is what Daniel Kim, her manager, sees."
                    } else {
                        "From 1 Dec 2025. Managers never see this field."
                    }}</p>
                    <h2 class="logh">"Access log"</h2>
                    <ul class="log" aria-live="polite">
                        {move || (0..reveals.get()).map(|_| view! {
                            <li class="new"><span>"Salary revealed by you"</span><span>"Just now"</span></li>
                        }).collect_view()}
                        <li><span>"Tax ID revealed by Jordan Lee"</span><span>"5 Nov"</span></li>
                        <li><span>"Bank account revealed by Jordan Lee"</span><span>"28 Oct"</span></li>
                    </ul>
                </div>
            </div>
        </div></div>
        <div class="wrap">
            <div class="record"><div class="rec" role="img" aria-label="The employee record for Marisol Ortega, an Operations Coordinator at the sample company Brightwell. Her job details are shown, while her salary, bank account and tax ID are hidden behind Reveal buttons. A phone number she changed waits for HR to approve, and a list of recent changes shows who changed what and when.">
                <div class="rail" aria-hidden="true"><i>"B"</i>{[crate::INBOX, crate::PEOPLE, crate::LEAVE, crate::PAYROLL, crate::SETTINGS].into_iter().enumerate().map(|(n, icon)| view! {
                    <b class:on=n == 1><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" inner_html=icon></svg></b>
                }).collect_view()}</div>
                <div aria-hidden="true">
                    <div class="bar">"People /"<strong>"Marisol Ortega"</strong></div>
                    <div class="who">
                        <div class="id"><div class="ini">"MO"</div><div><div class="nm">"Marisol Ortega " <span class="chip ok">"Active"</span></div><p>"Operations Coordinator · Operations · Reports to Daniel Kim · Since 14 Mar 2022"</p></div></div>
                        <div class="tabs"><span>"Overview"</span><span>"Job"</span><span>"Pay"</span><span>"Personal"</span><span>"Bank and ID"</span><span>"Documents"</span><span>"History"</span></div>
                    </div>
                    <div class="body">
                        <div class="sheet">
                            <div class="grp"><div class="gh"><div class="gt">"Job"</div></div>
                                <div class="f"><span class="k">"Job title"</span><span class="v">"Operations Coordinator"<span class="t">"Since 1 Jun 2025"</span></span></div>
                                <div class="f"><span class="k">"Manager"</span><span class="v">"Daniel Kim"</span></div>
                            </div>
                            <div class="grp"><div class="gh"><div class="gt">"Pay"</div><span class="m">"Updated 18 Nov"</span></div>
                                <div class="f"><span class="k">"Salary"<span class="dot"></span></span><span class="v">
                                    <span class:msk=move || !open.get()>{salary}</span>
                                    <span class="rv">{eye("12")}"Reveal"</span>
                                    <span class="t">"New amount from 1 Dec 2025, in the December export"</span>
                                </span></div>
                            </div>
                            <div class="grp"><div class="gh"><div class="gt">"Personal"</div><span class="m warn">"1 change to review"</span></div>
                                <div class="diff"><span class="k">"Mobile phone"</span><span><s>"+1 415 555 0182"</s>" → "<b>"+1 415 555 0247"</b><span class="t">"Marisol changed this on her phone, 20 Nov"</span></span><span class="a"><span class="b">"Decline"</span><span class="b pri">"Approve"</span></span></div>
                            </div>
                            <div class="grp"><div class="gh"><div class="gt">"Bank and ID"</div><span class="m">"Hidden until revealed. Each reveal is logged"</span></div>
                                <div class="f"><span class="k">"Bank account"</span><span class="v"><span class="msk">"•••• 4412"</span><span class="rv">{eye("12")}"Reveal"</span></span></div>
                                <div class="f"><span class="k">"Tax ID"</span><span class="v"><span class="msk">"•••-••-7730"</span><span class="rv">{eye("12")}"Reveal"</span></span></div>
                            </div>
                        </div>
                        <div>
                            <div class="card"><div class="ct">"Recent changes"</div><ul class="hist">
                                {move || (0..reveals.get()).map(|_| view! {
                                    <li class="new">"Salary revealed"<small>"You, just now"</small></li>
                                }).collect_view()}
                                <li>"Salary changed, from 1 Dec"<small>"Jordan Lee, 18 Nov"</small></li>
                                <li>"Home address approved"<small>"Marisol, 6 Nov. Approved by Jordan Lee"</small></li>
                                <li>"Tax ID revealed"<small>"Jordan Lee, 5 Nov"</small></li>
                                <li>"Imported from spreadsheet"<small>"Jordan Lee, 2 Nov"</small></li>
                            </ul></div>
                        </div>
                    </div>
                </div>
            </div></div>
            <div class="three">
                <div><span class="n">"The record"</span><h2>"One record for each person"</h2><p>"Job, pay, personal details, emergency contacts and documents, each with the date it takes effect. Employees update their own details from their phone, and you approve them."</p></div>
                <div><span class="n">"Privacy"</span><h2>"Salary and ID stay hidden until you need them"</h2><p>"Bank and ID numbers are masked, and every reveal is logged. Managers never see pay. Each change keeps who made it and when, and a leaver’s record is deleted once the retention period ends."</p></div>
            </div>
        </div>
        <div class="band"><div class="wrap month">
            <div>
                <p class="eyebrow">"November export · 43 rows"</p>
                <h2 class="big">"Month-end without the chase"</h2>
                <p>"The payroll export lists what changed since last month: raises, new hires, leavers and unpaid leave, with missing details flagged. Check it, then download a CSV with the columns your payroll provider expects."</p>
                <p class="key"><span><i class="c"></i>"Changed since October"</span><span><i class="m"></i>"Missing, needs a fix"</span></p>
            </div>
            <table class="rows">
                <caption class="sr">"Sample rows from the November payroll export, compared with October. Salaries are hidden."</caption>
                <thead><tr><th scope="col">"Person"</th><th scope="col">"Salary, monthly"</th><th scope="col">"Bank account"</th><th scope="col">"Status"</th><th scope="col">"Unpaid days"</th></tr></thead>
                <tbody>
                    <tr><td><b>"Ana Petrova"</b><small>"Support Specialist"</small><span class="tag">"New hire"</span></td><td class="chg"><s>"—"</s><span class="hid">"Hidden"</span></td><td class="miss">"Missing"</td><td class="chg"><s>"—"</s>"New hire"</td><td>"0"</td></tr>
                    <tr><td><b>"Ben Hart"</b><small>"Driver"</small><span class="tag">"Leaver"</span></td><td><span class="hid">"Hidden"</span></td><td>"•••• 2087"</td><td class="chg"><s>"Active"</s><b>"Leaving 28 Nov"</b></td><td>"0"</td></tr>
                    <tr><td><b>"Daniel Kim"</b><small>"Head of Operations"</small><span class="tag">"Pay change"</span></td><td class="chg"><s>"•,•••.••"</s><span class="hid">"Hidden"</span></td><td>"•••• 3310"</td><td>"Active"</td><td>"0"</td></tr>
                    <tr><td><b>"Tom Becker"</b><small>"Operations Analyst"</small><span class="tag">"Unpaid leave"</span></td><td><span class="hid">"Hidden"</span></td><td>"•••• 1094"</td><td>"Active"</td><td class="chg"><s>"0"</s><b>"2"</b></td></tr>
                </tbody>
            </table>
        </div></div>
        <div class="wrap">
            <div class="also">
                <div><h3>"Leave"</h3><p>"Requests, approvals and balances, with your holidays and carry-over rules."</p></div>
                <div><h3>"Day one"</h3><p>"Import your spreadsheet. Rows with problems are listed so you can fix them; the rest go straight in."</p></div>
            </div>
            <div class="isnt">
                <h2 class="big">"What HRMS isn’t"</h2>
                <ul>
                    <li>"It doesn’t calculate pay or make payslips. Your payroll provider still does that."</li>
                    <li>"No time tracking or timesheets."</li>
                    <li>"No performance reviews, recruiting or benefits."</li>
                    <li>"No integrations: no email, calendar sync or single sign-on. Data leaves as CSV."</li>
                    <li>"No app to install. Employees use it in their phone’s browser."</li>
                    <li>"English only, with your company’s date and money formats."</li>
                </ul>
            </div>
        </div>
        <div class="end"><div class="wrap">
            <div>
                <h2 class="big">"Start with your own company’s records."</h2>
                <p>"Create an account, then a short checklist walks you through your company, leave rules and the spreadsheet import."</p>
            </div>
            <div class="act"><a class="cta" href="/sign-up">"Create account"</a><small>"Free while in early access"</small></div>
            <p class="inv">"Invited by your company? Use the link in your invite. You don’t need an account of your own."</p>
        </div></div>
        </main>
        {footer("")}
        </div>
    }
}

fn header() -> impl IntoView {
    view! {
        <a class="skip" href="#main">"Skip to content"</a>
        <div class="ink"><div class="wrap">
            <header class="site">
                <a class="word" href="/">"HRMS"</a>
                <a class="sign" href="/sign-in">"Sign in"</a>
                <a class="quiet" href="/sign-up">"Create account"</a>
            </header>
        </div></div>
    }
}

/// `current` is the path of the page showing it, marked for screen readers.
fn footer(current: &'static str) -> impl IntoView {
    let here = move |path: &str| (path == current).then_some("page");
    view! {
        <footer><div class="wrap">
            <strong>"HRMS"</strong>
            <a href="/privacy" aria-current=here("/privacy")>"Privacy (draft)"</a>
            <a href="/terms" aria-current=here("/terms")>"Terms (draft)"</a>
            <a href="/sign-in">"Sign in"</a>
            <span>"No analytics and no tracking cookies on this site."</span>
        </div></footer>
    }
}

/// The frame P2 and P3 share: draft banner, back links, public header and footer.
fn draft(title: &'static str, path: &'static str, body: impl IntoView) -> impl IntoView {
    let back = || view! { <a class="back" href="/"><span aria-hidden="true">"←"</span>"Back to homepage"</a> };
    view! {
        <Title text=format!("{title} — HRMS (draft)")/>
        <div class="home legal">
        {header()}
        <main id="main">
            {back()}
            <h1>{title}</h1>
            <p class="meta">"Draft of 24 Nov 2026"</p>
            <div class="draft" role="note"><strong>"Draft, not legal advice."</strong>"This text hasn’t been reviewed by a lawyer yet. Parts still to be confirmed are marked "<span class="tbd">"to confirm"</span>"."</div>
            {body}
            <p class="again">{back()}</p>
        </main>
        {footer(path)}
        </div>
    }
}

fn tbd() -> impl IntoView {
    view! { <span class="tbd">"to confirm"</span> }
}

#[component]
pub fn Privacy() -> impl IntoView {
    draft(
        "Privacy policy",
        "/privacy",
        view! {
            <p>"HRMS keeps employee records for small companies. Your company decides what goes in; we store it and keep it safe. This page says what is stored, who can see it, how long it stays, and what we don’t do."</p>
            <h2>"What’s stored"</h2>
            <ul>
                <li><strong>"Your account:"</strong>" name, work email, password (stored hashed, never in plain text), and when you signed in."</li>
                <li><strong>"Employee records:"</strong>" job, pay, personal details, emergency contacts, bank and tax ID numbers, documents, leave, and the history of every change."</li>
                <li><strong>"The access log:"</strong>" who revealed which sensitive field, and when."</li>
            </ul>
            <h2>"Who sees it"</h2>
            <table><tbody>
                <tr><th scope="row">"HR admins"</th><td>"Every record in their company. Salary, bank and ID numbers stay hidden until they choose Reveal, and every reveal is logged."</td></tr>
                <tr><th scope="row">"Managers"</th><td>"Job, leave and contact details of the people who report to them. Never pay, bank or ID."</td></tr>
                <tr><th scope="row">"Employees"</th><td>"Their own record. They can change their details, which HR approves, and download a copy of everything held about them."</td></tr>
                <tr><th scope="row">"Us"</th><td>"Only the person who runs this HRMS, and only to fix a problem you’ve asked us to look at."</td></tr>
            </tbody></table>
            <p>"One company never sees another company’s data."</p>
            <h2>"How long it stays"</h2>
            <p>"When someone leaves, their sign-in stops working and their record becomes read-only. It’s kept for the retention period your company sets in its settings, then deleted. Backups are deleted after "{tbd()}"."</p>
            <p>"If your company closes its account, all its data is deleted after 30 days."</p>
            <h2>"What we don’t do"</h2>
            <ul>
                <li>"No analytics, tracking or advertising."</li>
                <li>"No cookies except the one that keeps you signed in."</li>
                <li>"We don’t sell or share your data."</li>
            </ul>
            <h2>"Where it’s kept"</h2>
            <p>"Hosting provider and region: "{tbd()}". Company responsible for the data, and contact address for privacy questions: "{tbd()}"."</p>
        },
    )
}

#[component]
pub fn Terms() -> impl IntoView {
    draft(
        "Terms",
        "/terms",
        view! {
            <p>"These terms cover your company’s use of HRMS during early access. They’re short on purpose."</p>
            <h2>"Early access"</h2>
            <p>"HRMS is free while in early access. We’ll tell you at least "{tbd()}" before that changes, and you can download your data and leave at any time."</p>
            <h2>"Your data"</h2>
            <p>"Your company’s records belong to your company. We only use them to run HRMS for you. How we handle them is in the "<a href="/privacy">"privacy policy"</a>"."</p>
            <h2>"Your responsibilities"</h2>
            <ul>
                <li>"Invite only people who work for your company."</li>
                <li>"Keep sign-in details to yourself."</li>
                <li>"Check the payroll export before you send it to your payroll provider. HRMS doesn’t calculate pay."</li>
            </ul>
            <h2>"What HRMS doesn’t promise"</h2>
            <p>"We work hard to keep HRMS running and correct, but during early access we can’t promise it will always be available. Liability: "{tbd()}"."</p>
            <h2>"Ending"</h2>
            <p>"You can close your company’s account at any time. We may close an account that breaks these terms, after telling you why. Either way, your data is deleted as the privacy policy describes."</p>
            <h2>"Contact and law"</h2>
            <p>"Contact address and governing law: "{tbd()}"."</p>
        },
    )
}
