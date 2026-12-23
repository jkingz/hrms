// the homepage view (app/src/home.rs) is deeper than the default 128 allows
#![recursion_limit = "256"]

pub mod account;
pub mod ask;
#[cfg(feature = "ssr")]
pub mod auth;
#[cfg(feature = "ssr")]
pub mod authorize;
#[cfg(feature = "ssr")]
pub mod db;
#[cfg(feature = "ssr")]
pub mod decide;
pub mod decide_leave;
#[cfg(feature = "ssr")]
pub mod documents;
#[cfg(feature = "ssr")]
pub mod employees;
pub mod export_history;
pub mod format;
mod home;
#[cfg(feature = "ssr")]
pub mod import;
mod import_page;
pub mod inbox;
pub mod invites;
mod keys;
pub mod leave;
pub mod offboard;
pub mod payroll;
mod phone;
pub mod review;
mod session;
#[cfg(feature = "ssr")]
pub mod settings;
pub mod team_leave;
#[cfg(feature = "ssr")]
pub mod tray;

use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    NavigateOptions, ParamSegment, SsrMode, StaticSegment,
    components::{A, Outlet, ParentRoute, Redirect, Route, Router, Routes},
};

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    // effects run only in the browser, so this marks the page as hydrated for the end-to-end tests
    Effect::new(|| {
        _ = document()
            .document_element()
            .map(|e| e.set_attribute("data-hydrated", ""))
    });

    view! {
        <Stylesheet id="leptos" href="/pkg/hrms.css"/>
        <Title text="HRMS"/>
        <Offline/>
        <Router>
            <Routes fallback=NotFound>
                <Route path=StaticSegment("privacy") view=home::Privacy/>
                <Route path=StaticSegment("terms") view=home::Terms/>
                <Route path=StaticSegment("sign-up") view=SignUpPage/>
                <Route path=StaticSegment("sign-in") view=SignInPage/>
                <Route path=(StaticSegment("invite"), ParamSegment("token")) view=invites::InvitePage/>
                // one Shell for every signed-in page, so moving between them redraws only <main>
                <ParentRoute path=StaticSegment("") view=SignedIn>
                    // in order, so P1 arrives complete without JavaScript
                    <Route path=StaticSegment("") view=HomePage ssr=SsrMode::InOrder/>
                    <Route path=StaticSegment("setup") view=|| view! { <CompanyPage settings=false/> }/>
                    <Route path=StaticSegment("settings") view=|| view! { <CompanyPage settings=true/> }/>
                    <Route path=StaticSegment("people") view=PeoplePage/>
                    <Route path=StaticSegment("team") view=PeoplePage/>
                    <Route path=StaticSegment("leave") view=team_leave::TeamLeave ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("leave"), StaticSegment("request")) view=leave::RequestLeave ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("leave"), StaticSegment("requests"), ParamSegment("id")) view=decide_leave::LeaveRequestPage ssr=SsrMode::InOrder/>
                    <Route path=StaticSegment("payroll") view=payroll::Payroll ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("payroll"), StaticSegment("columns")) view=payroll::PayrollColumns ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("payroll"), StaticSegment("exports")) view=export_history::PayrollExports ssr=SsrMode::InOrder/>
                    <Route path=StaticSegment("me") view=phone::Profile ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("me"), StaticSegment("edit"), ParamSegment("field")) view=phone::EditField ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("me"), StaticSegment("account")) view=account::Account ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("me"), StaticSegment("documents")) view=phone::Documents ssr=SsrMode::InOrder/>
                    <Route path=StaticSegment("notifications") view=phone::Notifications ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("people"), StaticSegment("new")) view=AddEmployeePage/>
                    <Route path=(StaticSegment("people"), StaticSegment("import")) view=import_page::ImportPage/>
                    <Route path=(StaticSegment("people"), StaticSegment("invite")) view=invites::InviteTeamPage/>
                    // in order, so S9 and its Record leave arrive complete without JavaScript (#156)
                    <Route path=(StaticSegment("people"), ParamSegment("id")) view=ProfilePage ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("people"), ParamSegment("id"), StaticSegment("offboard")) view=offboard::OffboardPage ssr=SsrMode::InOrder/>
                    <Route path=(StaticSegment("inbox"), StaticSegment("requests"), ParamSegment("id")) view=review::ReviewPage ssr=SsrMode::InOrder/>
                </ParentRoute>
            </Routes>
        </Router>
    }
}

#[cfg(feature = "ssr")]
const TAKEN: &str =
    "We couldn't create an account with these details. If you already have one, sign in instead.";
#[cfg(feature = "ssr")]
const NO_MATCH: &str =
    "That email and password don't match. Try again, or ask your HR admin for a reset link.";
#[cfg(feature = "ssr")]
const DENIED: &str = "Only HR admins can change company settings.";
const INTERNAL: &str = "Something went wrong on our side. Try again in a minute.";

/// Logs a server-side failure and returns the message people see, which names nothing.
#[cfg(feature = "ssr")]
fn internal(what: &str, e: impl std::fmt::Display) -> ServerFnError {
    tracing::error!("{what}: {e}");
    ServerFnError::new(INTERNAL)
}

#[cfg(feature = "ssr")]
#[expect(clippy::expect_used, reason = "our own cookies are ASCII")]
fn set_cookie(cookie: &str) {
    expect_context::<leptos_axum::ResponseOptions>().append_header(
        axum::http::header::SET_COOKIE,
        axum::http::HeaderValue::from_str(cookie).expect("ascii"),
    );
}

/// The Company's name, and whether the User is an HR admin and a Manager (ADR 0003),
/// when this request has a live session.
#[server]
pub async fn signed_in() -> Result<Option<(String, bool, bool)>, ServerFnError> {
    auth::in_session(async |c, user| {
        sqlx::query_as(
            "select c.name, u.role = 'hr_admin',
                    exists (select from employee e where e.manager_id = u.employee_id and e.delete_after is null)
             from app_user u join company c on c.id = u.company_id
             where u.id = $1::uuid",
        )
        .bind(user)
        .fetch_one(c)
        .await
    })
    .await
    .map_err(|e| internal("session", e))
}

/// S1 in sign-up mode (F1): a new Company and its first HR admin, then signed in.
#[server]
pub async fn sign_up(
    first_name: String,
    last_name: String,
    email: String,
    password: String,
    company_name: String,
    #[server(default)] time_zone: Option<String>,
) -> Result<(), ServerFnError> {
    use auth::SignUpError;
    let form = auth::SignUp {
        first_name,
        last_name,
        email,
        password,
        company_name,
        time_zone,
    };
    match auth::sign_up(&expect_context(), form).await {
        Ok(cookie) => {
            set_cookie(&cookie);
            leptos_axum::redirect("/");
            Ok(())
        }
        Err(SignUpError::Invalid(m)) => Err(ServerFnError::new(m)),
        Err(SignUpError::Taken) => Err(ServerFnError::new(TAKEN)),
        Err(SignUpError::Internal) => Err(ServerFnError::new(INTERNAL)),
    }
}

/// S1 in sign-in mode: a fresh session for the right email and password.
#[server]
pub async fn sign_in(email: String, password: String) -> Result<(), ServerFnError> {
    use axum::extract::ConnectInfo;
    let (headers, ConnectInfo(peer)): (axum::http::HeaderMap, ConnectInfo<std::net::SocketAddr>) =
        leptos_axum::extract()
            .await
            .map_err(|e| internal("sign-in", e))?;
    let ip = auth::client_ip(&headers, peer.ip());
    match auth::sign_in(&expect_context(), &email, password, ip).await {
        Ok(Some(cookie)) => {
            set_cookie(&cookie);
            leptos_axum::redirect("/");
            Ok(())
        }
        Ok(None) => Err(ServerFnError::new(NO_MATCH)),
        Err(e) => Err(internal("sign-in", e)),
    }
}

#[server]
pub async fn sign_out() -> Result<(), ServerFnError> {
    let cookies = auth::request_cookies().await;
    let cookie = auth::sign_out(&expect_context(), cookies.as_deref())
        .await
        .map_err(|e| internal("sign-out", e))?;
    set_cookie(&cookie);
    leptos_axum::redirect("/sign-in");
    Ok(())
}

/// The Company's name, currency, date and number format, retention in months and Time zone,
/// with the Time zones to choose from and the ISO day a close today would delete it, for an HR
/// admin (`ManageSettings`).
#[server]
pub async fn company_settings() -> Result<Option<(Company, Vec<String>, String)>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        match authorize(&me, Action::ManageSettings, &Target::Company) {
            Ok(()) => settings::company(c).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|e| internal("company settings", e))?;
    match r {
        Some(None) => Err(ServerFnError::new(DENIED)),
        r => Ok(r.flatten()),
    }
}

/// An active Leave type: id, name, paid, days a year (None = not tracked), carry-over, and
/// whether days past the Balance are booked unpaid (else the request is blocked).
pub type LeaveType = (String, String, bool, Option<String>, bool, bool);

/// One row of S4 step 2 as the form sends it. Checkboxes are `Some` when ticked; an empty `id`
/// is a new Leave type; `overflow_as_unpaid` is "unpaid" or "block".
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LeaveTypeRow {
    pub id: String,
    pub name: String,
    pub paid: Option<String>,
    pub yearly_allowance: String,
    pub carry_over: Option<String>,
    pub overflow_as_unpaid: String,
    pub archived: Option<String>,
}

/// Name, currency, date format, number format, retention in months, Time zone.
pub type Company = (String, String, String, String, i32, String);

/// One S19 History entry as shown: what changed, the field, its old and new value, who changed
/// it and on which day, all in the Company's formats.
pub type Change = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
);

/// S19 History: every Company-level Field history entry, for whoever may see the Company's
/// (`ViewFieldHistory`, so HR admins only).
#[server]
pub async fn company_history() -> Result<Vec<Change>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        match authorize(&me, Action::ViewFieldHistory, &Target::Company) {
            Ok(()) => settings::history(c).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|e| internal("company history", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(DENIED))
}

/// S20: logged reveals, newest first, and who can be picked in its filters.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Reveals {
    /// Each (when, person, what, viewer); when is in the Company's date format with the time.
    pub rows: Vec<(String, String, String, String)>,
    /// Everyone with a logged reveal, each (Employee id, name).
    pub people: Vec<(String, String)>,
    /// Everyone who revealed something, each (User id, name).
    pub viewers: Vec<(String, String)>,
}

/// S20 Access log (#75), for an HR admin (`ViewAccessLog`): the newest 200 reveals of
/// `person`'s values by `viewer` ("" for anyone).
#[server]
pub async fn access_log(person: String, viewer: String) -> Result<Reveals, ServerFnError> {
    let r = auth::in_session(async |c, user| {
        settings::access_log(c, &user, &person, &viewer, 200).await
    })
    .await
    .map_err(|e| internal("access log", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(DENIED))
}

/// The Company's active Leave types, for an HR admin (`ManageSettings`).
#[server]
pub async fn leave_policy() -> Result<Vec<LeaveType>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        match authorize(&me, Action::ManageSettings, &Target::Company) {
            Ok(()) => settings::leave_types(c).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|e| internal("leave policy", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(DENIED))
}

/// S4 step 2. A row that doesn't validate comes back as "<row>:<problem>", for the form to mark.
#[server]
pub async fn save_leave_policy(
    #[server(default)] types: Vec<LeaveTypeRow>,
    #[server(default)] settings: Option<String>,
) -> Result<(), ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        if authorize(&me, Action::ManageSettings, &Target::Company).is_err() {
            return Ok(Err(None));
        }
        Ok(settings::save_leave_types(c, &user, &types)
            .await?
            .map_err(Some))
    })
    .await
    .map_err(|e| internal("save leave policy", e))?;
    match r {
        Some(Ok(())) => {
            saved(settings, "leave", "/setup?step=holidays");
            Ok(())
        }
        Some(Err(Some((row, problem)))) => Err(ServerFnError::new(format!("{row}:{problem}"))),
        _ => Err(ServerFnError::new(DENIED)),
    }
}

/// After a save: from S19 Settings (`settings` sent), back to its section in the saved state;
/// from S4, on to `next`. No redirect when the page is already there: a navigation to the URL
/// already open can land after the user's next click and pull them back (`Saves` refetches instead).
#[cfg(feature = "ssr")]
fn saved(settings: Option<String>, section: &str, next: &str) {
    let to = match settings {
        Some(_) => format!("/settings?section={section}&state=saved"),
        None => next.to_owned(),
    };
    // Referrer-Policy is same-origin, so a save from this app sends its full URL
    let here = use_context::<axum::http::request::Parts>().is_some_and(|p| {
        let from = p.headers.get(axum::http::header::REFERER);
        from.and_then(|v| v.to_str().ok())
            .is_some_and(|f| f.ends_with(&to))
    });
    if !here {
        leptos_axum::redirect(&to);
    }
}

/// One row of S4 step 3 as the form sends it: the day as typed, in the Company's date format.
/// `removed` is `Some` for a row taken off the list.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HolidayRow {
    pub day: String,
    pub name: String,
    pub removed: Option<String>,
}

/// What a Holidays form opened with: the date format its days are typed in and the Holidays it
/// showed. A save is refused when this no longer matches, so a stale tab can't drop a newer
/// Holiday or read a day in the wrong format.
pub fn holidays_opened(date_format: &str, holidays: &[(String, String)]) -> String {
    format!("{date_format:?}{holidays:?}")
}

/// The Company's Holidays (ISO day, name), for an HR admin (`ManageSettings`).
#[server]
pub async fn company_holidays() -> Result<Vec<(String, String)>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        match authorize(&me, Action::ManageSettings, &Target::Company) {
            Ok(()) => settings::holidays(c).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|e| internal("holidays", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(DENIED))
}

/// S4 step 3. A row that doesn't validate comes back as "<row>:<problem>", for the form to mark.
#[server]
pub async fn save_company_holidays(
    #[server(default)] holidays: Vec<HolidayRow>,
    #[server(default)] opened: String,
    #[server(default)] settings: Option<String>,
) -> Result<(), ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        if authorize(&me, Action::ManageSettings, &Target::Company).is_err() {
            return Ok(Err(None));
        }
        Ok(settings::save_holidays(c, &user, &opened, &holidays)
            .await?
            .map_err(Some))
    })
    .await
    .map_err(|e| internal("save holidays", e))?;
    match r {
        Some(Ok(())) => {
            saved(settings, "holidays", "/setup?step=import");
            Ok(())
        }
        Some(Err(Some((Some(row), problem)))) => {
            Err(ServerFnError::new(format!("{row}:{problem}")))
        }
        Some(Err(Some((None, problem)))) => Err(ServerFnError::new(problem)),
        _ => Err(ServerFnError::new(DENIED)),
    }
}

/// An active Department or Document kind: id, name, sensitive (never, for a Department).
pub type Named = (String, String, bool);

/// The employment types S11 offers (value, label); `temporary` and `intern` wait for a design
/// that shows them.
pub const EMPLOYMENT: [(&str, &str); 3] = [
    ("full_time", "Full-time"),
    ("part_time", "Part-time"),
    ("contractor", "Contractor"),
];

/// `pay_frequency` values and how S9 labels them.
pub const FREQUENCY: [(&str, &str); 5] = [
    ("hourly", "Hourly"),
    ("weekly", "Weekly"),
    ("fortnightly", "Fortnightly"),
    ("monthly", "Monthly"),
    ("yearly", "Yearly"),
];

/// One rate of a pay series as shown: the amount per period, and when it applies.
pub type Rate = (String, String);

/// What S11 offers: the Company's date format, number format and currency, its active
/// Departments and its current Employees, each (id, name).
pub type NewForm = (
    String,
    String,
    String,
    Vec<(String, String)>,
    Vec<(String, String)>,
);

/// S9's sections edited in place (#69): (field, label), in the order they show.
pub const JOB: [(&str, &str); 5] = [
    ("job_title", "Job title"),
    ("department_id", "Department"),
    ("manager_id", "Manager"),
    ("employment_type", "Employment"),
    ("start_date", "Start date"),
];
pub const PERSONAL: [(&str, &str); 6] = [
    ("first_name", "First name"),
    ("last_name", "Last name"),
    ("phone", "Mobile phone"),
    ("date_of_birth", "Date of birth"),
    ("personal_email", "Personal email"),
    ("address", "Home address"),
];
/// S9 Bank and ID (#72), masked until revealed (TRD §4): (field, label), in the order they show.
pub const SENSITIVE: [(&str, &str); 6] = [
    ("bank_account_name", "Account name"),
    ("bank_name", "Bank"),
    ("bank_account_number", "Account number"),
    ("bank_routing_code", "Routing code"),
    ("national_id", "National ID"),
    ("tax_id", "Tax ID"),
];

/// S9 for one Employee, read at `version`. `fields` holds each JOB and PERSONAL field
/// as (field, stored value or "", as shown or None when unset); Personal is left out for
/// whoever may not see it. `edit` is what an editor picks from (active Departments, current
/// Employees, each (id, name)), and None for whoever may not edit.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Record {
    pub name: String,
    pub work_email: String,
    pub version: i32,
    pub date_format: String,
    /// Once archived, so read-only: their last day and Purge date, as shown.
    pub archived: Option<(String, String)>,
    pub fields: Vec<(String, String, Option<String>)>,
    pub edit: Option<Choices>,
    /// Whether they have pay on record, for whoever may reveal it (`RevealPay`); the amount
    /// itself only comes from `reveal_pay` (TRD §4).
    pub pay: Option<bool>,
    /// For HR (`ViewRehireLink`): the archived Employee this one is a Rehire of, as (id, end date).
    pub previously: Option<(String, String)>,
    /// For HR (`EditPay`): the Company's currency and number format, for adding a rate.
    pub pay_form: Option<(String, String)>,
    /// For whoever may reveal them (`RevealSensitive`): each SENSITIVE field as masked, or None
    /// when unset; values only come from `reveal_sensitive` (TRD §4).
    pub sensitive: Option<Vec<(String, Option<String>)>>,
    /// Whether they may edit Bank and ID (`EditSensitive`).
    pub edit_sensitive: bool,
    /// For whoever may see Personal details (`ViewPersonal`): their Emergency contacts, in order.
    pub contacts: Option<Vec<Contact>>,
    /// For whoever may see them (`ViewDocuments`): their Documents, newest first.
    pub documents: Option<Vec<Doc>>,
    /// For HR (`UploadDocument`): the active Document kinds to upload as, each (id, name).
    pub upload: Option<Vec<(String, String)>>,
    /// For whoever may see it (`ViewFieldHistory`): the Field history, newest first.
    pub history: Option<History>,
    /// For HR (`ViewCompleteness`), unless archived: the names of the items missing.
    pub completeness: Option<Vec<String>>,
    /// The JOB and PERSONAL fields changed in the last 7 days that this viewer sees.
    pub recent: Vec<String>,
    /// Each shown section's "Updated 18 Nov by Jordan Lee" (#128), as (section, text).
    pub stamps: Vec<(String, String)>,
    /// For HR (`DownloadEmployeeData`), once archived: offer their data download (#116).
    pub data_download: bool,
    /// For HR (`Offboard`), unless archived: offer S13.
    pub offboard: bool,
    /// With `offboard`, their last day as shown, once they are leaving.
    pub last_day: Option<String>,
    /// For HR and their Manager (`ViewTeamLeave`): their Balances and coming leave (#156).
    pub leave: Option<leave::LeaveOnProfile>,
}

/// S10's Field history for one Employee: when the record was created, and each change after.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct History {
    /// The creation date in the Company's format.
    pub created: String,
    pub events: Vec<Event>,
}

/// One change as shown: pay amounts and Bank and ID values are never sent, only that they changed.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub section: String,
    pub field: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub masked: bool,
    pub by: String,
    pub approved_by: Option<String>,
    /// "manual", "import", "self-service" or "system".
    pub source: String,
    pub overwrote_newer: bool,
    /// The date in the Company's format.
    pub on: String,
}

/// S10's section filter, in the order S9 shows them.
const HISTORY_SECTIONS: [&str; 7] = [
    "Job",
    "Pay",
    "Personal",
    "Bank and ID",
    "Emergency",
    "Documents",
    "Leave",
];

/// One S9 Document as listed; its file only comes through `/documents/{id}`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Doc {
    pub id: String,
    pub kind: String,
    pub sensitive: bool,
    pub filename: String,
    /// The expiry date in the Company's format.
    pub expires: Option<String>,
    pub uploaded: String,
}

/// A Document expiring within 30 days, as HR's inbox says it (#207). Dates in the Company's format.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Expiring {
    /// The Document's id, and its Employee's.
    pub id: String,
    pub employee_id: String,
    pub who: String,
    pub kind: String,
    pub filename: String,
    pub on: String,
    /// Days from today to the expiry date.
    pub days_left: i32,
}

/// One Emergency contact: id, name, relationship ("" when unset), phone.
pub type Contact = (String, String, String, String);

/// What a Job editor picks from: active Departments and current Employees, each (id, name).
pub type Choices = (Vec<(String, String)>, Vec<(String, String)>);

/// One S8 row: id, name, work email, job title, Department, Manager and Employment status
/// (upcoming, employed, leaving or archived).
pub type Person = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    bool,
);

#[cfg(feature = "ssr")]
const NOT_HR: &str = "Only HR admins can add people.";
#[cfg(feature = "ssr")]
const NO_ONE: &str = "We couldn't find this person. They may have been archived.";

/// S11's choices, for whoever may add people: `EditPersonal` and `EditPay`, so HR admins.
#[server]
pub async fn new_employee_form() -> Result<NewForm, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let hr = authorize(&me, Action::EditPersonal, &Target::Company).and(authorize(
            &me,
            Action::EditPay,
            &Target::Company,
        ));
        match hr {
            Ok(()) => employees::form(c).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|e| internal("new employee form", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(NOT_HR))
}

/// S11 Add employee (#67): saves, then opens the new profile; with Save & invite (#97) it stays
/// on S11 and returns the id, name and one-time link to copy (never in a URL, TRD §4). A refusal
/// comes back as lines the form reads (see `employees::add`).
// shortcut: without JavaScript, Save & invite lands back on an empty S11; the profile's Resend gives a link.
#[server]
#[allow(
    clippy::too_many_arguments,
    reason = "one per S11 field, as the form posts them"
)]
pub async fn add_employee(
    first_name: String,
    last_name: String,
    work_email: String,
    #[server(default)] job_title: String,
    #[server(default)] department_id: String,
    #[server(default)] manager_id: String,
    #[server(default)] start_date: String,
    #[server(default)] employment_type: String,
    #[server(default)] pay: String,
    #[server(default)] pay_from: String,
    #[server(default)] invite: String,
) -> Result<Option<(String, String, String)>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let name = format!("{} {}", first_name.trim(), last_name.trim());
    let new = employees::NewEmployee {
        first_name,
        last_name,
        work_email,
        job_title,
        department_id,
        manager_id,
        start_date,
        employment_type,
        pay,
        pay_from,
    };
    let origin = invites::origin().await;
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let hr = authorize(&me, Action::EditPersonal, &Target::Company).and(authorize(
            &me,
            Action::EditPay,
            &Target::Company,
        ));
        if hr.is_err() {
            return Ok(Err(NOT_HR.to_owned()));
        }
        Ok(match employees::add(c, &user, new).await? {
            // Save & invite: if the invite is refused (say the email has a login) the Employee is
            // saved and S9's Invite says why
            Ok(id) if !invite.is_empty() => {
                let link = invites::issue(c, &user, &id).await?.ok();
                Ok((id, link.map(|t| format!("{origin}/invite/{t}"))))
            }
            r => r.map(|id| (id, None)),
        })
    })
    .await
    .map_err(|e| internal("add employee", e))?;
    match r {
        Some(Ok((id, Some(link)))) => Ok(Some((id, name, link))),
        Some(Ok((id, None))) => {
            leptos_axum::redirect(&format!("/people/{id}"));
            Ok(None)
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(NOT_HR)),
    }
}

/// S9 for one Employee, read-only once archived, for whoever may see them in the directory (`ViewDirectory`):
/// Personal only for `ViewPersonal`, and what editing needs only for `EditJob` and
/// `EditPersonal`. Someone they may not see reads the same as no one.
#[server]
pub async fn employee_profile(id: String) -> Result<Record, ServerFnError> {
    use authorize::{Action, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let Some((manager_id, mut record)) = employees::profile(c, &id).await? else {
            return Ok(None);
        };
        let target = employee_target(&id, manager_id)?;
        let current = record.archived.is_none();
        if authorize(&me, Action::ViewDirectory, &target).is_err() {
            return Ok(None);
        }
        if authorize(&me, Action::ViewPersonal, &target).is_ok() {
            record.contacts = Some(employees::contacts(c, &id).await?);
        } else {
            record.fields.truncate(JOB.len());
        }
        if authorize(&me, Action::ViewRehireLink, &target).is_ok() {
            record.previously = employees::previously(c, &id).await?;
        }
        if authorize(&me, Action::RevealPay, &target).is_ok() {
            record.pay = Some(employees::has_pay(c, &id).await?);
        }
        if current && authorize(&me, Action::EditPay, &target).is_ok() {
            record.pay_form = Some(
                sqlx::query_as("select currency::text, number_format from company")
                    .fetch_one(&mut *c)
                    .await?,
            );
        }
        if authorize(&me, Action::RevealSensitive, &target).is_ok() {
            record.sensitive = Some(employees::sensitive(c, &id).await?);
        }
        record.edit_sensitive = current && authorize(&me, Action::EditSensitive, &target).is_ok();
        if authorize(&me, Action::ViewFieldHistory, &target).is_ok() {
            record.history = Some(
                employees::history_of(
                    c,
                    &id,
                    authorize(&me, Action::ViewSensitiveFieldHistory, &target).is_ok(),
                    authorize(&me, Action::ViewDocuments, &target).is_ok(),
                    authorize(&me, Action::ViewRehireLink, &target).is_ok(),
                )
                .await?,
            );
        }
        if authorize(&me, Action::ViewCompleteness, &target).is_ok() {
            record.completeness = employees::missing(c, &id).await?;
        }
        // HR always gets Completeness above, so None means archived
        record.data_download = authorize(&me, Action::DownloadEmployeeData, &target).is_ok()
            && record.completeness.is_none();
        record.offboard =
            authorize(&me, Action::Offboard, &target).is_ok() && record.completeness.is_some();
        if record.offboard {
            let end: Option<String> =
                sqlx::query_scalar("select end_date::text from employee where id::text = $1")
                    .bind(&id)
                    .fetch_one(&mut *c)
                    .await?;
            record.last_day = end.map(|d| format::date(&d, &record.date_format));
        }
        if authorize(&me, Action::ViewTeamLeave, &target).is_ok() {
            // HR always gets Completeness, so None means archived: nothing more to record
            let can = authorize(&me, Action::RecordLeave, &target).is_ok()
                && record.completeness.is_some();
            let edit = authorize(&me, Action::EditBalance, &target).is_ok()
                && record.completeness.is_some();
            record.leave = Some(leave::store::on_profile(c, &id, can, edit).await?);
        }
        // only fields this viewer sees, so a manager can't tell a Personal field changed
        record.recent = employees::recent(c, &id).await?;
        record
            .recent
            .retain(|f| record.fields.iter().any(|(k, ..)| k == f));
        // only sections this viewer sees, as with `recent`
        record.stamps = employees::stamps(c, &id).await?;
        record.stamps.retain(|(s, _)| match s.as_str() {
            "personal" => record.fields.len() > JOB.len(),
            "pay" => record.pay.is_some(),
            "bank" => record.sensitive.is_some(),
            _ => true,
        });
        record.documents = documents::list(c, &user, &id).await?;
        record.upload = documents::kinds(c, &user, &id).await?;
        let edit = authorize(&me, Action::EditJob, &target).and(authorize(
            &me,
            Action::EditPersonal,
            &target,
        ));
        if current && edit.is_ok() {
            let (.., departments, people) = employees::form(c).await?;
            record.edit = Some((departments, people));
        }
        Ok(Some(record))
    })
    .await
    .map_err(|e| internal("employee profile", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(NO_ONE))
}

/// Reveal (TRD §4): an Employee's pay series as shown, for `RevealPay`. The view is logged
/// and committed before the value is returned; if the log write fails, nothing is.
#[server]
pub async fn reveal_pay(id: String) -> Result<Vec<Rate>, ServerFnError> {
    let r = auth::in_session(async |c, user| {
        if !may_read(c, &user, &id, authorize::Action::RevealPay).await? {
            return Ok(None);
        }
        employees::reveal_pay(c, &user, &id).await
    })
    .await
    .map_err(|e| internal("reveal pay", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(NO_ONE))
}

/// S9 Edit pay (#71): adds a rate to an Employee's pay series, for `EditPay`, then shows the
/// profile with Pay saved and masked. A refusal comes back as lines the form reads (see
/// `employees::add_rate`).
#[server]
pub async fn add_pay_rate(
    id: String,
    amount: String,
    frequency: String,
    effective_date: String,
) -> Result<(), ServerFnError> {
    use authorize::{Action, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let manager_id: Option<Option<String>> = sqlx::query_scalar(
            "select manager_id::text from employee where id::text = $1 and delete_after is null",
        )
        .bind(&id)
        .fetch_optional(&mut *c)
        .await?;
        let Some(manager_id) = manager_id else {
            return Ok(Err(NO_ONE.to_owned()));
        };
        if authorize(&me, Action::EditPay, &employee_target(&id, manager_id)?).is_err() {
            return Ok(Err("Only HR admins can change pay.".to_owned()));
        }
        employees::add_rate(c, &user, &id, &amount, &frequency, &effective_date).await
    })
    .await
    .map_err(|e| internal("add pay rate", e))?;
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("/people/{id}?saved=pay"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(NO_ONE)),
    }
}

/// Reveal (TRD §4): one of an Employee's Bank and ID fields, for `RevealSensitive`. The view
/// is logged and committed before the value is returned; if the log write fails, nothing is.
#[server]
pub async fn reveal_sensitive(id: String, field: String) -> Result<String, ServerFnError> {
    let r = auth::in_session(async |c, user| {
        if !may_read(c, &user, &id, authorize::Action::RevealSensitive).await? {
            return Ok(None);
        }
        employees::reveal_sensitive(c, &user, &id, &field).await
    })
    .await
    .map_err(|e| internal("reveal sensitive", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(NO_ONE))
}

/// S9 Edit bank and ID (#72): saves an Employee's Bank and ID, for `EditSensitive`, then shows
/// the profile with the section saved and masked. A blank field keeps its value.
#[server]
pub async fn save_sensitive(
    id: String,
    #[server(default)] values: std::collections::BTreeMap<String, String>,
) -> Result<(), ServerFnError> {
    use authorize::{Action, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let manager_id: Option<Option<String>> = sqlx::query_scalar(
            "select manager_id::text from employee where id::text = $1 and delete_after is null",
        )
        .bind(&id)
        .fetch_optional(&mut *c)
        .await?;
        let Some(manager_id) = manager_id else {
            return Ok(Err(NO_ONE.to_owned()));
        };
        if authorize(
            &me,
            Action::EditSensitive,
            &employee_target(&id, manager_id)?,
        )
        .is_err()
        {
            return Ok(Err("Only HR admins can edit this.".to_owned()));
        }
        employees::save_sensitive(c, &user, &id, &values).await
    })
    .await
    .map_err(|e| internal("save sensitive", e))?;
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("/people/{id}?saved=bank"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(NO_ONE)),
    }
}

/// Whether `user` may take `action` on the current Employee `id`: Err says why not.
#[cfg(feature = "ssr")]
async fn may(
    c: &mut sqlx::PgConnection,
    user: &str,
    id: &str,
    action: authorize::Action,
) -> sqlx::Result<Result<(), String>> {
    let me = authorize::actor(c, user).await?;
    let manager_id: Option<Option<String>> = sqlx::query_scalar(
        "select manager_id::text from employee where id::text = $1 and delete_after is null",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    let Some(manager_id) = manager_id else {
        return Ok(Err(NO_ONE.to_owned()));
    };
    Ok(
        authorize::authorize(&me, action, &employee_target(id, manager_id)?)
            .map_err(|_| "Only HR admins can edit this.".to_owned()),
    )
}

/// Whether `user` may read what `action` covers of Employee `id`, archived or not. An archived
/// Employee is no one's Direct report, so only HR can.
#[cfg(feature = "ssr")]
pub(crate) async fn may_read(
    c: &mut sqlx::PgConnection,
    user: &str,
    id: &str,
    action: authorize::Action,
) -> sqlx::Result<bool> {
    let me = authorize::actor(c, user).await?;
    let manager_id: Option<Option<String>> = sqlx::query_scalar(
        "select case when delete_after is null then manager_id::text end from employee where id::text = $1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    let Some(manager_id) = manager_id else {
        return Ok(false);
    };
    Ok(authorize::authorize(&me, action, &employee_target(id, manager_id)?).is_ok())
}

/// S9 Emergency contacts (#72): adds one last (`contact` empty) or edits one, for
/// `EditPersonal`, then shows the profile with the section saved.
#[server]
pub async fn save_contact(
    id: String,
    #[server(default)] contact: String,
    #[server(default)] name: String,
    #[server(default)] relationship: String,
    #[server(default)] phone: String,
) -> Result<(), ServerFnError> {
    let r = auth::in_session(async |c, user| {
        if let Err(m) = may(c, &user, &id, authorize::Action::EditPersonal).await? {
            return Ok(Err(m));
        }
        employees::save_contact(c, &user, &id, &contact, [&name, &relationship, &phone]).await
    })
    .await
    .map_err(|e| internal("save contact", e))?;
    contact_saved(&id, r)
}

/// S9 Emergency contacts (#72): removes one, or moves it "up" or "down" from `from`, for `EditPersonal`.
#[server]
pub async fn change_contact(
    id: String,
    contact: String,
    change: String,
    #[server(default)] from: String,
) -> Result<(), ServerFnError> {
    let r = auth::in_session(async |c, user| {
        if let Err(m) = may(c, &user, &id, authorize::Action::EditPersonal).await? {
            return Ok(Err(m));
        }
        let from = from.parse().ok();
        employees::change_contact(c, &user, &id, &contact, &change, from).await
    })
    .await
    .map_err(|e| internal("change contact", e))?;
    contact_saved(&id, r)
}

#[cfg(feature = "ssr")]
fn contact_saved(id: &str, r: Option<Result<(), String>>) -> Result<(), ServerFnError> {
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("/people/{id}?saved=emergency"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(NO_ONE)),
    }
}

/// An Employee as `authorize` sees them, from their id and their Manager's.
#[cfg(feature = "ssr")]
fn employee_target(id: &str, manager_id: Option<String>) -> sqlx::Result<authorize::Target> {
    let uuid = |s: &str| s.parse().map_err(|e| sqlx::Error::Decode(Box::new(e)));
    Ok(authorize::Target::Employee {
        id: uuid(id)?,
        manager_id: manager_id.as_deref().map(uuid).transpose()?,
    })
}

/// Saves one S9 section in place (#69), for `EditJob` or `EditPersonal`, then shows the
/// profile with the section saved. A refusal comes back as lines the form reads (see
/// `employees::save`).
#[server]
pub async fn save_profile(
    id: String,
    section: String,
    version: i32,
    #[server(default)] values: std::collections::BTreeMap<String, String>,
    #[server(default)] opened: std::collections::BTreeMap<String, String>,
    #[server(default)] force: Option<String>,
) -> Result<(), ServerFnError> {
    use authorize::{Action, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let manager_id: Option<Option<String>> = sqlx::query_scalar(
            "select manager_id::text from employee where id::text = $1 and delete_after is null",
        )
        .bind(&id)
        .fetch_optional(&mut *c)
        .await?;
        let Some(manager_id) = manager_id else {
            return Ok(Err(NO_ONE.to_owned()));
        };
        let action = match section.as_str() {
            "job" => Action::EditJob,
            _ => Action::EditPersonal,
        };
        if authorize(&me, action, &employee_target(&id, manager_id)?).is_err() {
            return Ok(Err("Only HR admins can edit this.".to_owned()));
        }
        employees::save(
            c,
            &user,
            &id,
            &section,
            version,
            &values,
            &opened,
            force.is_some(),
        )
        .await
    })
    .await
    .map_err(|e| internal("save profile", e))?;
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("/people/{id}?saved={section}"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(NO_ONE)),
    }
}

/// S8 People directory (#68): everyone in the Company for an HR admin (`ViewDirectory` of the
/// whole Company), otherwise only the signed-in Manager's Direct reports (#77); empty for
/// anyone with none.
#[server]
pub async fn people() -> Result<Vec<Person>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let hr = authorize(&me, Action::ViewDirectory, &Target::Company).is_ok();
        employees::directory(c, hr, &me.employee_id.to_string())
            .await
            .map(Some)
    })
    .await
    .map_err(|e| internal("people", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your people."))
}

/// One row of S19's Departments or Document kinds as the form sends it: an empty `id` is a new
/// one; `sensitive` (Document kinds) and `archived` are `Some` when set.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ListRow {
    pub id: String,
    pub name: String,
    pub sensitive: Option<String>,
    pub archived: Option<String>,
}

/// The Company's active Departments, or with `kinds` its Document kinds, for an HR admin
/// (`ManageSettings`).
#[server]
pub async fn company_list(kinds: bool) -> Result<Vec<Named>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        match authorize(&me, Action::ManageSettings, &Target::Company) {
            Ok(()) => settings::named(c, kinds).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|e| internal("company list", e))?;
    r.flatten().ok_or_else(|| ServerFnError::new(DENIED))
}

/// S19 Departments, or Document kinds when `kinds` is sent. A row that doesn't validate comes
/// back as "<row>:<problem>", for the form to mark.
#[server]
pub async fn save_company_list(
    #[server(default)] rows: Vec<ListRow>,
    #[server(default)] kinds: Option<String>,
    #[server(default)] settings: Option<String>,
) -> Result<(), ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let kinds = kinds.is_some();
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        if authorize(&me, Action::ManageSettings, &Target::Company).is_err() {
            return Ok(Err(None));
        }
        Ok(settings::save_named(c, &user, kinds, &rows)
            .await?
            .map_err(Some))
    })
    .await
    .map_err(|e| internal("save company list", e))?;
    let section = if kinds {
        "document_kinds"
    } else {
        "departments"
    };
    match r {
        Some(Ok(())) => {
            saved(settings, section, &format!("/settings?section={section}"));
            Ok(())
        }
        Some(Err(Some((row, problem)))) => Err(ServerFnError::new(format!("{row}:{problem}"))),
        _ => Err(ServerFnError::new(DENIED)),
    }
}

/// S3's data for an HR admin (`ManageSettings`); `None` for everyone else.
#[server]
pub async fn setup_status() -> Result<
    Option<(
        String,
        String,
        String,
        i32,
        Option<String>,
        Option<String>,
        bool,
        bool,
        bool,
        bool,
    )>,
    ServerFnError,
> {
    use authorize::{Action, Target, actor, authorize};
    auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        match authorize(&me, Action::ManageSettings, &Target::Company) {
            Ok(()) => settings::setup(c, &user).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map(Option::flatten)
    .map_err(|e| internal("setup status", e))
}

/// S4 step 1. A field that doesn't validate comes back as its name, for the form to mark.
#[server]
pub async fn save_company(
    name: String,
    currency: String,
    date_format: String,
    number_format: String,
    retention_months: String,
    time_zone: String,
    #[server(default)] settings: Option<String>,
) -> Result<(), ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let Ok(retention) = retention_months.parse() else {
        return Err(ServerFnError::new("retention_months"));
    };
    let new = (
        name,
        currency,
        date_format,
        number_format,
        retention,
        time_zone,
    );
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        if authorize(&me, Action::ManageSettings, &Target::Company).is_err() {
            return Ok(Err(DENIED));
        }
        settings::save_company(c, &user, new).await
    })
    .await
    .map_err(|e| internal("save company", e))?;
    match r {
        Some(Ok(())) => {
            saved(settings, "company", "/setup?step=leave");
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(DENIED)),
    }
}

/// Closes the Company's account (S19, #224): `name` is its name, typed to confirm. Everyone is
/// signed out, this browser too.
#[server]
pub async fn close_company(name: String) -> Result<(), ServerFnError> {
    let r = auth::in_session(async |c, user| settings::close(c, &user, &name).await)
        .await
        .map_err(|e| internal("close company", e))?;
    match r {
        Some(Ok(())) => {
            // the session is gone already; this clears its cookie
            let cookie = auth::sign_out(&expect_context(), None)
                .await
                .map_err(|e| internal("close company", e))?;
            set_cookie(&cookie);
            leptos_axum::redirect("/sign-in?state=closed");
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(DENIED)),
    }
}

/// A rail destination: its label, path and 24px icon (from `designs/nav.js` and the E1 tab bar).
type Destination = (&'static str, &'static str, &'static str);

const INBOX: &str = r#"<path d="M4 13h4l2 3h4l2-3h4M4 13l2-8h12l2 8v6H4z"/>"#;
const PEOPLE: &str = r#"<circle cx="9" cy="8" r="3.5"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6M16 4.5a3.5 3.5 0 010 7M21 20c0-2.6-1.6-4.8-4-5.6"/>"#;
const LEAVE: &str =
    r#"<rect x="3.5" y="5" width="17" height="15" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/>"#;
const PAYROLL: &str = r#"<path d="M6 3h9l4 4v14H6zM14 3v5h5M9 13h7M9 17h5"/>"#;
const SETTINGS: &str = r#"<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>"#;
const PERSON: &str = r#"<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4.4 3.6-8 8-8s8 3.6 8 8"/>"#;
const HOME: &str = r#"<path d="M3 11l9-7 9 7v9H3z"/>"#;
const BELL: &str = r#"<path d="M6 16V11a6 6 0 1112 0v5l2 2H4zM10 20a2 2 0 004 0"/>"#;

/// The rail per Role (design-system §9). Hiding a destination is a convenience; the server
/// functions behind it still call `authorize()`. Only `/` exists yet; the rest arrive with
/// their screens.
fn destinations(hr: bool, manager: bool) -> &'static [Destination] {
    if hr {
        &[
            ("Inbox", "/", INBOX),
            ("People", "/people", PEOPLE),
            ("Leave", "/leave", LEAVE),
            ("Payroll", "/payroll", PAYROLL),
            ("Settings", "/settings", SETTINGS),
        ]
    } else if manager {
        &[
            ("Inbox", "/", INBOX),
            ("My team", "/team", PEOPLE),
            ("Leave", "/leave", LEAVE),
            ("Me", "/me", PERSON),
        ]
    } else {
        // shortcut: the Employee desktop rail isn't designed; it reuses E1's phone tabs until it is.
        &[
            ("Home", "/", HOME),
            ("Leave", "/leave", LEAVE),
            ("Profile", "/me", PERSON),
            ("Notifications", "/notifications", BELL),
        ]
    }
}

/// The signed-in frame stays mounted as its child route changes.
#[component]
fn SignedIn() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let path = leptos_router::hooks::use_location().pathname;
    let sign_out = ServerAction::<SignOut>::new();
    // the command palette and shortcuts list (#128), opened from the top bar or a key
    let (palette, help) = (RwSignal::new(false), RwSignal::new(false));
    // shared by HR's home and the rail's Inbox count, which a fix changes
    let fix = ServerAction::<inbox::FixImportRow>::new();
    provide_context(fix);
    let decide = ServerAction::<inbox::DecideChange>::new();
    provide_context(decide);
    let decide_leave = ServerAction::<decide_leave::DecideLeave>::new();
    provide_context(decide_leave);
    // HR's Inbox count, or an Employee's unread Notifications (#113); refetched after a fix and
    // on each navigation (an import adds rows)
    let count = Resource::new(
        move || {
            (
                fix.version().get(),
                decide.version().get(),
                decide_leave.version().get(),
                path.get(),
            )
        },
        move |(_, _, _, path)| async move {
            match me.await {
                Ok(Some((_, true, _))) => inbox::inbox_count().await.ok(),
                Ok(Some((_, false, true))) => decide_leave::leave_count().await.ok(),
                // none on E5 itself, which marks them read
                Ok(Some((_, false, false))) if path != "/notifications" => {
                    phone::unread_count().await.ok()
                }
                _ => None,
            }
        },
    );
    view! {
        <session::SessionGuard/>
        <div class="app [&:not(:has(>nav))]:contents max-md:[&:has(>.tabbar)]:block">
            // a Transition, so a refetched count doesn't blank the rail
            <Transition fallback=|| ()>
                {move || Suspend::new(async move {
                    match me.await {
                        Ok(Some((_, hr, manager))) => {
                            let badge = count.await.filter(|n| *n > 0);
                            let links = destinations(hr, manager);
                            // an Employee's phone gets the tab bar instead (design-system §11)
                            let phone = !hr && !manager;
                            Some(view! {
                                <keys::Keys links hr manager palette help/>
                                <Rail links badge phone/>
                                {phone.then(|| view! { <phone::TabBar links badge/> })}
                            })
                        }
                        _ => None,
                    }
                })}
            </Transition>
            <div class="flex flex-col">
                <Suspense fallback=|| ()>
                    {move || Suspend::new(async move {
                        match me.await {
                            Ok(Some((_, hr, manager))) => {
                                let rail = destinations(hr, manager);
                                let crumb = move || {
                                    let path = path.get();
                                    rail.iter()
                                        .skip(1)
                                        .find(|(_, href, _)| {
                                            path.strip_prefix(href).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                                        })
                                        .unwrap_or(&rail[0])
                                        .0
                                };
                                // shortcut: Sign out moves into a person menu once there is one
                                Some(view! {
                                    <header class="top">
                                        <span class="crumb"><b>{crumb}</b></span>
                                        <keys::KeysButtons palette help/>
                                        <ActionForm action=sign_out attr:class="max-md:ml-auto">
                                            <button type="submit" class="btn" disabled=move || sign_out.pending().get()>"Sign out"</button>
                                        </ActionForm>
                                    </header>
                                })
                            }
                            _ => None,
                        }
                    })}
                </Suspense>
                // Child forms hydrate independently of the session-dependent chrome.
                <Outlet/>
                <Suspense fallback=|| ()>
                    {move || Suspend::new(async move {
                        me.await.ok().flatten().map(|(company, hr, manager)| view! { <Footer company phone=!hr && !manager/> })
                    })}
                </Suspense>
            </div>
        </div>
    }
}

/// The signed-in footer (design-system §13): scrolls with the page, and on an Employee's phone
/// clears the fixed tab bar.
// shortcut: no Help link yet, as there's no Help page; add it (and Status) once one exists.
#[component]
fn Footer(company: String, phone: bool) -> impl IntoView {
    // GIT_SHA is set by the image build (Dockerfile); local builds say "dev"
    let version = option_env!("GIT_SHA").map_or("dev", |s| &s[..s.len().min(7)]);
    view! {
        <footer class="mt-auto flex flex-wrap items-center gap-x-4 gap-y-1 border-t border-line px-6 py-3 text-xs text-ink-3"
            class=("max-md:pb-[calc(68px+env(safe-area-inset-bottom))]", phone)>
            <span>"© HRMS · "{company}</span>
            <span class="ml-auto flex flex-wrap items-center gap-x-4">
                <a class="inline-flex items-center max-md:min-h-11 hover:underline" href="/privacy">"Privacy"</a>
                <a class="inline-flex items-center max-md:min-h-11 hover:underline" href="/terms">"Terms"</a>
                <span>"Version "{version}</span>
            </span>
        </footer>
    }
}

#[component]
fn Rail(links: &'static [Destination], badge: Option<i64>, phone: bool) -> impl IntoView {
    view! {
        <nav class=if phone { "nav max-md:hidden" } else { "nav" } aria-label="Main">
            <div class="logo" aria-hidden="true">"H"</div>
            {links.iter().map(|&(label, href, icon)| view! {
                <A href=href exact=true>
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"
                        aria-hidden="true" inner_html=icon></svg>
                    {label}
                    {badge.filter(|_| href == if phone { "/notifications" } else { "/" }).map(|n| view! {
                        <span class="sr-only">{if phone { format!(", {n} unread") } else { format!(", {n} need you") }}</span>
                        <span class="badge" aria-hidden="true">{n}</span>
                    })}
                </A>
            }).collect_view()}
        </nav>
    }
}

/// The 404: an unknown address, or a rail destination whose screen isn't built yet.
#[component]
fn NotFound() -> impl IntoView {
    #[cfg(feature = "ssr")]
    if let Some(r) = use_context::<leptos_axum::ResponseOptions>() {
        r.set_status(axum::http::StatusCode::NOT_FOUND);
    }
    view! {
        <main class=STATUS_MAIN>
            <Status code=404 icon=SEARCH title="This page isn't here"
                text="It may not be built yet, or the address may have changed. Nothing you saved is affected.">
                <a class="btn pri" href="/">"Back to home"</a>
            </Status>
        </main>
    }
}

/// The 403: an HR-only page opened by someone who isn't an HR admin.
// shortcut: this and the 500 (`Failed`) stream after the headers, so the response is still a
// 200; set the status with a blocking resource if a client ever needs the code.
#[component]
fn Forbidden() -> impl IntoView {
    view! {
        <main class=STATUS_MAIN>
            <Status code=403 icon=LOCK title="This page is for HR admins"
                text="Your account can't open it. If you need something here, ask your HR admin.">
                <a class="btn pri" href="/">"Back to home"</a>
            </Status>
        </main>
    }
}

const STATUS_MAIN: &str = "grid min-h-[calc(100vh-var(--size-topbar))] place-items-center p-6";
const SEARCH: &str = r#"<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5M8.5 11h5"/>"#;
const LOCK: &str = r#"<rect x="5" y="10.5" width="14" height="9.5" rx="2"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5"/>"#;
const ALERT: &str = r#"<path d="M12 4l9 16H3z"/><path d="M12 10v4.5M12 17.5v.01"/>"#;

/// The 403, 404 and 500 frame: the code on an icon, what happened, and the way on.
#[component]
fn Status(
    code: u16,
    icon: &'static str,
    title: &'static str,
    text: &'static str,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="mx-auto grid max-w-[400px] justify-items-center gap-4 text-center">
            <div class="relative mb-2 grid size-24 place-items-center rounded-full bg-action-tint text-action">
                <svg class="size-10" viewBox="0 0 24 24" fill="none" stroke="currentColor"
                    stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" inner_html=icon></svg>
                <span class="absolute -right-1 -top-1 rounded-full border border-line bg-surface px-2 text-xs font-semibold text-ink-2 tabular-nums">{code}</span>
            </div>
            <h1 class="text-xl font-semibold text-ink">{title}</h1>
            <p class="text-md text-ink-2">{text}</p>
            <div class="mt-2 flex gap-2">{children()}</div>
        </div>
    }
}

/// What a page or section shows when its data didn't load (design-system §13): why, that nothing
/// was lost, and Retry. A whole `page` that failed on our side gets the 500 frame.
#[component]
fn Failed(
    message: String,
    #[prop(into)] retry: Callback<()>,
    #[prop(optional)] page: bool,
) -> impl IntoView {
    let m = message;
    let ours = m == INTERNAL;
    let again = move || view! { <button type="button" class="btn" on:click=move |_| retry.run(())>"Retry"</button> };
    if page && ours {
        return view! {
            <Status code=500 icon=ALERT title="This page didn't load"
                text="Something went wrong on our side. Nothing you saved is affected. Select Retry to try again.">
                {again()}
                <a class="btn" href="/">"Back to home"</a>
            </Status>
        }
        .into_any();
    }
    let m = if ours {
        "This didn't load: something went wrong on our side. Nothing you saved is affected."
            .to_owned()
    } else {
        m
    };
    view! {
        <div role="alert" class="flex flex-wrap items-center gap-3 rounded-md border border-danger-line bg-danger-tint px-4 py-3 text-sm font-medium text-danger">
            <span class="flex-1">{m}</span>
            {again()}
        </div>
    }
    .into_any()
}

/// "You're offline" while the browser has no connection (§13). Nothing is queued to send later.
#[component]
fn Offline() -> impl IntoView {
    let offline = RwSignal::new(false);
    let off = window_event_listener_untyped("offline", move |_| offline.set(true));
    let on = window_event_listener_untyped("online", move |_| offline.set(false));
    on_cleanup(move || {
        off.remove();
        on.remove();
    });
    view! {
        // a live region, not role="status", so it never stands in for a page's own status
        <div aria-live="polite">
            {move || offline.get().then(|| view! {
                <p class="border-b border-pending-line bg-pending-tint px-4 py-2 text-center text-sm font-medium text-pending">
                    "You're offline. Nothing can be saved until the connection is back."
                </p>
            })}
        </div>
    }
}

#[component]
fn HomePage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let setup = Resource::new(|| (), |_| setup_status());
    let fix = expect_context::<ServerAction<inbox::FixImportRow>>();
    let decide = expect_context::<ServerAction<inbox::DecideChange>>();
    let decide_leave = expect_context::<ServerAction<decide_leave::DecideLeave>>();
    // HR (who sees the checklist) has the whole inbox; a Manager, their team's leave
    let rows = Resource::new(
        move || {
            (
                fix.version().get(),
                decide.version().get(),
                decide_leave.version().get(),
            )
        },
        move |_| async move {
            match (setup.await, me.await) {
                (Ok(Some(_)), _) => Some((
                    payroll::payroll_due().await,
                    inbox::rows_to_fix().await,
                    decide_leave::leave_queue().await,
                    inbox::approvals().await,
                )),
                (Ok(None), Ok(Some((_, false, true)))) => Some((
                    Ok(payroll::Pinned::default()),
                    Ok(vec![]),
                    decide_leave::leave_queue().await,
                    Ok(vec![]),
                )),
                _ => None,
            }
        },
    );
    view! {
        <Suspense fallback=|| view! { <main class="p-6"><Skeleton/></main> }>
            {move || Suspend::new(async move {
                match me.await {
                    // E1 is the Employee's home; HR admins and managers are unchanged
                    Ok(Some((_, false, false))) => view! { <phone::Home/> }.into_any(),
                    Ok(Some((name, _, manager))) => {
                        let page = match setup.await {
                            Ok(Some(s)) => {
                                let done = steps_done(&s).iter().all(|d| *d);
                                inbox::home(rows.await, fix, decide, decide_leave, view! { <Checklist setup=s/> }.into_any(), done, true)
                            }
                            Ok(None) if manager => inbox::home(rows.await, fix, decide, decide_leave, ().into_any(), true, false),
                            Ok(None) => view! { <h1 class="text-xl font-semibold text-ink">{name}</h1> }.into_any(),
                            r => {
                                let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                                view! { <Failed message=m retry=move |_| setup.refetch() page=true/> }.into_any()
                            }
                        };
                        view! {
                            <main class="grid gap-2 p-6">
                                {page}
                            </main>
                        }.into_any()
                    }
                    Ok(None) => view! { <home::Homepage/> }.into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="grid gap-2 p-6"><Failed message=m retry=move |_| me.refetch() page=true/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// S3's five steps: id, name, minutes, what it does, what you'll need, call to action.
const STEPS: [(&str, &str, i32, &str, &str, &str); 5] = [
    (
        "company",
        "Company and formats",
        2,
        "Currency, date and number format, and how long to keep records of people who leave.",
        "Nothing. Sensible defaults are filled in for you",
        "Set company and formats",
    ),
    (
        "leave",
        "Leave policy",
        5,
        "The kinds of leave people can take, how many days each gets a year, and whether unused days carry over.",
        "Your current leave rules, if they're written down",
        "Set leave policy",
    ),
    (
        "holidays",
        "Holidays",
        3,
        "The days your company is closed. They aren't counted when people request leave.",
        "Your company's list of days off for this year and next. You can paste it",
        "Add holidays",
    ),
    (
        "import",
        "Import people",
        10,
        "Upload the spreadsheet you use now. Columns are matched to fields for you, valid rows import straight away, and rows with problems wait in your inbox to fix.",
        "Your staff spreadsheet as a CSV file, up to 10 MB",
        "Import people",
    ),
    (
        "invite",
        "Invite your team",
        5,
        "Copy a link for each person so they can set a password and add their own personal, bank and emergency details from their phone.",
        "People in HRMS first. Import them in the step before",
        "Invite your team",
    ),
];

/// Which of S3's steps are done, from `setup_status`.
fn steps_done(s: &Setup) -> [bool; 5] {
    [s.4.is_some(), s.6, s.7, s.8, s.9]
}

/// `setup_status`'s data: company, currency, date format, retention months, formats saved by
/// and on, leave policy set, holidays added, people imported, team invited.
type Setup = (
    String,
    String,
    String,
    i32,
    Option<String>,
    Option<String>,
    bool,
    bool,
    bool,
    bool,
);

const CHECK: &str = r#"<path d="M5 12l4 4 10-10"/>"#;

/// S3, the HR inbox's day-one state (#36). Each step's status comes from the data; skipping
/// only moves the selection, so a skipped step stays open.
#[component]
fn Checklist(setup: Setup) -> impl IntoView {
    let done = steps_done(&setup);
    let (company, currency, date_format, retention, by, on, ..) = setup;
    let count = done.iter().filter(|d| **d).count();
    let next = done.iter().position(|d| !d);
    let minutes: i32 = STEPS
        .iter()
        .zip(done)
        .filter(|(_, d)| !d)
        .map(|(s, _)| s.2)
        .sum();
    let selected = RwSignal::new(next.unwrap_or(0));
    let set_by = by.map(|b| {
        format!(
            "{b}, {}",
            format::date(&on.unwrap_or_default(), &date_format)
        )
    });
    let years = if retention % 12 == 0 {
        format!("{} years", retention / 12)
    } else {
        format!("{retention} months")
    };
    let company_summary = format!(
        "{currency} · dates like {} · records kept {years} after someone leaves",
        format::date("2025-11-22", &date_format)
    );
    let skip = move || {
        let at = selected.get();
        if let Some(n) = (1..5).map(|k| (at + k) % 5).find(|&i| !done[i]) {
            selected.set(n);
        }
    };
    let row = move |i: usize| {
        let (_, name, min, ..) = STEPS[i];
        let status = if done[i] {
            "Done".to_owned()
        } else if Some(i) == next {
            format!("Next · about {min} min")
        } else {
            format!("About {min} min")
        };
        view! {
            <button type="button" on:click=move |_| selected.set(i)
                aria-pressed=move || (selected.get() == i).to_string()
                class="grid w-full cursor-pointer grid-cols-[32px_minmax(0,1fr)_auto] items-center gap-3 border-t border-line-2 px-5 py-3 text-left hover:bg-surface-hover aria-pressed:bg-action-tint aria-pressed:shadow-[inset_0_0_0_1.5px_var(--color-action)]">
                <span class=if done[i] {
                    "grid size-7 place-items-center rounded-full bg-ok-tint text-ok"
                } else {
                    "grid size-7 place-items-center rounded-full border border-line-input text-xs font-semibold text-ink-2"
                }>
                    {if done[i] {
                        view! { <svg class="size-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor"
                            stroke-width="2.6" aria-hidden="true" inner_html=CHECK></svg> }.into_any()
                    } else {
                        (i + 1).to_string().into_any()
                    }}
                </span>
                <span>
                    <b class="block font-medium">{name}</b>
                    <span class="block text-xs text-ink-3">{status}</span>
                </span>
                {(Some(i) == next).then(|| view! { <span class="chip pending">"Next"</span> })}
            </button>
        }
    };
    let group = move |title: &'static str, want: bool| {
        let rows: Vec<usize> = (0..5).filter(|&i| done[i] == want).collect();
        (!rows.is_empty()).then(|| {
            view! {
                <h2 class="px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3">{title}</h2>
                {rows.into_iter().map(row).collect_view()}
            }
        })
    };
    let card = move || {
        let i = selected.get();
        let (id, name, min, what, need, cta) = STEPS[i];
        let href = if id == "company" {
            "/setup".to_owned()
        } else {
            format!("/setup?step={id}")
        };
        view! {
            <article class="max-w-190 rounded-lg border border-line bg-surface" aria-labelledby="step-heading">
                <div class="border-b border-line px-6 py-5">
                    <div class="text-sm text-ink-3">{format!("Step {} of 5 · about {min} minutes", i + 1)}</div>
                    <h2 id="step-heading" class="mt-0.5 text-xl font-semibold text-ink">{name}</h2>
                </div>
                {(done[i] && i == 0).then(|| view! {
                    <p class="mx-6 mt-5 mb-1 rounded-sm bg-ok-tint px-3 py-2 text-sm text-ok">
                        {format!("Done. {company_summary}")}
                    </p>
                })}
                <dl class="px-6 pt-2 pb-4">
                    <div class=ROW><dt class="text-sm text-ink-3">"What it does"</dt><dd>{what}</dd></div>
                    <div class=ROW><dt class="text-sm text-ink-3">"You'll need"</dt><dd>{need}</dd></div>
                    {(done[i] && i == 0).then(|| view! {
                        <div class=ROW><dt class="text-sm text-ink-3">"Set by"</dt>
                            <dd class="font-medium">{set_by.clone()}</dd></div>
                    })}
                </dl>
                <div class="flex flex-wrap items-center gap-2 border-t border-line px-6 py-4">
                    {if done[i] {
                        view! {
                            <span class="mr-auto text-sm text-ink-2">"You can change this any time in Settings"</span>
                            <a class="btn edit" href=href>{format!("Change {}", name.to_lowercase())}</a>
                        }.into_any()
                    } else {
                        view! {
                            <span class="mr-auto text-sm text-ink-2">"Saved as you go. Stop any time"</span>
                            <button type="button" class="btn" on:click=move |_| skip()>"Skip for now"</button>
                            <a class=if Some(i) == next { "btn pri" } else { "btn edit" } href=href>{cta}</a>
                        }.into_any()
                    }}
                </div>
            </article>
        }
    };
    view! {
        <div class="-m-6 grid min-[900px]:grid-cols-[300px_minmax(0,1fr)] min-[1100px]:grid-cols-[340px_minmax(0,1fr)] min-[1280px]:grid-cols-[400px_minmax(0,1fr)]">
            <section class="border-line bg-surface min-[900px]:border-r" aria-label="Setup steps">
                <div class="border-b border-line px-5 pt-5 pb-4">
                    <h1 class="text-xl font-semibold text-ink">{format!("Set up {company}")}</h1>
                    <p class="mt-1 mb-3 text-ink-2">
                        "Do these in order, or skip one and come back. Your inbox takes over when you're done."
                    </p>
                    <div class="h-1.5 overflow-hidden rounded-md bg-line-2" role="progressbar"
                        aria-label="Setup progress" aria-valuemin="0" aria-valuemax="5" aria-valuenow=count>
                        // a class, not a style attribute: the CSP blocks inline styles
                        <span class=["w-0", "w-1/5", "w-2/5", "w-3/5", "w-4/5", "w-full"][count].to_owned() + " block h-full bg-ok"></span>
                    </div>
                    <div class="mt-2 text-sm text-ink-2">
                        {if count == 5 { "Setup done".to_owned() } else { format!("{count} of 5 done · about {minutes} minutes left") }}
                    </div>
                </div>
                {group("To do", false)}
                {group("Done", true)}
            </section>
            <section class="p-6" aria-live="polite">
                {(count == 5).then(|| view! {
                    <div class="mb-4 max-w-190 rounded-lg bg-ok-tint px-5 py-4 font-medium text-ok" role="status">
                        "Setup done. Your inbox takes over from here"
                        <p class="mt-0.5 font-regular text-ink-2">
                            "Requests, profile changes and reminders will show up in this list. Change any of these in Settings."
                        </p>
                    </div>
                })}
                {card}
            </section>
        </div>
    }
}

const ROW: &str = "grid grid-cols-[var(--size-label-col)_minmax(0,1fr)] gap-4 max-md:grid-cols-1 max-md:gap-0.5 wrap-anywhere border-t border-line-2 py-2.5 first:border-t-0";

/// One labelled input; `hint` sits under it and describes it.
#[component]
fn Field(
    label: &'static str,
    name: &'static str,
    #[prop(default = "text")] kind: &'static str,
    autocomplete: &'static str,
    #[prop(optional)] hint: Option<&'static str>,
) -> impl IntoView {
    let hint_id = format!("{name}-hint");
    view! {
        <label class="flex flex-col gap-1.5 text-sm font-medium text-ink-2">
            {label}
            <input class=INPUT type=kind name=name autocomplete=autocomplete required
                aria-describedby=hint.map(|_| hint_id.clone())/>
            {hint.map(|h| view! { <span id=hint_id class="text-xs font-regular text-ink-3">{h}</span> })}
        </label>
    }
}

const INPUT: &str = "h-(--size-input) w-full rounded-sm border border-line-input px-2.5 text-md text-ink \
    focus:border-action focus:outline-2 focus:outline-action";

/// The password input with its Show/Hide button.
#[component]
fn PasswordField(
    autocomplete: &'static str,
    #[prop(optional)] hint: Option<&'static str>,
) -> impl IntoView {
    let shown = RwSignal::new(false);
    view! {
        <div class="flex flex-col gap-1.5 text-sm font-medium text-ink-2">
            <label for="password">"Password"</label>
            <span class="relative">
                <input id="password" class=INPUT.to_owned() + " pr-16" name="password" required
                    type=move || if shown.get() { "text" } else { "password" }
                    autocomplete=autocomplete aria-describedby=hint.map(|_| "password-hint")/>
                <button type="button" aria-pressed=move || shown.get().to_string()
                    class="absolute top-1 right-1 h-7 rounded-xs px-2 text-sm font-medium text-action max-md:top-0 max-md:right-0 max-md:h-11"
                    on:click=move |_| shown.update(|s| *s = !*s)>
                    {move || if shown.get() { "Hide" } else { "Show" }}
                    <span class="sr-only">" password"</span>
                </button>
            </span>
            {hint.map(|h| view! { <span id="password-hint" class="text-xs font-regular text-ink-3">{h}</span> })}
        </div>
    }
}

/// The message of a failed server action; the server only ever sends ones meant for people.
fn failure<T: 'static>(r: Option<Result<T, ServerFnError>>) -> Option<String> {
    r?.err().map(|e| match e {
        ServerFnError::ServerError(m) => m,
        _ => INTERNAL.to_owned(),
    })
}

/// S1's frame, shared by sign-up and sign-in: the brand, a card with a heading and lead,
/// the form, and the link to the other mode.
#[component]
fn AuthCard(
    title: &'static str,
    lead: &'static str,
    children: Children,
    switch: AnyView,
) -> impl IntoView {
    // Someone already signed in (Back after signing in, an old tab) goes home, and the form page
    // leaves the history. Blocking, so the server can redirect before it sends the page.
    let me = Resource::new_blocking(|| (), |_| signed_in());
    let home = NavigateOptions {
        replace: true,
        ..Default::default()
    };
    view! {
        <Title text=format!("{title} — HRMS")/>
        <Suspense fallback=|| ()>
            {move || { let home = home.clone(); Suspend::new(async move {
                matches!(me.await, Ok(Some(_))).then(|| view! { <Redirect path="/" options=home/> })
            })}}
        </Suspense>
        <main hidden=move || !matches!(me.get(), Some(Ok(None) | Err(_)))>
        <a href="/" class="flex w-fit items-center gap-2.5 px-8 py-5 font-semibold text-ink">
            <span class="logo !m-0" aria-hidden="true">"H"</span>
            "HRMS"
        </a>
        <div class="grid auto-cols-auto justify-center px-6 pt-4 pb-16 min-[900px]:pt-12">
            <div class="w-[min(420px,calc(100vw-48px))] rounded-lg border border-line bg-surface p-8">
                <a class="link -mt-3 mb-2 inline-flex min-h-11 items-center gap-1.5 text-sm" href="/">
                    <svg class="size-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"
                        stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 12H5M11 18l-6-6 6-6"/></svg>
                    "Back to home"
                </a>
                <h1 class="mb-1 text-xl font-semibold text-ink">{title}</h1>
                <p class="mb-6 text-ink-2">{lead}</p>
                {children()}
                <p class="mt-5 border-t border-line-2 pt-5 text-sm text-ink-2">{switch}</p>
            </div>
        </div>
        </main>
    }
}

#[component]
fn Alert(message: Signal<Option<String>>) -> impl IntoView {
    move || {
        message.get().map(|m| view! {
        <div role="alert" class="rounded-md border border-danger-line bg-danger-tint px-4 py-3 text-sm font-medium text-danger">{m}</div>
    })
    }
}

/// Pending for a plain `<form method="post">`, which loads a new page: on from submit, and off
/// again when Back brings this page out of the bfcache with the button still disabled.
/// shortcut: before hydration a fast second click still sends twice. The server makes that write
/// nothing extra, but some second sends show an error (sign-up, accept invite), fix those if seen.
pub(crate) fn sending() -> RwSignal<bool> {
    let sent = RwSignal::new(false);
    let back = window_event_listener_untyped("pageshow", move |_| sent.set(false));
    on_cleanup(move || back.remove());
    sent
}

#[component]
fn Submit(pending: Signal<bool>, idle: &'static str, busy: &'static str) -> impl IntoView {
    view! {
        <button type="submit" class="btn pri mt-1 min-h-10 w-full justify-center max-md:min-h-11"
            disabled=move || pending.get() aria-busy=move || pending.get().to_string()>
            {move || pending.get().then(|| view! {
                <span aria-hidden="true" class="size-3.5 animate-spin rounded-full border-2 border-white/40 border-t-white motion-reduce:animate-none"></span>
            })}
            {move || if pending.get() { busy } else { idle }}
        </button>
    }
}

#[component]
fn SignUpPage() -> impl IntoView {
    let action = ServerAction::<SignUp>::new();
    let time_zone = RwSignal::new(String::new());
    // effects run only in the browser, the one place that knows its time zone
    Effect::new(move |_| {
        #[cfg(feature = "hydrate")]
        {
            use leptos::web_sys::js_sys::{Array, Intl::DateTimeFormat, Object, Reflect};
            let options = DateTimeFormat::new(&Array::new(), &Object::new()).resolved_options();
            if let Some(tz) = Reflect::get(&options, &"timeZone".into())
                .ok()
                .and_then(|v| v.as_string())
            {
                time_zone.set(tz);
            }
        }
    });
    let switch =
        view! { "Already have an account? " <a class="link" href="/sign-in">"Sign in"</a> };
    view! {
        <AuthCard title="Create your account" lead="Free while you set up. No card, no sales call."
            switch=switch.into_any()>
            <ActionForm action attr:class="grid gap-4" attr:novalidate=true>
                <Alert message=Signal::derive(move || failure(action.value().get()))/>
                <Field label="First name" name="first_name" autocomplete="given-name"/>
                <Field label="Last name" name="last_name" autocomplete="family-name"/>
                <Field label="Work email" name="email" kind="email" autocomplete="email"/>
                <PasswordField autocomplete="new-password" hint="At least 12 characters. A short phrase works well"/>
                <Field label="Company name" name="company_name" autocomplete="organization"
                    hint="Shown to your team on their invites"/>
                // empty until hydrated; then sign-up stores UTC, changeable in Settings
                <input type="hidden" name="time_zone" value=time_zone/>
                <Submit pending=action.pending().into() idle="Create account" busy="Creating your account"/>
            </ActionForm>
        </AuthCard>
    }
}

#[component]
fn SignInPage() -> impl IntoView {
    let action = ServerAction::<SignIn>::new();
    let query = leptos_router::hooks::use_query_map();
    let closed = move || query.read().get("state").as_deref() == Some("closed");
    let switch = view! { "New to HRMS? " <a class="link" href="/sign-up">"Create an account"</a> };
    view! {
        <AuthCard title="Sign in" lead="To your company's HRMS." switch=switch.into_any()>
            <ActionForm action attr:class="grid gap-4" attr:novalidate=true>
                {move || closed().then(|| view! {
                    <p role="status" class="text-sm font-medium text-ink">
                        "Your company's account is closed. Its data is deleted 30 days after closing."
                    </p>
                })}
                <Alert message=Signal::derive(move || failure(action.value().get()))/>
                <Field label="Work email" name="email" kind="email" autocomplete="email"/>
                <PasswordField autocomplete="current-password"/>
                <Submit pending=action.pending().into() idle="Sign in" busy="Signing in"/>
            </ActionForm>
        </AuthCard>
    }
}

/// Counts CompanyPage's successful saves. A repeat save doesn't redirect (it is already on the
/// saved URL), so the open form is rebuilt on this as well as on a move.
#[derive(Clone, Copy)]
struct Saves(RwSignal<u32>);

/// After a successful save, rebuilds CompanyPage's open form so it shows what was stored.
fn count_save(ok: bool) {
    if ok {
        expect_context::<Saves>().0.update(|n| *n += 1);
    }
}

/// The Company's settings in the signed-in shell: S4's setup steps (`/setup?step=`), or S19
/// Settings (`/settings?section=`) with the same forms, each saving on its own.
#[component]
fn CompanyPage(settings: bool) -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let query = leptos_router::hooks::use_query_map();
    // fetched once, only to tell whether there is a Company: a refetch would blank the whole
    // page behind this Suspense (shell and section list too). Each form fetches its own data.
    let company = Resource::new(|| (), |_| company_settings());
    let saves = RwSignal::new(0);
    provide_context(Saves(saves));
    let key = if settings { "section" } else { "step" };
    // a Memo, so the `state=saved` a save adds doesn't rebuild the form a second time
    let step = Memo::new(move |_| query.read().get(key));
    let step = move || step.get();
    view! {
        <Title text=if settings { "Settings — HRMS" } else { "Set up — HRMS" }/>
        <Suspense fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                match (me.await, company.await) {
                    (Ok(Some((_, false, _))), _) => view! { <Forbidden/> }.into_any(),
                    (Ok(Some((_, hr, _))), found) => {
                        // a move or a save rebuilds the open form, which refetches what it shows
                        let forms = move || {
                            saves.track();
                            match (found.clone(), step().as_deref()) {
                                    (Ok(Some(_)), Some("leave")) => view! { <LeaveStep settings/> }.into_any(),
                                    (Ok(Some(_)), Some("holidays")) => view! { <HolidaysStep settings/> }.into_any(),
                                    (Ok(Some(_)), Some("history")) if settings => view! { <HistoryStep/> }.into_any(),
                                    (Ok(Some(_)), Some("access_log")) if settings => view! { <AccessLogStep/> }.into_any(),
                                    (Ok(Some(_)), Some(s @ ("departments" | "document_kinds"))) if settings => {
                                        view! { <ListStep kinds=s == "document_kinds"/> }.into_any()
                                    }
                                    (Ok(Some(_)), Some("import")) if !settings => view! {
                                        <p class="text-ink-2">"Upload your staff spreadsheet. "
                                            <a class="link" href="/people/import">"Import people"</a></p>
                                    }.into_any(),
                                    (Ok(Some(_)), Some("invite")) if !settings => view! {
                                        <p class="text-ink-2">"Copy a link for each person. "
                                            <a class="link" href="/people/invite">"Invite team"</a></p>
                                    }.into_any(),
                                    (Ok(Some(_)), Some(s)) if s != "company" && !settings => view! {
                                        <p class="text-ink-2">"This step isn't ready yet. "
                                            <a class="link" href="/">"Back to setup"</a></p>
                                    }.into_any(),
                                    (Ok(Some(_)), _) => view! { <CompanyStep settings/> }.into_any(),
                                    (r, _) => {
                                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                                        view! { <Failed message=m retry=move |_| company.refetch()/> }.into_any()
                                    }
                            }
                        };
                        let current = move || step().unwrap_or_else(|| "company".into());
                        let page = if settings && hr {
                            view! {
                                <div class="grid items-start gap-6 md:grid-cols-[220px_minmax(0,1fr)]">
                                    <nav aria-label="Settings" class="grid">
                                        <h1 class="mb-3 text-xl font-semibold text-ink">"Settings"</h1>
                                        {SECTIONS.map(|(s, label)| view! {
                                            <a href=format!("/settings?section={s}") class=SECTION_LINK
                                                aria-current=move || (current() == s).then_some("page")>{label}</a>
                                        })}
                                    </nav>
                                    <div>{forms}</div>
                                </div>
                            }.into_any()
                        } else {
                            forms.into_any()
                        };
                        view! { <main class="grid gap-2 p-6">{page}</main> }.into_any()
                    }
                    (Err(e), _) => {
                        let m = failure(Some(Err::<(), _>(e))).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="grid gap-2 p-6"><Failed message=m retry=move |_| me.refetch() page=true/></main> }.into_any()
                    }
                    _ => view! {
                        <main class="grid gap-2 p-6">
                            <a class="link" href="/sign-in">"Sign in to set up your company"</a>
                        </main>
                    }.into_any(),
                }
            })}
        </Suspense>
    }
}

/// The design system's loading state: skeleton bars where a form's labels and values will be.
/// `bare` drops the card, for a section that already draws its own.
#[component]
fn Skeleton(#[prop(optional)] bare: bool) -> impl IntoView {
    let bars = view! {
        <div class="grid gap-4" role="status" aria-busy="true" aria-label="Loading">
            <span class="sk h-4 w-30"></span>
            <span class="grid gap-2"><span class="sk w-20"></span><span class="sk w-60"></span></span>
            <span class="grid gap-2"><span class="sk w-18"></span><span class="sk w-45"></span></span>
            <span class="grid gap-2"><span class="sk w-24"></span><span class="sk w-36"></span></span>
        </div>
    };
    if bare {
        bars.into_any()
    } else {
        view! { <div class="max-w-200 rounded-lg border border-line bg-surface p-6">{bars}</div> }
            .into_any()
    }
}

/// S19's section list: the S4 forms, each saving on its own.
const SECTIONS: [(&str, &str); 7] = [
    ("company", "Company and formats"),
    ("leave", "Leave policy"),
    ("holidays", "Holidays"),
    ("departments", "Departments"),
    ("document_kinds", "Document kinds"),
    ("history", "History"),
    ("access_log", "Access log"),
];
const SECTION_LINK: &str = "-mx-2.5 rounded-sm px-2.5 py-2 max-md:py-3 font-medium text-ink-2 no-underline \
    hover:bg-surface aria-[current=page]:bg-surface aria-[current=page]:text-ink \
    aria-[current=page]:shadow-[inset_0_0_0_1px_var(--color-line)]";

/// The top of an S4 form: in setup, its step and the page's h1; in S19, a section's h2.
fn form_head(
    settings: bool,
    step: &'static str,
    title: &'static str,
    blurb: &'static str,
) -> impl IntoView {
    view! {
        <div class="border-b border-line px-6 py-5">
            {if settings {
                view! { <h2 class="text-lg font-semibold text-ink">{title}</h2> }.into_any()
            } else {
                view! {
                    <div class="text-sm text-ink-3">{step}</div>
                    <h1 class="mt-0.5 text-xl font-semibold text-ink">{title}</h1>
                }.into_any()
            }}
            <p class="mt-1 text-ink-2">{blurb}</p>
        </div>
    }
}

/// The foot of an S4 form: in setup, `left`, Skip (to `skip`) and Save & continue; in S19, the
/// saved state (`?state=saved`, gone once a later save fails) and Save.
fn form_bar(
    settings: bool,
    left: AnyView,
    skip: &'static str,
    pending: Signal<bool>,
    failed: Signal<bool>,
) -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let saved = move || query.read().get("state").as_deref() == Some("saved") && !failed.get();
    view! {
        <div class="flex flex-wrap items-center gap-2 border-t border-line px-6 py-4">
            {if settings {
                view! {
                    <input type="hidden" name="settings" value="on"/>
                    <span class="mr-auto text-sm font-medium text-ok" role="status">
                        {move || saved().then_some("Saved")}
                    </span>
                }.into_any()
            } else {
                view! {
                    <span class="mr-auto text-sm">{left}</span>
                    <a class="btn" href=skip>"Skip for now"</a>
                }.into_any()
            }}
            <button type="submit" class="btn pri" disabled=move || pending.get()
                aria-busy=move || pending.get().to_string()>
                {move || match (pending.get(), settings) {
                    (true, _) => "Saving",
                    (false, true) => "Save",
                    (false, false) => "Save & continue",
                }}
            </button>
        </div>
    }
}

const FIX_ONE: &str = "1 thing to fix before you continue. Nothing else was lost.";
const SELECT: &str = "h-(--size-input) rounded-sm border border-line-input bg-surface px-2.5 text-md \
    text-ink focus:border-action focus:outline-2 focus:outline-action aria-invalid:border-danger";
const OPTION: &str = "flex min-h-9 max-md:min-h-11 cursor-pointer items-center gap-2 rounded-sm border \
    border-line-input px-3 font-medium text-ink has-checked:border-action has-checked:bg-action-tint \
    has-checked:shadow-[inset_0_0_0_1px_var(--color-action)] has-focus-visible:outline-2 \
    has-focus-visible:outline-offset-2 has-focus-visible:outline-action";
const LABEL: &str = "flex flex-col gap-1.5 text-sm font-medium text-ink-2";

/// One row of radio options, each labelled with how a sample value looks in it.
#[component]
fn Options(
    legend: &'static str,
    name: &'static str,
    options: Vec<(&'static str, String)>,
    current: String,
) -> impl IntoView {
    view! {
        <fieldset>
            <legend class="mb-2 text-sm font-medium text-ink-2">{legend}</legend>
            <div class="flex flex-wrap gap-2">
                {options.into_iter().map(|(value, shown)| view! {
                    <label class=OPTION>
                        <input type="radio" name=name value=value checked=value == current
                            class="accent-action"/>
                        {shown}
                    </label>
                }).collect_view()}
            </div>
        </fieldset>
    }
}

/// S4 step 1, Company and formats (#41): the Company as stored, in [`CompanyForm`].
#[component]
fn CompanyStep(settings: bool) -> impl IntoView {
    let company = Resource::new(|| (), |_| company_settings());
    view! {
        <Suspense fallback=|| view! { <Skeleton/> }>
            {move || Suspend::new(async move {
                match company.await {
                    Ok(Some((c, zones, deleted_on))) => {
                        let (name, day) = (c.0.clone(), format::date(&deleted_on, &c.2));
                        view! {
                            <CompanyForm company=c zones settings/>
                            {settings.then(|| view! { <CloseForm name day/> })}
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| company.refetch()/> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// S19: closing the Company's account, under its settings. `day` is when it would be deleted.
#[component]
fn CloseForm(name: String, day: String) -> impl IntoView {
    let action = ServerAction::<CloseCompany>::new();
    let error = Signal::derive(move || failure(action.value().get()));
    view! {
        <ActionForm action attr:class="mt-6 grid max-w-190 gap-4 rounded-lg border border-line bg-surface p-6" attr:novalidate=true>
            <div>
                <h2 class="text-lg font-semibold text-ink">"Close this account"</h2>
                <p class="mt-1 text-ink-2">
                    "Everyone, including you, is signed out at once and can't sign in again. On "
                    <b class="font-semibold text-ink">{day}</b>
                    ", every record, document and history entry is deleted for good. You can't reopen the account, so export what you need first."
                </p>
            </div>
            <Alert message=error/>
            <label class=LABEL>
                <span>"To confirm, type "<b class="font-semibold text-ink">{name}</b></span>
                <input class=INPUT.to_owned() + " sm:max-w-100 aria-invalid:border-danger" type="text" name="name"
                    required autocomplete="off" aria-invalid=move || error.get().map(|_| "true")/>
            </label>
            <button type="submit" class="btn danger justify-self-start" disabled=move || action.pending().get()
                aria-busy=move || action.pending().get().to_string()>
                {move || if action.pending().get() { "Closing" } else { "Close account" }}
            </button>
        </ActionForm>
    }
}

/// S4 step 1's form. Each format option shows a sample in that format, through the same
/// helpers every screen uses.
#[component]
fn CompanyForm(company: Company, zones: Vec<String>, settings: bool) -> impl IntoView {
    let (name, currency, date_format, number_format, retention, time_zone) = company;
    let action = ServerAction::<SaveCompany>::new();
    Effect::new(move |_| count_save(matches!(action.value().get(), Some(Ok(())))));
    let problem = Signal::derive(move || failure(action.value().get()));
    let bad = move |field: &'static str| move || problem.get().as_deref() == Some(field);
    let alert = Signal::derive(move || {
        problem.get().map(|m| match m.as_str() {
            "name" | "currency" | "date_format" | "number_format" | "retention_months"
            | "time_zone" => FIX_ONE.to_owned(),
            _ => m,
        })
    });
    let mut periods: Vec<(i32, String)> = [
        (84, "7 years"),
        (72, "6 years"),
        (60, "5 years"),
        (36, "3 years"),
    ]
    .map(|(m, s)| (m, s.to_owned()))
    .into();
    if !periods.iter().any(|(m, _)| *m == retention) {
        periods.push((retention, format!("{retention} months")));
    }
    let mut zones = zones;
    if !zones.contains(&time_zone) {
        zones.insert(0, time_zone.clone());
    }
    let dates = format::DATE_FORMATS
        .map(|(f, _)| (f, format::date("2025-11-22", f)))
        .into();
    let numbers = format::NUMBER_FORMATS
        .map(|(f, ..)| (f, format::number("4850.00", f)))
        .into();
    view! {
        <ActionForm action attr:class="max-w-190 rounded-lg border border-line bg-surface" attr:novalidate=true>
            {form_head(settings, "Step 1 of 5 · about 2 minutes", "Company and formats", if settings {
                "Your company's name, currency, and how dates and numbers show on every screen."
            } else {
                "These defaults suit most companies. You can change them later in Settings."
            })}
            <div class="grid gap-5 px-6 pt-5 pb-6">
                <Alert message=alert/>
                <div class="grid gap-x-10 gap-y-5 min-[1100px]:grid-cols-2">
                    <label class=LABEL>
                        "Company name"
                        <input class=INPUT name="name" value=name autocomplete="organization" required
                            aria-invalid=move || bad("name")().then_some("true")
                            aria-describedby=move || bad("name")().then_some("name-error")/>
                        {move || bad("name")().then(|| view! {
                            <span id="name-error" class="text-xs font-medium text-danger">"Enter your company's name"</span>
                        })}
                    </label>
                    <label class=LABEL>
                        "Currency"
                        <select class=SELECT name="currency" aria-describedby="currency-hint">
                            {format::CURRENCIES.map(|(code, label)| view! {
                                <option value=code selected=code == currency>{format!("{code}, {label}")}</option>
                            }).collect_view()}
                        </select>
                        <span id="currency-hint" class="text-xs font-regular text-ink-3">"Used for pay and the payroll export"</span>
                    </label>
                    <label class=LABEL>
                        "Time zone"
                        <select class=SELECT name="time_zone"
                            aria-invalid=move || bad("time_zone")().then_some("true")
                            aria-describedby="time-zone-hint">
                            {zones.into_iter().map(|z| view! {
                                <option selected=z == time_zone value=z>{z.replace('_', " ")}</option>
                            }).collect_view()}
                        </select>
                        <span id="time-zone-hint" class=move || if bad("time_zone")() {
                            "text-xs font-medium text-danger"
                        } else {
                            "text-xs font-regular text-ink-3"
                        }>
                            {move || if bad("time_zone")() {
                                "Choose your company's time zone"
                            } else {
                                "Decides what day it is for your company. Set from your browser when you signed up"
                            }}
                        </span>
                    </label>
                </div>
                <Options legend="Dates" name="date_format" options=dates current=date_format/>
                <Options legend="Numbers" name="number_format" options=numbers current=number_format/>
                <label class=LABEL>
                    "Keep records of people who leave for"
                    <select class=SELECT.to_owned() + " max-w-60" name="retention_months"
                        aria-invalid=move || bad("retention_months")().then_some("true")
                        aria-describedby="retention-hint">
                        {periods.into_iter().map(|(m, label)| view! {
                            <option value=m selected=m == retention>{label}</option>
                        }).collect_view()}
                    </select>
                    <span id="retention-hint" class=move || if bad("retention_months")() {
                        "text-xs font-medium text-danger"
                    } else {
                        "text-xs font-regular text-ink-3"
                    }>
                        {move || if bad("retention_months")() {
                            "Choose how long to keep records. You can change it later in Settings"
                        } else {
                            "Then the record is deleted. You get a reminder in your inbox 30 days before"
                        }}
                    </span>
                </label>
            </div>
            {form_bar(
                settings,
                view! { <span class="text-ink-2">"Saved as you go. Stop any time"</span> }.into_any(),
                "/setup?step=leave",
                action.pending().into(),
                Signal::derive(move || problem.get().is_some()),
            )}
        </ActionForm>
    }
}

/// S4 step 2, Leave policy (#37): every active Leave type in one form. In setup with none active,
/// it starts with three unsaved suggestions; S19 shows what is active, even if that's nothing. Removing a saved type archives it on save.
#[component]
fn LeaveStep(settings: bool) -> impl IntoView {
    let action = ServerAction::<SaveLeavePolicy>::new();
    // the page refetches after a save, so rows it added come back with their ids
    // (else saving again would add them twice)
    Effect::new(move |_| count_save(matches!(action.value().get(), Some(Ok(())))));
    let types = Resource::new(|| (), |_| leave_policy());
    view! {
        <Suspense fallback=|| view! { <Skeleton/> }>
            {move || Suspend::new(async move {
                match types.await {
                    Ok(t) => view! { <LeaveForm types=t action settings/> }.into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| types.refetch()/> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

#[component]
fn LeaveForm(
    types: Vec<LeaveType>,
    action: ServerAction<SaveLeavePolicy>,
    settings: bool,
) -> impl IntoView {
    let row = |name: &str, paid: bool, days: &str, carry: bool| LeaveTypeRow {
        name: name.into(),
        paid: paid.then(|| "on".into()),
        yearly_allowance: days.into(),
        carry_over: carry.then(|| "on".into()),
        overflow_as_unpaid: "block".into(),
        ..Default::default()
    };
    let start: Vec<LeaveTypeRow> = if types.is_empty() && !settings {
        vec![
            row("Annual", true, "20", true),
            row("Sick", true, "", false),
            row("Unpaid", false, "", false),
        ]
    } else {
        types
            .into_iter()
            .map(|(id, name, paid, days, carry, unpaid)| LeaveTypeRow {
                id,
                overflow_as_unpaid: if unpaid { "unpaid" } else { "block" }.into(),
                ..row(&name, paid, &days.unwrap_or_default(), carry)
            })
            .collect()
    };
    // rows are only ever added, so an index is a stable key and the form's field index
    let rows = RwSignal::new(
        start
            .into_iter()
            .map(|r| (r, RwSignal::new(false)))
            .collect::<Vec<_>>(),
    );
    let problem: Signal<Option<(Option<usize>, String)>> = Signal::derive(move || {
        let m = failure(action.value().get())?;
        Some(match m.split_once(':') {
            Some((i, p)) if i.parse::<usize>().is_ok() => (i.parse().ok(), p.to_owned()),
            _ => (None, m),
        })
    });
    let alert = Signal::derive(move || {
        problem
            .get()
            .map(|(i, m)| if i.is_some() { FIX_ONE.to_owned() } else { m })
    });
    let line = move |(i, (r, removed)): (usize, (LeaveTypeRow, RwSignal<bool>))| {
        let f = move |field: &str| format!("types[{i}][{field}]");
        let error = Signal::derive(move || match problem.get() {
            Some((Some(at), p)) if at == i => Some(p),
            _ => None,
        });
        let name_bad =
            Signal::derive(move || error.get().is_some_and(|p| p == "name" || p == "taken"));
        let days_bad = Signal::derive(move || error.get().as_deref() == Some("yearly_allowance"));
        let label = if r.name.is_empty() {
            "New leave type".to_owned()
        } else {
            r.name.clone()
        };
        let id = r.id.clone();
        view! {
            {move || removed.get().then(|| view! {
                <tr hidden>
                    <td><input type="hidden" name=f("id") value=id.clone()/>
                        <input type="hidden" name=f("archived") value="on"/></td>
                </tr>
            })}
            <tr class="border-t border-line-2 align-top" hidden=move || removed.get()>
                // the name stays in view while the row scrolls sideways (design-system §13)
                <td class="sticky left-0 z-1 bg-surface py-2 pr-2">
                    <input type="hidden" name=f("id") value=r.id.clone() disabled=move || removed.get()/>
                    <input class=INPUT name=f("name") value=r.name.clone() aria-label="Leave type name"
                        disabled=move || removed.get()
                        aria-invalid=move || name_bad.get().then_some("true")
                        aria-describedby=move || name_bad.get().then(|| format!("lt-{i}-error"))/>
                    {move || name_bad.get().then(|| view! {
                        <span id=format!("lt-{i}-error") class="mt-1 block text-xs font-medium text-danger">
                            {if error.get().as_deref() == Some("taken") {
                                "Another leave type is already called this. Choose a different name"
                            } else {
                                "Enter a name for this leave type"
                            }}
                        </span>
                    })}
                </td>
                <td class="py-2 pr-2 text-center">
                    <input type="checkbox" name=f("paid") checked=r.paid.is_some() class="mt-3 size-4 accent-action"
                        aria-label=format!("{label} is paid") disabled=move || removed.get()/>
                </td>
                <td class="py-2 pr-2">
                    <input class=INPUT.to_owned() + " w-24" name=f("yearly_allowance") value=r.yearly_allowance.clone()
                        inputmode="decimal" placeholder="No limit" aria-label=format!("{label} days a year")
                        disabled=move || removed.get()
                        aria-invalid=move || days_bad.get().then_some("true")
                        aria-describedby=move || days_bad.get().then(|| format!("lt-{i}-days-error"))/>
                    {move || days_bad.get().then(|| view! {
                        <span id=format!("lt-{i}-days-error") class="mt-1 block text-xs font-medium text-danger">
                            "Enter up to 366 days, like 20 or 12.5, or leave it empty for no limit"
                        </span>
                    })}
                </td>
                <td class="py-2 pr-2 text-center">
                    <input type="checkbox" name=f("carry_over") checked=r.carry_over.is_some() class="mt-3 size-4 accent-action"
                        aria-label=format!("{label} carries over unused days") disabled=move || removed.get()/>
                </td>
                <td class="py-2 pr-2">
                    <select class=SELECT name=f("overflow_as_unpaid") aria-label=format!("When {label} days run out")
                        disabled=move || removed.get()>
                        <option value="block" selected=r.overflow_as_unpaid == "block">"Block the request"</option>
                        <option value="unpaid" selected=r.overflow_as_unpaid == "unpaid">"Book the rest unpaid"</option>
                    </select>
                </td>
                <td class="py-2 text-right">
                    <button type="button" class="btn" aria-label=format!("Remove {label}")
                        on:click=move |_| removed.set(true)>"Remove"</button>
                </td>
            </tr>
        }
    };
    view! {
        <ActionForm action attr:class="max-w-250 rounded-lg border border-line bg-surface" attr:novalidate=true>
            {form_head(settings, "Step 2 of 5 · about 5 minutes", "Leave policy",
                "The kinds of leave people can take and how many days each gets a year.")}
            <div class="grid gap-4 px-6 pt-5 pb-6">
                <Alert message=alert/>
                // focusable, so the sideways scroll works by keyboard even with no rows (axe scrollable-region-focusable)
                <div class="relative overflow-x-auto" tabindex="0" role="region" aria-label="Leave types">
                    <table class="w-full min-w-170 border-collapse text-left">
                        <thead>
                            <tr class="text-xs font-semibold text-ink-3">
                                <th class="sticky left-0 z-1 bg-surface pb-2 font-semibold">"Leave type"</th>
                                <th class="pb-2 text-center font-semibold">"Paid"</th>
                                <th class="pb-2 font-semibold">"Days a year"</th>
                                <th class="pb-2 text-center font-semibold">"Carry over unused days"</th>
                                <th class="pb-2 font-semibold">"When days run out"</th>
                                <th class="pb-2"><span class="sr-only">"Remove"</span></th>
                            </tr>
                        </thead>
                        <tbody>
                            <For each=move || rows.get().into_iter().enumerate() key=|(i, _)| *i children=line/>
                        </tbody>
                    </table>
                </div>
                <p class="text-sm text-ink-3">
                    "Leave Days a year empty for leave that isn't tracked, like sick leave: it only counts days taken, with no balance to carry over or run out."
                </p>
                <div>
                    <button type="button" class="btn edit"
                        on:click=move |_| rows.update(|r| r.push((LeaveTypeRow { paid: Some("on".into()), overflow_as_unpaid: "block".into(), ..Default::default() }, RwSignal::new(false))))>
                        "Add leave type"
                    </button>
                </div>
            </div>
            {form_bar(
                settings,
                view! { <a class="link" href="/setup?step=company">"Back"</a> }.into_any(),
                "/setup?step=holidays",
                action.pending().into(),
                Signal::derive(move || problem.get().is_some()),
            )}
        </ActionForm>
    }
}

/// S4 step 3, Holidays (#38). Days show and are typed in the Company's date format.
#[component]
fn HolidaysStep(settings: bool) -> impl IntoView {
    // the Company too, for its date format: a save in Company and formats may have just changed it
    let company = Resource::new(|| (), |_| company_settings());
    let list = Resource::new(|| (), |_| company_holidays());
    view! {
        <Suspense fallback=|| view! { <Skeleton/> }>
            {move || Suspend::new(async move {
                match (company.await, list.await) {
                    (Ok(Some((c, ..))), Ok(h)) => {
                        view! { <HolidaysForm holidays=h date_format=c.2 settings/> }.into_any()
                    }
                    (c, h) => {
                        let m = failure(Some(c)).or_else(|| failure(Some(h))).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| { company.refetch(); list.refetch(); }/> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

#[component]
fn HolidaysForm(
    holidays: Vec<(String, String)>,
    date_format: String,
    settings: bool,
) -> impl IntoView {
    let sample = format::date("2025-11-22", &date_format);
    let opened = holidays_opened(&date_format, &holidays);
    // rows are only ever added, so an index is a stable key and the form's field index
    let rows = RwSignal::new(
        holidays
            .into_iter()
            .map(|(day, name)| {
                let day = format::date(&day, &date_format);
                (
                    HolidayRow {
                        day,
                        name,
                        removed: None,
                    },
                    RwSignal::new(false),
                )
            })
            .collect::<Vec<_>>(),
    );
    let action = ServerAction::<SaveCompanyHolidays>::new();
    Effect::new(move |_| count_save(matches!(action.value().get(), Some(Ok(())))));
    let problem: Signal<Option<(Option<usize>, String)>> = Signal::derive(move || {
        let m = failure(action.value().get())?;
        Some(match m.split_once(':') {
            Some((i, p)) if i.parse::<usize>().is_ok() => (i.parse().ok(), p.to_owned()),
            _ => (None, m),
        })
    });
    let alert = Signal::derive(move || {
        problem
            .get()
            .map(|(i, m)| if i.is_some() { FIX_ONE.to_owned() } else { m })
    });
    let hint = format!("Dates are read in the format you chose: {sample}.");
    let line = move |(i, (r, removed)): (usize, (HolidayRow, RwSignal<bool>))| {
        let f = move |field: &str| format!("holidays[{i}][{field}]");
        let error = Signal::derive(move || match problem.get() {
            Some((Some(at), p)) if at == i => Some(p),
            _ => None,
        });
        let day_bad = Signal::derive(move || error.get().is_some_and(|p| p != "name"));
        let name_bad = Signal::derive(move || error.get().as_deref() == Some("name"));
        let sample = sample.clone();
        let label = if r.name.is_empty() {
            "new holiday".to_owned()
        } else {
            r.name.clone()
        };
        view! {
            {move || removed.get().then(|| view! {
                <tr hidden><td><input type="hidden" name=f("removed") value="on"/></td></tr>
            })}
            <tr class="border-t border-line-2 align-top" hidden=move || removed.get()>
                <td class="py-2 pr-2">
                    <input class=INPUT.to_owned() + " w-40" name=f("day") value=r.day.clone() aria-label="Date"
                        placeholder=sample.clone() disabled=move || removed.get()
                        aria-invalid=move || day_bad.get().then_some("true")
                        aria-describedby=move || day_bad.get().then(|| format!("hd-{i}-error"))/>
                    {move || day_bad.get().then(|| view! {
                        <span id=format!("hd-{i}-error") class="mt-1 block text-xs font-medium text-danger">
                            {match error.get().as_deref().and_then(|p| p.strip_prefix("taken:")) {
                                Some(other) => format!("Also on the list as {other}"),
                                None => format!("Enter a date like {sample}"),
                            }}
                        </span>
                    })}
                </td>
                <td class="w-full py-2 pr-2">
                    <input class=INPUT name=f("name") value=r.name aria-label="Name"
                        disabled=move || removed.get()
                        aria-invalid=move || name_bad.get().then_some("true")
                        aria-describedby=move || name_bad.get().then(|| format!("hd-{i}-name-error"))/>
                    {move || name_bad.get().then(|| view! {
                        <span id=format!("hd-{i}-name-error") class="mt-1 block text-xs font-medium text-danger">
                            "Enter a name for this holiday"
                        </span>
                    })}
                </td>
                <td class="py-2 text-right">
                    <button type="button" class="btn" aria-label=format!("Remove {label}")
                        on:click=move |_| removed.set(true)>"Remove"</button>
                </td>
            </tr>
        }
    };
    view! {
        <ActionForm action attr:class="max-w-200 rounded-lg border border-line bg-surface" attr:novalidate=true>
            {form_head(settings, "Step 3 of 5 · about 3 minutes", "Holidays",
                "Days your company is closed. They aren't counted when someone requests leave.")}
            <input type="hidden" name="opened" value=opened/>
            <div class="grid gap-4 px-6 pt-5 pb-6">
                <Alert message=alert/>
                <table class="w-full border-collapse text-left">
                    <thead>
                        <tr class="text-xs font-semibold text-ink-3">
                            <th class="pb-2 font-semibold">"Date"</th>
                            <th class="pb-2 font-semibold">"Name"</th>
                            <th class="pb-2"><span class="sr-only">"Remove"</span></th>
                        </tr>
                    </thead>
                    <tbody>
                        <For each=move || rows.get().into_iter().enumerate() key=|(i, _)| *i children=line/>
                    </tbody>
                </table>
                <p class="text-sm text-ink-3">{hint}</p>
                // shortcut: S4's "Paste a list" is left out; one row at a time until someone asks for it
                <div>
                    <button type="button" class="btn edit"
                        on:click=move |_| rows.update(|r| r.push((HolidayRow::default(), RwSignal::new(false))))>
                        "Add a holiday"
                    </button>
                </div>
            </div>
            {form_bar(
                settings,
                view! { <a class="link" href="/setup?step=leave">"Back"</a> }.into_any(),
                "/setup?step=import",
                action.pending().into(),
                Signal::derive(move || problem.get().is_some()),
            )}
        </ActionForm>
    }
}

/// S19 Departments (#39), or with `kinds` Document kinds: every active one in one form. Removing
/// a saved one archives it on save. A saved Document kind can't be renamed or change sensitivity.
#[component]
fn ListStep(kinds: bool) -> impl IntoView {
    let list = Resource::new(|| (), move |_| company_list(kinds));
    view! {
        <Suspense fallback=|| view! { <Skeleton/> }>
            {move || Suspend::new(async move {
                match list.await {
                    Ok(l) => view! { <ListForm list=l kinds/> }.into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| list.refetch()/> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

#[component]
fn ListForm(list: Vec<Named>, kinds: bool) -> impl IntoView {
    let action = ServerAction::<SaveCompanyList>::new();
    Effect::new(move |_| count_save(matches!(action.value().get(), Some(Ok(())))));
    let (title, one, blurb, empty) = if kinds {
        (
            "Document kinds",
            "document kind",
            "The kinds of Document you file on an Employee, like Contract or Visa.",
            "No document kinds yet. Every Document filed on an Employee has one. A sensitive kind \
             can only be downloaded through a logged reveal, so new kinds start sensitive.",
        )
    } else {
        (
            "Departments",
            "department",
            "The groups people work in, like Sales or Operations.",
            "No departments yet. Each Employee's job can name one, to group people by where they work.",
        )
    };
    // rows are only ever added, so an index is a stable key and the form's field index
    let rows = RwSignal::new(
        list.into_iter()
            .map(|(id, name, sensitive)| {
                let r = ListRow {
                    id,
                    name,
                    sensitive: sensitive.then(|| "on".into()),
                    archived: None,
                };
                (r, RwSignal::new(false))
            })
            .collect::<Vec<_>>(),
    );
    let problem: Signal<Option<(Option<usize>, String)>> = Signal::derive(move || {
        let m = failure(action.value().get())?;
        Some(match m.split_once(':') {
            Some((i, p)) if i.parse::<usize>().is_ok() => (i.parse().ok(), p.to_owned()),
            _ => (None, m),
        })
    });
    let alert = Signal::derive(move || {
        problem
            .get()
            .map(|(i, m)| if i.is_some() { FIX_ONE.to_owned() } else { m })
    });
    let shown = move || rows.read().iter().any(|(_, removed)| !removed.get());
    let line = move |(i, (r, removed)): (usize, (ListRow, RwSignal<bool>))| {
        let f = move |field: &str| format!("rows[{i}][{field}]");
        let error = Signal::derive(move || match problem.get() {
            Some((Some(at), p)) if at == i => Some(p),
            _ => None,
        });
        let label = if r.name.is_empty() {
            format!("new {one}")
        } else {
            r.name.clone()
        };
        // a saved Document kind is kept as it is; only removing it is possible
        let fixed = kinds && !r.id.is_empty();
        let id = r.id.clone();
        view! {
            {move || removed.get().then(|| view! {
                <tr hidden>
                    <td><input type="hidden" name=f("id") value=id.clone()/>
                        <input type="hidden" name=f("archived") value="on"/></td>
                </tr>
            })}
            <tr class="border-t border-line-2 align-top" hidden=move || removed.get()>
                <td class="w-full py-2 pr-2">
                    <input type="hidden" name=f("id") value=r.id.clone() disabled=move || removed.get()/>
                    {if fixed {
                        view! { <span class="block py-2.5 text-ink">{r.name.clone()}</span> }.into_any()
                    } else {
                        view! {
                            <input class=INPUT name=f("name") value=r.name.clone()
                                aria-label=if kinds { "Document kind name" } else { "Department name" }
                                disabled=move || removed.get()
                                aria-invalid=move || error.get().is_some().then_some("true")
                                aria-describedby=move || error.get().is_some().then(|| format!("nm-{i}-error"))/>
                            {move || error.get().map(|p| view! {
                                <span id=format!("nm-{i}-error") class="mt-1 block text-xs font-medium text-danger">
                                    {if p == "taken" {
                                        format!("Another {one} is already called this, an archived one included. Choose a different name")
                                    } else {
                                        format!("Enter a name for this {one}")
                                    }}
                                </span>
                            })}
                        }.into_any()
                    }}
                </td>
                {kinds.then(|| if fixed {
                    view! {
                        <td class="py-2 pr-2 whitespace-nowrap">
                            <span class="block py-2.5 text-ink-2">
                                {if r.sensitive.is_some() { "Sensitive" } else { "Not sensitive" }}
                            </span>
                        </td>
                    }.into_any()
                } else {
                    view! {
                        <td class="py-2 pr-2 text-center">
                            <input type="checkbox" name=f("sensitive") checked=r.sensitive.is_some()
                                class="mt-3 size-4 accent-action" aria-label=format!("{label} is sensitive")
                                disabled=move || removed.get()/>
                        </td>
                    }.into_any()
                })}
                <td class="py-2 text-right">
                    <button type="button" class="btn" aria-label=format!("Remove {label}")
                        on:click=move |_| removed.set(true)>"Remove"</button>
                </td>
            </tr>
        }
    };
    view! {
        <ActionForm action attr:class="max-w-200 rounded-lg border border-line bg-surface" attr:novalidate=true>
            {form_head(true, "", title, blurb)}
            {kinds.then(|| view! { <input type="hidden" name="kinds" value="on"/> })}
            <div class="grid gap-4 px-6 pt-5 pb-6">
                <Alert message=alert/>
                <table class="w-full border-collapse text-left" hidden=move || !shown()>
                    <thead>
                        <tr class="text-xs font-semibold text-ink-3">
                            <th class="pb-2 font-semibold">"Name"</th>
                            {kinds.then(|| view! { <th class="pb-2 text-center font-semibold">"Sensitive"</th> })}
                            <th class="pb-2"><span class="sr-only">"Remove"</span></th>
                        </tr>
                    </thead>
                    <tbody>
                        <For each=move || rows.get().into_iter().enumerate() key=|(i, _)| *i children=line/>
                    </tbody>
                </table>
                <p class="text-ink-2" hidden=shown>{empty}</p>
                <div>
                    <button type="button" class="btn edit"
                        on:click=move |_| rows.update(|r| r.push((
                            ListRow { sensitive: kinds.then(|| "on".into()), ..Default::default() },
                            RwSignal::new(false),
                        )))>
                        {if kinds { "Add a document kind" } else { "Add a department" }}
                    </button>
                </div>
            </div>
            {form_bar(
                true,
                ().into_any(),
                "",
                action.pending().into(),
                Signal::derive(move || problem.get().is_some()),
            )}
        </ActionForm>
    }
}

/// S19 History (#40): Company-level changes, newest first, as a timeline (design-system.md).
#[component]
fn HistoryStep() -> impl IntoView {
    let changes = Resource::new(|| (), |_| company_history());
    let entry = |(what, field, old, new, by, when): Change| {
        let value = match (old, new) {
            (Some(o), Some(n)) => view! {
                <s class="font-regular text-ink-3">{o}</s>
                <span aria-hidden="true">" → "</span><span class="sr-only">" changed to "</span>{n}
            }
            .into_any(),
            (None, Some(n)) => n.into_any(),
            (Some(o), None) => view! { "Removed: " <s>{o}</s> }.into_any(),
            (None, None) => ().into_any(),
        };
        view! {
            <li class="relative grid gap-0.5 border-l-2 border-line pb-5 pl-5 last:border-transparent last:pb-0">
                <span aria-hidden="true" class="absolute top-1.5 -left-[5px] size-2 rounded-full border-2 border-action bg-surface"></span>
                <span class="text-sm text-ink-2">{what}" · "{field}</span>
                <span class="font-semibold text-ink">{value}</span>
                <span class="text-xs text-ink-3">{by}" · "{when}</span>
            </li>
        }
    };
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface">
            {form_head(true, "", "History", "Every change to these settings, newest first.")}
            <div class="px-6 pt-5 pb-6">
                <Suspense fallback=|| view! { <Skeleton bare=true/> }>
                    {move || Suspend::new(async move {
                        match changes.await {
                            Ok(l) if l.is_empty() => view! {
                                <p class="text-ink-2">"No changes yet. Each save in Settings will appear here: what changed, from what to what, who saved it and when."</p>
                            }.into_any(),
                            Ok(l) => view! { <ol class="grid">{l.into_iter().map(entry).collect_view()}</ol> }.into_any(),
                            r => {
                                let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                                view! { <Failed message=m retry=move |_| changes.refetch()/> }.into_any()
                            }
                        }
                    })}
                </Suspense>
            </div>
        </section>
    }
}

/// S20 Access log (#75): every logged reveal, newest first, filtered by person and viewer
/// with a plain GET form (so the filter is in the URL, and the export link reuses it).
// shortcut: the newest 200 on screen, no paging; the CSV export has them all
#[component]
fn AccessLogStep() -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let pick = move |k: &str| query.read().get(k).unwrap_or_default();
    let log = Resource::new(
        move || (pick("person"), pick("viewer")),
        |(p, v)| access_log(p, v),
    );
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface">
            {form_head(true, "", "Access log", "Every reveal of pay, bank and ID numbers and sensitive documents: whose, what, who saw it and when.")}
            <div class="px-6 pt-5 pb-6">
                <Suspense fallback=|| view! { <Skeleton bare=true/> }>
                    {move || Suspend::new(async move {
                        let (person, viewer) = (pick("person"), pick("viewer"));
                        let log = match log.await {
                            Ok(log) => log,
                            r => {
                                let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                                return view! { <Failed message=m retry=move |_| log.refetch()/> }.into_any();
                            }
                        };
                        let options = |list: Vec<(String, String)>, current: String| {
                            list.into_iter().map(|(id, name)| {
                                let on = id == current;
                                view! { <option value=id selected=on>{name}</option> }
                            }).collect_view()
                        };
                        let filtered = !person.is_empty() || !viewer.is_empty();
                        let export = format!("/access-log.csv?person={person}&viewer={viewer}");
                        let body = if log.rows.is_empty() && !filtered {
                            view! { <p class="text-ink-2">"Nothing revealed yet. Each time someone reveals a pay rate or a bank or ID number, or downloads a sensitive document, it's listed here: whose it was, what, who saw it and when."</p> }.into_any()
                        } else if log.rows.is_empty() {
                            view! { <p class="text-ink-2">"No reveals match these filters."</p> }.into_any()
                        } else {
                            view! {
                                <ol aria-label="Reveals" class="mt-4">
                                    {log.rows.into_iter().map(|(when, who, what, by)| view! {
                                        <li class=ROW>
                                            <span class="text-sm text-ink-3">{when}</span>
                                            <div class="min-w-0">
                                                <p class="font-semibold text-ink">{if who.is_empty() { what } else { format!("{who}: {what}") }}</p>
                                                <p class="text-sm text-ink-2">{format!("Revealed by {by}")}</p>
                                            </div>
                                        </li>
                                    }).collect_view()}
                                </ol>
                            }.into_any()
                        };
                        view! {
                            <form method="get" action="/settings" aria-label="Filter the access log"
                                class="flex flex-wrap items-end gap-3">
                                <input type="hidden" name="section" value="access_log"/>
                                <label class=LABEL>
                                    "Person"
                                    <select class=SELECT name="person">
                                        <option value="">"Everyone"</option>
                                        {options(log.people, person)}
                                    </select>
                                </label>
                                <label class=LABEL>
                                    "Viewer"
                                    <select class=SELECT name="viewer">
                                        <option value="">"Everyone"</option>
                                        {options(log.viewers, viewer)}
                                    </select>
                                </label>
                                <button type="submit" class="btn">"Filter"</button>
                                // a file, not a page: `rel=external` keeps the router out of it
                                <a class="btn ml-auto" href=export download rel="external">"Export CSV"</a>
                            </form>
                            {body}
                        }.into_any()
                    })}
                </Suspense>
            </div>
        </section>
    }
}

/// S11's fields, in the order its errors are listed.
const NEW_FIELDS: [&str; 10] = [
    "first_name",
    "last_name",
    "work_email",
    "job_title",
    "department_id",
    "manager_id",
    "start_date",
    "employment_type",
    "pay",
    "pay_from",
];

/// The main content of a People page, or its sign-in link.
fn signed_in_page(
    me: Result<Option<(String, bool, bool)>, ServerFnError>,
    page: AnyView,
) -> AnyView {
    match me {
        Ok(Some(_)) => view! { <main class="grid gap-2 p-6">{page}</main> }.into_any(),
        // the page's own `me` isn't in reach here, so Retry loads the page again
        Err(e) => {
            let m = failure(Some(Err::<(), _>(e))).unwrap_or_else(|| INTERNAL.into());
            view! { <main class="grid gap-2 p-6"><Failed message=m retry=|_| { _ = window().location().reload(); } page=true/></main> }.into_any()
        }
        Ok(None) => view! {
            <main class="grid gap-2 p-6"><a class="link" href="/sign-in">"Sign in to see your people"</a></main>
        }
        .into_any(),
    }
}

/// `signed_in_page` for a page only HR admins may open: anyone else gets the 403.
fn hr_page(me: Result<Option<(String, bool, bool)>, ServerFnError>, page: AnyView) -> AnyView {
    match me {
        Ok(Some((_, false, _))) => view! { <Forbidden/> }.into_any(),
        me => signed_in_page(me, page),
    }
}

/// S8's status filters: (Employment status, button label, what an empty filter says).
/// "All" is everyone not archived, as in the design.
// shortcut: no Invited (M4) filter yet, and no Department filter.
const STATUSES: [(&str, &str, &str); 5] = [
    ("", "All", "No one here yet"),
    ("upcoming", "Upcoming", "No one is about to start"),
    ("employed", "Employed", "No one is employed right now"),
    ("leaving", "Leaving", "No one is leaving"),
    ("archived", "Archived", "No one has left yet"),
];

#[component]
fn PeoplePage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let list = Resource::new(|| (), |_| people());
    let loading = || {
        view! {
            <div class="p-6"><div class="grid gap-3 rounded-lg border border-line bg-surface p-4" role="status" aria-busy="true" aria-label="Loading">
                {(0..8).map(|_| view! {
                    <div class="flex items-center gap-3"><span class="sk size-8"></span><span class="sk w-40"></span><span class="sk w-36"></span></div>
                }).collect_view()}
            </div></div>
        }
    };
    view! {
        <Title text="People — HRMS"/>
        <Suspense fallback=loading>
            {move || Suspend::new(async move {
                let me = me.await;
                let hr = matches!(me, Ok(Some((_, true, _))));
                let page = match list.await {
                    Ok(rows) => view! { <Directory rows hr/> }.into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| list.refetch() page=true/> }.into_any()
                    }
                };
                signed_in_page(me, page)
            })}
        </Suspense>
    }
}

/// S8's table, filtered in the browser: the page has everyone already (at most 200 current).
#[component]
fn Directory(rows: Vec<Person>, hr: bool) -> impl IntoView {
    let status = RwSignal::new("");
    let query = RwSignal::new(String::new());
    let count = |s: &str| {
        rows.iter()
            .filter(|p| {
                if s.is_empty() {
                    p.6 != "archived"
                } else {
                    p.6 == s
                }
            })
            .count()
    };
    let counts = STATUSES.map(|(s, ..)| count(s));
    let current = counts[0];
    let rows = StoredValue::new(rows);
    let shown = move || {
        let (s, q) = (status.get(), query.get().trim().to_lowercase());
        rows.read_value()
            .iter()
            .filter(|p| {
                if s.is_empty() {
                    p.6 != "archived"
                } else {
                    p.6 == s
                }
            })
            .filter(|p| {
                q.is_empty()
                    || [Some(&p.1), Some(&p.2), p.3.as_ref()]
                        .into_iter()
                        .flatten()
                        .any(|v| v.to_lowercase().contains(&q))
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    let td = "border-t border-line-2 px-4 py-2.5 align-middle max-md:border-0 max-md:p-0 max-md:empty:hidden";
    let th = "whitespace-nowrap border-b border-line px-4 py-2.5 text-left text-sm font-regular text-ink-3";
    let empty = |title: String, text: &'static str, actions: AnyView| {
        view! {
            <div class="grid justify-items-center gap-1 px-6 py-14 text-center">
                <h2 class="text-lg font-semibold text-ink">{title}</h2>
                <p class="mb-3 max-w-110 text-ink-2">{text}</p>
                <div class="flex flex-wrap justify-center gap-2">{actions}</div>
            </div>
        }
    };
    view! {
        <div class="flex flex-wrap items-center gap-3">
            <h1 class="text-xl font-semibold text-ink">{if hr { "People" } else { "My team" }}</h1>
            <span class="text-lg text-ink-3 tabular-nums">{current}</span>
            {hr.then(|| view! {
                <a class="btn ml-auto" href="/people/invite">"Invite team"</a>
                <a class="btn" href="/people/import">"Import"</a>
                <a class="btn pri" href="/people/new">"Add employee"</a>
            })}
        </div>
        <div class="rounded-lg border border-line bg-surface">
            <div class="flex flex-wrap items-center gap-3 border-b border-line px-4 py-3">
                <label class="flex h-(--size-control) w-65 max-w-full items-center gap-2 rounded-sm border border-line-input px-2.5 text-ink-3 focus-within:outline-2 focus-within:outline-action">
                    <svg class="size-3.5 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                        <circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>
                    </svg>
                    <input class="w-full border-0 text-ink outline-0" type="search" placeholder="Name, title or email"
                        aria-label="Filter people" prop:value=move || query.get()
                        on:input=move |e| query.set(event_target_value(&e))/>
                </label>
                <div class="flex flex-wrap gap-1.5 min-[1100px]:ml-auto" role="group" aria-label="Status">
                    {STATUSES.into_iter().zip(counts).map(|((s, label, _), n)| view! {
                        <button type="button" aria-pressed=move || (status.get() == s).to_string()
                            class="min-h-7 max-md:min-h-11 rounded-sm border border-line bg-surface px-2.5 text-sm font-medium text-ink-2 aria-pressed:border-ink aria-pressed:bg-ink aria-pressed:text-surface"
                            on:click=move |_| status.set(s)>
                            {label}" "<span class="tabular-nums">{n}</span>
                        </button>
                    }).collect_view()}
                </div>
            </div>
            {move || {
                let list = shown();
                let q = query.get();
                let s = status.get();
                if list.is_empty() && !q.trim().is_empty() {
                    let archived = (s != "archived").then(|| view! {
                        <button type="button" class="btn" on:click=move |_| status.set("archived")>"Search archived"</button>
                    });
                    return empty(
                        format!("No one matches \"{}\"", q.trim()),
                        "Check the spelling, or look in Archived for people who have left.",
                        view! {
                            <button type="button" class="btn" on:click=move |_| query.set(String::new())>"Clear search"</button>
                            {archived}
                        }.into_any(),
                    ).into_any();
                }
                if list.is_empty() {
                    let (_, _, title) = STATUSES.into_iter().find(|(k, ..)| *k == s).unwrap_or(STATUSES[0]);
                    return empty(
                        title.to_owned(),
                        if hr { "Add people one by one. Each person gets a record with history from day one." } else { "People who report to you appear here." },
                        if hr { view! { <a class="btn pri" href="/people/new">"Add employee"</a> }.into_any() } else { ().into_any() },
                    ).into_any();
                }
                let n = list.len();
                let of = STATUSES.into_iter().zip(counts).find(|((k, ..), _)| *k == s).map_or(current, |(_, c)| c);
                view! {
                    <div class="relative overflow-x-auto">
                        // below 768 each row is a card: name on its own line, title and status under it.
                        // display:block drops a table's semantics, so the roles put them back.
                        <table class="w-full border-collapse max-md:block" role="table">
                            <thead class="max-md:sr-only" role="rowgroup"><tr role="row">
                                <th class=th role="columnheader">"Name"</th>
                                <th class=th role="columnheader">"Job title"</th>
                                <th class=th.to_owned() + " max-[1099px]:hidden" role="columnheader">"Department"</th>
                                <th class=th.to_owned() + " max-[1279px]:hidden" role="columnheader">"Manager"</th>
                                <th class=th role="columnheader">"Status"</th>
                            </tr></thead>
                            <tbody class="max-md:block" role="rowgroup">
                                {list.into_iter().map(|(id, name, email, title, department, manager, status, incomplete)| {
                                    let initials: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
                                    let label = STATUSES.iter().find(|(k, ..)| *k == status).map_or("", |(_, l, _)| l);
                                    let chip = if status == "employed" { "chip ok" } else { "chip" };
                                    let none = || view! { <span class="text-ink-3">"None"</span> };
                                    view! {
                                        <tr class="hover:bg-surface-hover [&:first-child>td]:border-t-0 max-md:flex max-md:flex-wrap max-md:items-center max-md:gap-x-3 max-md:gap-y-1 max-md:border-t max-md:border-line-2 max-md:px-4 max-md:py-3 max-md:first:border-t-0 max-md:relative" role="row">
                                            <td class=td.to_owned() + " max-md:basis-full" role="cell">
                                                <div class="flex items-center gap-2.5">
                                                    <span class="av" aria-hidden="true">{initials}</span>
                                                    <span>
                                                        <a class="font-medium text-ink no-underline hover:text-action max-md:after:absolute max-md:after:inset-0" href=format!("/people/{id}")>{name}</a>
                                                        <small class="block text-xs text-ink-3 wrap-anywhere">{email}</small>
                                                    </span>
                                                </div>
                                            </td>
                                            <td class=td role="cell">{title}</td>
                                            <td class=td.to_owned() + " max-[1099px]:hidden" role="cell">{department}</td>
                                            <td class=td.to_owned() + " max-[1279px]:hidden" role="cell">{manager.map_or_else(|| none().into_any(), |m| m.into_any())}</td>
                                            <td class=td role="cell"><span class=chip>{label}</span>{incomplete.then(|| view! { " "<span class="chip">"Incomplete"</span> })}</td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                    <div class="flex justify-between gap-4 border-t border-line px-4 py-3 text-sm text-ink-3">
                        <span>{format!("Showing {n} of {of}")}</span>
                        <span>{if hr { "Incomplete first, then by name" } else { "By name" }}</span>
                    </div>
                }.into_any()
            }}
        </div>
    }
}

#[component]
fn AddEmployeePage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let form = Resource::new(|| (), |_| new_employee_form());
    view! {
        <Title text="Add employee — HRMS"/>
        <Suspense fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match form.await {
                    Ok(f) => view! { <AddForm form=f/> }.into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| form.refetch() page=true/> }.into_any()
                    }
                };
                hr_page(me.await, page)
            })}
        </Suspense>
    }
}

/// One S11 input with its hint, or its error once a save found a problem with it.
#[component]
fn Checked(
    label: &'static str,
    #[prop(into)] name: String,
    #[prop(default = "text")] kind: &'static str,
    #[prop(default = "off")] autocomplete: &'static str,
    #[prop(optional)] optional: bool,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional, into)] hint: Option<String>,
    #[prop(optional, into)] value: Option<String>,
    bad: Signal<bool>,
    #[prop(into)] error: ViewFn,
) -> impl IntoView {
    let id = format!("{name}-note");
    let has_note = hint.is_some();
    view! {
        <label class=LABEL>
            <span>{label}{optional.then(|| view! { <span class="font-regular text-ink-3">" optional"</span> })}</span>
            <input class=INPUT.to_owned() + " aria-invalid:border-danger" type=kind name=name
                autocomplete=autocomplete placeholder=placeholder value=value
                aria-invalid=move || bad.get().then_some("true")
                aria-describedby={ let id = id.clone(); move || (bad.get() || has_note).then(|| id.clone()) }/>
            {move || if bad.get() {
                view! { <span id=id.clone() class="text-xs font-medium text-danger">{error.run()}</span> }.into_any()
            } else {
                hint.clone().map(|h| view! { <span id=id.clone() class="text-xs font-regular text-ink-3">{h}</span> }).into_any()
            }}
        </label>
    }
}

/// S11 Add employee (#67): the HR-owned fields and the first salary. Personal, bank and ID
/// details are the Employee's to add once invited.
// shortcut: no "When you save" panel (its Payroll card included) and no live header; build them when HR needs to see what saving does first.
#[component]
fn AddForm(form: NewForm) -> impl IntoView {
    let (date_format, number_format, currency, departments, people) = form;
    let action = ServerAction::<AddEmployee>::new();
    let lines = move || -> Vec<String> {
        failure(action.value().get())
            .map(|m| m.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let taken = move || {
        lines().into_iter().find_map(|l| {
            let rest = l.strip_prefix("taken ")?.to_owned();
            let (id, who) = rest.split_once(' ').unwrap_or((&rest, ""));
            Some((id.to_owned(), who.to_owned()))
        })
    };
    let is_problem = |l: &str| NEW_FIELDS.contains(&l) || l.starts_with("taken ");
    let bad = move |field: &'static str| {
        Signal::derive(move || {
            lines()
                .iter()
                .any(|l| l == field || field == "work_email" && l.starts_with("taken "))
        })
    };
    let alert = Signal::derive(move || {
        let lines = lines();
        match lines.len() {
            0 => None,
            1 if is_problem(&lines[0]) => Some("1 thing to fix. Nothing was saved yet.".to_owned()),
            n if lines.iter().all(|l| is_problem(l)) => {
                Some(format!("{n} things to fix. Nothing was saved yet."))
            }
            _ => Some(lines.join(" ")),
        }
    });
    let example = format::date("2026-01-05", &date_format);
    let amount = format::number("3900.00", &number_format);
    let options = EMPLOYMENT.map(|(v, l)| (v, l.to_owned())).into();
    // a Memo, so a refusal doesn't re-render the success panel
    let invited = Memo::new(move |_| action.value().get().and_then(Result::ok).flatten());
    view! {
        <h1 class="text-xl font-semibold text-ink">"Add employee"</h1>
        {move || invited.get().map(|(id, name, link)| view! {
            <section class="grid max-w-250 gap-3 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="invited-h">
                <h2 id="invited-h" class="text-lg font-semibold text-ink">{format!("{name} is saved and invited")}</h2>
                <p class="text-sm text-ink-3">"Shown once. Send them this link, valid for 7 days."</p>
                <invites::LinkRow name link/>
                <a class="btn pri justify-self-start" href=format!("/people/{id}")>"Open profile"</a>
            </section>
        })}
        <ActionForm action attr:class="max-w-250 rounded-lg border border-line bg-surface" attr:novalidate=true
            attr:hidden=move || invited.get().is_some()>
            <div class="grid gap-6 px-6 pt-5 pb-6">
                <Alert message=alert/>
                <section class="grid gap-4" aria-labelledby="person-h">
                    <h2 id="person-h" class="text-lg font-semibold text-ink">"Person"</h2>
                    <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">
                        <Checked label="First name" name="first_name" bad=bad("first_name") error=|| "Enter a first name"/>
                        <Checked label="Last name" name="last_name" bad=bad("last_name") error=|| "Enter a last name"/>
                        <div class="min-[1280px]:col-span-2">
                            <Checked label="Work email" name="work_email" kind="email" bad=bad("work_email")
                                hint="They sign in with this" error=move || match taken() {
                                    Some((id, who)) => {
                                        let person = who.split(" in ").next().unwrap_or_default().to_owned();
                                        view! {
                                            {format!("{who} already uses this email. Use a different one, or ")}
                                            <a class="link" href=format!("/people/{id}")>{format!("open {person}'s profile")}</a>
                                        }.into_any()
                                    }
                                    None => "Enter a work email, like name@company.com".into_any(),
                                }/>
                        </div>
                    </div>
                </section>
                <section class="grid gap-4 border-t border-line-2 pt-5" aria-labelledby="job-h">
                    <h2 id="job-h" class="text-lg font-semibold text-ink">"Job"</h2>
                    <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">
                        <Checked label="Job title" name="job_title" optional=true bad=bad("job_title")
                            error=|| "Keep the job title to 200 characters"/>
                        <label class=LABEL>
                            "Department"
                            <select class=SELECT name="department_id"
                                aria-invalid=move || bad("department_id").get().then_some("true")>
                                <option value="">"No department"</option>
                                {departments.into_iter().map(|(id, name)| view! { <option value=id>{name}</option> }).collect_view()}
                            </select>
                        </label>
                        <label class=LABEL>
                            "Manager"
                            <select class=SELECT name="manager_id" aria-describedby="manager_id-hint"
                                aria-invalid=move || bad("manager_id").get().then_some("true")>
                                <option value="">"No manager"</option>
                                {people.into_iter().map(|(id, name)| view! { <option value=id>{name}</option> }).collect_view()}
                            </select>
                            <span id="manager_id-hint" class="text-xs font-regular text-ink-3">"Approves their leave"</span>
                        </label>
                        <Checked label="Start date" name="start_date" placeholder=format!("e.g. {example}")
                            bad=bad("start_date") error=|| "Add a start date. It sets when their leave and pay begin"/>
                        <div class="min-[1280px]:col-span-2">
                            <Options legend="Employment" name="employment_type" options current="full_time".to_owned()/>
                        </div>
                    </div>
                </section>
                <section class="grid gap-4 border-t border-line-2 pt-5" aria-labelledby="pay-h">
                    <div>
                        <h2 id="pay-h" class="text-lg font-semibold text-ink">"Pay"</h2>
                        <p class="text-sm text-ink-3">"Hidden from managers. Every change is logged"</p>
                    </div>
                    <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">
                        <Checked label="Salary, per month" name="pay" optional=true placeholder=amount.clone()
                            hint=currency.clone() bad=bad("pay")
                            error=move || format!("Enter the salary as a number, like {amount}")/>
                        <Checked label="Pay starts" name="pay_from" placeholder=format!("e.g. {example}")
                            hint="Same as the start date unless you change it" bad=bad("pay_from")
                            error=move || format!("Enter a date on or after the start date, like {example}")/>
                    </div>
                </section>
                <section class="border-t border-line-2 pt-5" aria-labelledby="personal-h">
                    <h2 id="personal-h" class="text-lg font-semibold text-ink">"Personal, bank and ID"</h2>
                    <p class="text-sm text-ink-3">"They add these themselves after you invite them"</p>
                </section>
            </div>
            <div class="flex flex-wrap items-center gap-2 border-t border-line px-6 py-4">
                <a class="btn mr-auto" href="/people">"Cancel"</a>
                <button type="submit" class="btn" disabled=move || action.pending().get()
                    aria-busy=move || action.pending().get().to_string()>
                    {move || if action.pending().get() { "Saving" } else { "Save without invite" }}
                </button>
                <button type="submit" name="invite" value="1" class="btn pri" disabled=move || action.pending().get()>"Save & invite"</button>
            </div>
        </ActionForm>
    }
}

/// S9 (#67, #69): who the Employee is, their Job and Personal sections, each edited in place
/// for whoever may (`?edit=<section>`, so it works without JavaScript).
// shortcut: the side panel and field inspector come with #76.
#[component]
fn ProfilePage() -> impl IntoView {
    let params = leptos_router::hooks::use_params_map();
    let query = leptos_router::hooks::use_query_map();
    let me = Resource::new(|| (), |_| signed_in());
    // a contact move or removal lands on the same `?saved=` URL, so its count reads again too
    let change = ServerAction::<ChangeContact>::new();
    // read again on opening an edit and after a save, so a form opens at the latest version
    let profile = Resource::new(
        move || {
            let q = query.read();
            let id = params.read().get("id").unwrap_or_default();
            (id, q.get("edit"), q.get("saved"), change.version().get())
        },
        |(id, ..)| employee_profile(id),
    );
    let save = ServerAction::<SaveProfile>::new();
    view! {
        <Suspense fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let id = params.read_untracked().get("id").unwrap_or_default();
                let page = match profile.await {
                    Ok(record) => {
                        let name = record.name.clone();
                        let initials: String = name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
                        let shown = |f: &str| record.fields.iter().find(|(k, ..)| k == f).and_then(|(.., v)| v.clone());
                        let meta = [shown("job_title"), shown("department_id")].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                        let personal = record.fields.len() > JOB.len();
                        let first = name.split_whitespace().next().unwrap_or_default().to_owned();
                        view! {
                            <Title text=format!("{name} — HRMS")/>
                            <div class="flex items-center gap-3">
                                <span class="av" aria-hidden="true">{initials}</span>
                                <div>
                                    <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                                        <h1 class="text-xl font-semibold text-ink">{name}</h1>
                                        {record.archived.is_some().then(|| view! { <span class="chip">"Archived"</span> })}
                                    </div>
                                    <p class="text-sm text-ink-2">{meta}</p>
                                    {record.completeness.clone().map(|missing| {
                                        // rounds down, so 100% only when nothing is missing
                                        let pct = (11 - missing.len()) * 100 / 11;
                                        view! {
                                            <p class="flex items-center gap-2.5 text-sm text-ink-2">
                                                <span class="h-1.5 w-24 overflow-hidden rounded-full bg-line-2" role="progressbar"
                                                    aria-label="Profile completeness" aria-valuenow=pct aria-valuemin="0" aria-valuemax="100">
                                                    <span class="block h-full bg-ok" style=format!("width:{pct}%")></span>
                                                </span>
                                                {if missing.is_empty() { "Profile complete".to_owned() }
                                                 else { format!("Profile {pct}% complete. Missing: {}", missing.join(", ")) }}
                                            </p>
                                        }
                                    })}
                                    {record.previously.clone().map(|(old, end)| view! {
                                        <p class="text-sm text-ink-3">"Previously "<a class="underline" href=format!("/people/{old}")>{format!("employed until {end}")}</a></p>
                                    })}
                                    {record.data_download.then(|| view! {
                                        <a class="btn mt-2" href=format!("/people/{id}/data.zip") download>"Download their data"</a>
                                    })}
                                    {record.offboard.then(|| {
                                        let href = format!("/people/{id}/offboard");
                                        match record.last_day.clone() {
                                            Some(day) => view! { <p class="text-sm text-ink-2">"Leaving. "<a class="underline" href=href>{format!("Last day {day}")}</a></p> }.into_any(),
                                            None => view! { <a class="btn mt-2" href=href>"Offboard"</a> }.into_any(),
                                        }
                                    })}
                                </div>
                            </div>
                            {record.archived.clone().map(|(last, purge)| view! {
                                <p class="max-w-200 rounded-lg border border-line bg-surface-muted px-6 py-4 text-ink-2">
                                    {format!("{first}'s last day was {last}. This record is read-only, and will be deleted on {purge}.")}
                                </p>
                            })}
                            <Section id=id.clone() section="job" title="Job" fields=&JOB record=record.clone() save/>
                            {record.pay.map(|has| view! {
                                <PaySection id=id.clone() has form=record.pay_form.clone() date_format=record.date_format.clone() stamps=record.stamps.clone()/>
                            })}
                            {personal.then(|| view! {
                                <Section id=id.clone() section="personal" title="Personal" fields=&PERSONAL record=record.clone() save/>
                            })}
                            {record.sensitive.clone().map(|fields| view! {
                                <BankSection id=id.clone() fields edit=record.edit_sensitive stamps=record.stamps.clone()/>
                            })}
                            {record.contacts.clone().map(|contacts| view! {
                                <ContactsSection id=id.clone() contacts edit=record.edit.is_some() change/>
                            })}
                            {record.leave.clone().map(|leave| view! { <leave::LeaveSection id=id.clone() leave/> })}
                            <invites::InviteSection id=id.clone()/>
                            <ask::AskSection employee=id.clone()/>
                            {record.history.clone().map(|history| view! { <HistorySection history/> })}
                            {record.documents.clone().map(|docs| view! {
                                <DocumentsSection id=id.clone() docs kinds=record.upload.clone()
                                    date_format=record.date_format.clone()/>
                            })}
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| profile.refetch() page=true/> }.into_any()
                    }
                };
                signed_in_page(me.await, page)
            })}
        </Suspense>
    }
}

/// S9's Pay (#70, #71): the dated series, masked until revealed. The revealed series lives
/// only in this component, so it's gone once the page is left (TRD §4). For HR (`form`), Edit
/// pay at `?edit=pay` adds a rate; the form starts empty, so no amount reaches the page.
#[component]
fn PaySection(
    id: String,
    has: bool,
    form: Option<(String, String)>,
    date_format: String,
    stamps: Vec<(String, String)>,
) -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let editing = form.is_some() && query.read_untracked().get("edit").as_deref() == Some("pay");
    let saved = move || query.read().get("saved").as_deref() == Some("pay");
    let reveal = ServerAction::<RevealPay>::new();
    let error = Signal::derive(move || failure(reveal.value().get()));
    let reveal_id = id.clone();
    let value = move || match reveal.value().get().and_then(Result::ok) {
        Some(rates) => view! {
            <ul class="grid gap-2">
                {rates.into_iter().map(|(pay, note)| view! {
                    <li>{pay}<span class="block text-sm text-ink-3">{note}</span></li>
                }).collect_view()}
            </ul>
        }
        .into_any(),
        None => view! {
            <span class="mask" role="img" aria-label="Hidden">"••••"</span>
            <button type="button" class="btn ml-2" aria-label="Reveal pay. Your name is logged"
                disabled=move || reveal.pending().get()
                on:click={
                    let id = reveal_id.clone();
                    move |_| { reveal.dispatch(RevealPay { id: id.clone() }); }
                }>"Reveal"</button>
        }
        .into_any(),
    };
    let body = match form.clone().filter(|_| editing) {
        Some((currency, number_format)) => view! {
            <PayForm id=id currency example=format::number("3900.00", &number_format) date_format/>
        }
        .into_any(),
        None => view! {
            <Alert message=error/>
            <dl>
                <div class=ROW>
                    <dt class="text-sm text-ink-3">"Salary"</dt>
                    <dd>{if has { value.into_any() } else { view! { <span class="text-ink-3">"Not set"</span> }.into_any() }}</dd>
                </div>
            </dl>
        }
        .into_any(),
    };
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="pay-h">
            <div class="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 id="pay-h" class="text-lg font-semibold text-ink">"Pay"</h2>
                <Stamp stamps section="pay"/>
                {has.then(|| view! { <span class="text-sm text-ink-3">"Hidden until revealed. Each reveal is logged"</span> })}
                <span class="text-sm font-medium text-ok" role="status">{move || saved().then_some("Saved")}</span>
                {(form.is_some() && !editing).then(|| view! {
                    <a class="btn edit ml-auto" href="?edit=pay">"Edit pay"</a>
                })}
            </div>
            {body}
        </section>
    }
}

/// S9's add-a-rate form (#71). It starts empty: no amount is ever put in the page.
#[component]
fn PayForm(id: String, currency: String, example: String, date_format: String) -> impl IntoView {
    let add = ServerAction::<AddPayRate>::new();
    let lines = move || -> Vec<String> {
        failure(add.value().get())
            .map(|m| m.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let has = move |l: &'static str| lines().iter().any(|x| x == l);
    let bad = move |field: &'static str| {
        Signal::derive(move || has(field) || field == "effective_date" && has("taken"))
    };
    let alert = Signal::derive(move || {
        let lines = lines();
        let fields = ["amount", "frequency", "effective_date", "taken"];
        match lines.len() {
            0 => None,
            1 if lines[0] == "frequency" => {
                Some("Choose how often they're paid. Nothing was saved yet.".to_owned())
            }
            1 if fields.contains(&lines[0].as_str()) => {
                Some("1 thing to fix. Nothing was saved yet.".to_owned())
            }
            n if lines.iter().all(|l| fields.contains(&l.as_str())) => {
                Some(format!("{n} things to fix. Nothing was saved yet."))
            }
            _ => Some(lines.join(" ")),
        }
    });
    let day = format::date("2026-01-05", &date_format);
    let amount = example.clone();
    view! {
        <ActionForm action=add attr:novalidate=true attr:aria-label="Add a pay rate">
            <input type="hidden" name="id" value=id.clone()/>
            <div class="grid gap-4">
                <Alert message=alert/>
                <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">
                    <Checked label="New amount" name="amount" placeholder=example hint=currency bad=bad("amount")
                        error=move || format!("Enter the amount as a number, like {amount}")/>
                    <Checked label="Starts" name="effective_date" placeholder=format!("e.g. {day}")
                        hint="The day the new rate applies from" bad=bad("effective_date")
                        error=move || if has("taken") {
                            "A rate already starts on that date. Choose another day".to_owned()
                        } else {
                            format!("Enter a date on or after their start date, like {day}")
                        }/>
                    <div class="min-[1280px]:col-span-2">
                        <Options legend="Paid" name="frequency"
                            options=FREQUENCY.map(|(v, l)| (v, l.to_owned())).into() current="monthly".to_owned()/>
                    </div>
                </div>
            </div>
            <div class="mt-5 flex flex-wrap items-center justify-end gap-2">
                <a class="btn" href=format!("/people/{id}")>"Cancel"</a>
                <button type="submit" class="btn pri" disabled=move || add.pending().get()
                    aria-busy=move || add.pending().get().to_string()>
                    {move || if add.pending().get() { "Saving" } else { "Add rate" }}
                </button>
            </div>
        </ActionForm>
    }
}

/// S9's Bank and ID (#72): each field masked, with its own Reveal; a revealed value lives only
/// in its row, so it's gone once the page is left (TRD §4). For HR (`edit`), Edit bank and ID
/// at `?edit=bank` opens a form that starts empty, so no value reaches the page.
#[component]
fn BankSection(
    id: String,
    fields: Vec<(String, Option<String>)>,
    edit: bool,
    stamps: Vec<(String, String)>,
) -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let editing = edit && query.read_untracked().get("edit").as_deref() == Some("bank");
    let saved = move || query.read().get("saved").as_deref() == Some("bank");
    let any = fields.iter().any(|(_, m)| m.is_some());
    let body = if editing {
        view! { <BankForm id=id/> }.into_any()
    } else {
        view! {
            <dl>
                {fields.into_iter().zip(SENSITIVE).map(|((field, masked), (_, label))| view! {
                    <SensitiveRow id=id.clone() field label masked/>
                }).collect_view()}
            </dl>
        }
        .into_any()
    };
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="bank-h">
            <div class="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 id="bank-h" class="text-lg font-semibold text-ink">"Bank and ID"</h2>
                <Stamp stamps section="bank"/>
                {any.then(|| view! { <span class="text-sm text-ink-3">"Hidden until revealed. Each reveal is logged"</span> })}
                <span class="text-sm font-medium text-ok" role="status">{move || saved().then_some("Saved")}</span>
                {(edit && !editing).then(|| view! {
                    <a class="btn edit ml-auto" href="?edit=bank">"Edit bank and ID"</a>
                })}
            </div>
            {body}
        </section>
    }
}

/// One Bank and ID row: "Not set", or the masked value with its Reveal.
#[component]
fn SensitiveRow(
    id: String,
    field: String,
    label: &'static str,
    masked: Option<String>,
) -> impl IntoView {
    let reveal = ServerAction::<RevealSensitive>::new();
    let error = Signal::derive(move || failure(reveal.value().get()));
    let value = move || match (reveal.value().get().and_then(Result::ok), masked.clone()) {
        (_, None) => view! { <span class="text-ink-3">"Not set"</span> }.into_any(),
        (Some(v), _) => view! { <span>{v}</span> }.into_any(),
        (None, Some(m)) => {
            let hidden = match m.strip_prefix("•••• ") {
                Some(tail) => format!("Hidden, ends in {tail}"),
                None => "Hidden".to_owned(),
            };
            let (id, field) = (id.clone(), field.clone());
            view! {
                <span class="mask" role="img" aria-label=hidden>{m}</span>
                <button type="button" class="btn ml-2"
                    aria-label=format!("Reveal {}. Your name is logged", label.to_lowercase())
                    disabled=move || reveal.pending().get()
                    on:click=move |_| { reveal.dispatch(RevealSensitive { id: id.clone(), field: field.clone() }); }>
                    "Reveal"
                </button>
            }
            .into_any()
        }
    };
    view! {
        <div class=ROW>
            <dt class="text-sm text-ink-3">{label}</dt>
            <dd>{value}<Alert message=error/></dd>
        </div>
    }
}

/// S9's Edit bank and ID form (#72). It starts empty: no stored value is ever put in the page.
#[component]
fn BankForm(id: String) -> impl IntoView {
    let save = ServerAction::<SaveSensitive>::new();
    let alert = Signal::derive(move || failure(save.value().get()));
    view! {
        <ActionForm action=save attr:novalidate=true attr:aria-label="Edit bank and ID">
            <input type="hidden" name="id" value=id.clone()/>
            <div class="grid gap-4">
                <Alert message=alert/>
                <p class="text-sm text-ink-3">"Leave a field blank to keep what's stored."</p>
                <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">
                    {SENSITIVE.map(|(field, label)| view! {
                        <Checked label name=format!("values[{field}]") optional=true
                            bad=Signal::stored(false) error=|| ""/>
                    }).collect_view()}
                </div>
            </div>
            <div class="mt-5 flex flex-wrap items-center justify-end gap-2">
                <a class="btn" href=format!("/people/{id}")>"Cancel"</a>
                <button type="submit" class="btn pri" disabled=move || save.pending().get()
                    aria-busy=move || save.pending().get().to_string()>
                    {move || if save.pending().get() { "Saving" } else { "Save" }}
                </button>
            </div>
        </ActionForm>
    }
}

/// S9's Emergency contacts (#72), in order. For whoever may edit (`EditPersonal`): Add, and on
/// each contact Move up, Move down, Edit and Remove, each a plain form so it works unhydrated.
#[component]
fn ContactsSection(
    id: String,
    contacts: Vec<Contact>,
    edit: bool,
    change: ServerAction<ChangeContact>,
) -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let editing = edit && query.read_untracked().get("edit").as_deref() == Some("emergency");
    // a failed move or removal keeps the URL's `?saved=`, so it hides the "Saved" it would contradict
    let saved = move || {
        query.read().get("saved").as_deref() == Some("emergency")
            && !matches!(change.value().get(), Some(Err(_)))
    };
    // the last move's error belongs to the list, not a form opened since
    let error = Signal::derive(move || (!editing).then(|| failure(change.value().get())).flatten());
    let last = contacts.len().saturating_sub(1);
    let body = if editing {
        let picked = query.read_untracked().get("contact").unwrap_or_default();
        let contact = contacts.into_iter().find(|(i, ..)| *i == picked);
        view! { <ContactForm id=id contact/> }.into_any()
    } else if contacts.is_empty() {
        view! { <p class="text-sm text-ink-3">"No emergency contacts yet."</p> }.into_any()
    } else {
        view! {
            <ol>
                {contacts.into_iter().enumerate().map(|(n, (cid, name, relationship, phone))| {
                    let button = |to: &'static str, text: &'static str, label: String| view! {
                        <ContactButton action=change id=id.clone() contact=cid.clone() from=n to text label/>
                    };
                    view! {
                        <li class="flex flex-wrap items-center gap-x-4 gap-y-2 border-t border-line-2 py-2.5 first:border-t-0">
                            <div class="min-w-0 grow">
                                <p class="text-ink">{name.clone()}
                                    {(!relationship.is_empty()).then(|| view! { <span class="ml-2 text-sm text-ink-3">{relationship}</span> })}
                                </p>
                                <p class="text-sm text-ink-2">{phone}</p>
                            </div>
                            {edit.then(|| view! {
                                <div class="flex flex-wrap gap-2">
                                    {(n > 0).then(|| button("up", "Move up", format!("Move up {name}")))}
                                    {(n < last).then(|| button("down", "Move down", format!("Move down {name}")))}
                                    <a class="btn" href=format!("?edit=emergency&contact={cid}")
                                        aria-label=format!("Edit {name}")>"Edit"</a>
                                    {button("remove", "Remove", format!("Remove {name}"))}
                                </div>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ol>
        }
        .into_any()
    };
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="emergency-h">
            <div class="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 id="emergency-h" class="text-lg font-semibold text-ink">"Emergency contacts"</h2>
                <span class="text-sm font-medium text-ok" role="status">{move || saved().then_some("Saved")}</span>
                {(edit && !editing).then(|| view! {
                    <a class="btn edit ml-auto" href="?edit=emergency">"Add emergency contact"</a>
                })}
            </div>
            <Alert message=error/>
            {body}
        </section>
    }
}

/// S9's Documents (#73): each with its kind, expiry and who uploaded it, downloaded through
/// the app. For HR (`kinds`), Upload document at `?edit=documents` is a plain multipart form
/// posted to `/api/documents/{id}`, which comes back with `?problem=` when it refuses.
#[component]
fn DocumentsSection(
    id: String,
    docs: Vec<Doc>,
    kinds: Option<Vec<(String, String)>>,
    date_format: String,
) -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let editing =
        kinds.is_some() && query.read_untracked().get("edit").as_deref() == Some("documents");
    let saved = move || query.read().get("saved").as_deref() == Some("documents");
    let problem = query
        .read_untracked()
        .get("problem")
        .map(|p| match p.as_str() {
            "type" => "Upload a PDF, JPEG, PNG, WebP or HEIC file.".to_owned(),
            "size" => "Upload a file of up to 10 MB.".to_owned(),
            "kind" => "Pick a document kind.".to_owned(),
            "date" => format!(
                "Enter the expiry date as {}, or leave it blank.",
                date_format
            ),
            _ => "Choose a file to upload.".to_owned(),
        });
    let sent = sending();
    let body = match (editing, kinds.clone()) {
        (true, Some(kinds)) if kinds.is_empty() => view! {
            <p class="text-sm text-ink-2">"No document kinds yet. "
                <a href="/settings?section=document_kinds">"Add them in Settings"</a>
                " first."</p>
        }.into_any(),
        (true, Some(kinds)) => view! {
            <form method="post" action=format!("/api/documents/{id}") enctype="multipart/form-data"
                novalidate aria-label="Upload document" on:submit=move |_| sent.set(true)>
                <div class="grid gap-4">
                    <Alert message=Signal::stored(problem)/>
                    <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">
                        <label class=LABEL>
                            "Document kind"
                            <select class=SELECT name="kind">
                                {kinds.into_iter().map(|(k, name)| view! { <option value=k>{name}</option> }).collect_view()}
                            </select>
                        </label>
                        <Checked label="Expires" name="expires_on" optional=true
                            hint=format!("As {}", date_format) bad=Signal::stored(false) error=|| ""/>
                        <label class=LABEL>
                            "File"
                            <input class="text-md text-ink" type="file" name="file" aria-describedby="file-note"
                                accept=".pdf,.jpg,.jpeg,.png,.webp,.heic,application/pdf,image/jpeg,image/png,image/webp,image/heic"/>
                            <span id="file-note" class="text-xs font-regular text-ink-3">"PDF, JPEG, PNG, WebP or HEIC, up to 10 MB"</span>
                        </label>
                    </div>
                </div>
                <div class="mt-5 flex flex-wrap items-center justify-end gap-2">
                    <a class="btn" href=format!("/people/{id}")>"Cancel"</a>
                    <button type="submit" class="btn pri" disabled=move || sent.get()>"Upload"</button>
                </div>
            </form>
        }.into_any(),
        _ if docs.is_empty() => view! { <p class="text-sm text-ink-3">"No documents yet."</p> }.into_any(),
        _ => view! {
            <dl>
                {docs.into_iter().map(|d| {
                    let expires = d.expires.map(|e| format!("Expires {e}"));
                    let logged = d.sensitive.then_some(". Your name is logged");
                    view! {
                        <div class=ROW>
                            <dt class="text-sm text-ink-3">{d.kind}</dt>
                            <dd class="min-w-0">
                                // a file, not a page: `rel=external` keeps the router out of it
                                <a href=format!("/documents/{}", d.id) download rel="external" class="break-all"
                                    aria-label=format!("Download {}{}", d.filename, logged.unwrap_or_default())>
                                    {format!("Download {}", d.filename)}
                                </a>
                                <p class="text-sm text-ink-2">{expires}</p>
                                <p class="text-sm text-ink-3">{d.uploaded}</p>
                            </dd>
                        </div>
                    }
                }).collect_view()}
            </dl>
        }.into_any(),
    };
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="documents-h">
            <div class="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 id="documents-h" class="text-lg font-semibold text-ink">"Documents"</h2>
                <span class="text-sm font-medium text-ok" role="status">{move || saved().then_some("Saved")}</span>
                {(kinds.is_some() && !editing).then(|| view! {
                    <a class="btn edit ml-auto" href="?edit=documents">"Upload document"</a>
                })}
            </div>
            {body}
        </section>
    }
}

/// S10: the Field history at the foot of S9, newest first, filtered by section in the browser.
// shortcut: the newest 200 changes, no paging, and no reveal of masked values; add both when someone needs them.
#[component]
fn HistorySection(history: History) -> impl IntoView {
    let section = RwSignal::new(String::new());
    let events = history.events;
    let shown = move || {
        events
            .iter()
            .filter(|e| section.read().is_empty() || e.section == *section.read())
            .cloned()
            .collect::<Vec<_>>()
    };
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="history-h">
            <div class="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 id="history-h" class="text-lg font-semibold text-ink">"History"</h2>
                <label class="ml-auto flex items-center gap-2 text-sm text-ink-2">
                    "Section"
                    <select class=SELECT on:change=move |e| section.set(event_target_value(&e))>
                        <option value="">"All"</option>
                        {HISTORY_SECTIONS.iter().map(|s| view! { <option value=*s>{*s}</option> }).collect_view()}
                    </select>
                </label>
            </div>
            {move || {
                let list = shown();
                if list.is_empty() {
                    let none = if section.read().is_empty() {
                        format!("No changes since created on {}.", history.created)
                    } else {
                        "No changes in this section.".to_owned()
                    };
                    return view! { <p class="text-sm text-ink-3">{none}</p> }.into_any();
                }
                view! {
                    <ol aria-label="Change history">
                        {list.into_iter().map(|e| {
                            let change = if e.masked {
                                "changed (hidden)".to_owned()
                            } else {
                                format!("{} → {}", e.old.as_deref().unwrap_or("not set"), e.new.as_deref().unwrap_or("not set"))
                            };
                            let by = match (e.source.as_str(), &e.approved_by) {
                                ("manual", None) => e.by.clone(),
                                ("manual", Some(a)) => format!("{}, approved by {a}", e.by),
                                (src, _) => format!("{}, {src}", e.by),
                            };
                            view! {
                                <li class=ROW>
                                    <span class="text-sm text-ink-3">{e.section}</span>
                                    <div class="min-w-0">
                                        <p>{format!("{}: ", e.field)}<span class="break-words">{change}</span></p>
                                        <p class="text-sm text-ink-3">{format!("{by}, {}", e.on)}</p>
                                        {e.overwrote_newer.then(|| view! {
                                            <p class="text-sm text-ink-2">"Replaced a newer change"</p>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ol>
                }.into_any()
            }}
        </section>
    }
}

/// One contact's Move up, Move down or Remove, as its own form.
#[component]
fn ContactButton(
    action: ServerAction<ChangeContact>,
    id: String,
    contact: String,
    from: usize,
    to: &'static str,
    text: &'static str,
    label: String,
) -> impl IntoView {
    view! {
        <ActionForm action>
            <input type="hidden" name="id" value=id/>
            <input type="hidden" name="contact" value=contact/>
            <input type="hidden" name="from" value=from/>
            <input type="hidden" name="change" value=to/>
            <button type="submit" class="btn" aria-label=label disabled=move || action.pending().get()>{text}</button>
        </ActionForm>
    }
}

/// S9's add or edit Emergency contact form (#72): empty to add, filled to edit `contact`.
#[component]
fn ContactForm(id: String, contact: Option<Contact>) -> impl IntoView {
    let save = ServerAction::<SaveContact>::new();
    let alert = Signal::derive(move || failure(save.value().get()));
    let (cid, name, relationship, phone) = contact.unwrap_or_default();
    let title = if cid.is_empty() {
        "Add emergency contact"
    } else {
        "Edit emergency contact"
    };
    view! {
        <ActionForm action=save attr:novalidate=true attr:aria-label=title>
            <input type="hidden" name="id" value=id.clone()/>
            <input type="hidden" name="contact" value=cid/>
            <div class="grid gap-4">
                <Alert message=alert/>
                <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">
                    <Checked label="Name" name="name" value=name bad=Signal::stored(false) error=|| ""/>
                    <Checked label="Relationship" name="relationship" value=relationship optional=true
                        bad=Signal::stored(false) error=|| ""/>
                    <Checked label="Phone" name="phone" kind="tel" value=phone bad=Signal::stored(false) error=|| ""/>
                </div>
            </div>
            <div class="mt-5 flex flex-wrap items-center justify-end gap-2">
                <a class="btn" href=format!("/people/{id}")>"Cancel"</a>
                <button type="submit" class="btn pri" disabled=move || save.pending().get()
                    aria-busy=move || save.pending().get().to_string()>
                    {move || if save.pending().get() { "Saving" } else { "Save" }}
                </button>
            </div>
        </ActionForm>
    }
}

/// What a S9 field's stored value reads as on screen, for one an editor may pick: the
/// Department or Employee name, the employment type's label, a date in the Company's format.
fn shown_value(record: &Record, field: &str, raw: &str) -> String {
    let named =
        |list: &[(String, String)]| list.iter().find(|(i, _)| i == raw).map(|(_, n)| n.clone());
    let (departments, people) = record.edit.clone().unwrap_or_default();
    match field {
        _ if raw.is_empty() => Some("Not set".to_owned()),
        "department_id" => named(&departments),
        "manager_id" => named(&people),
        "employment_type" => EMPLOYMENT
            .iter()
            .find(|(t, _)| *t == raw)
            .map(|(_, l)| (*l).to_owned()),
        "start_date" | "date_of_birth" => Some(format::date(raw, &record.date_format)),
        _ => None,
    }
    .unwrap_or_else(|| raw.to_owned())
}

/// A section's "Updated 18 Nov by Jordan Lee", when it changed since the Employee was added.
#[component]
fn Stamp(stamps: Vec<(String, String)>, section: &'static str) -> impl IntoView {
    stamps
        .into_iter()
        .find(|(s, _)| s == section)
        .map(|(_, text)| {
            view! {
                <span class="text-sm text-ink-3">{text}</span>
            }
        })
}

/// One S9 section: its fields read-only with an Edit button for whoever may edit, or, at
/// `?edit=<section>`, the form that saves just this section, with the conflict callout when
/// someone else saved since it opened (TRD §5).
#[component]
fn Section(
    id: String,
    section: &'static str,
    title: &'static str,
    fields: &'static [(&'static str, &'static str)],
    record: Record,
    save: ServerAction<SaveProfile>,
) -> impl IntoView {
    let query = leptos_router::hooks::use_query_map();
    let editing = query.read_untracked().get("edit").as_deref() == Some(section);
    let saved = move || query.read().get("saved").as_deref() == Some(section);
    let heading = format!("{section}-h");
    let lower = title.to_lowercase();
    let recent = record.recent.clone();
    let values: Vec<(&'static str, &'static str, String, Option<String>)> = fields
        .iter()
        .filter_map(|(f, label)| {
            let (_, raw, shown) = record.fields.iter().find(|(k, ..)| k == f)?;
            Some((*f, *label, raw.clone(), shown.clone()))
        })
        .collect();
    let head = view! {
        <div class="mb-2 flex flex-wrap items-center gap-x-3 gap-y-2">
            <h2 id=heading.clone() class="text-lg font-semibold text-ink">{title}</h2>
            <Stamp stamps=record.stamps.clone() section/>
            <span class="text-sm font-medium text-ok" role="status">{move || saved().then_some("Saved")}</span>
            {(record.edit.is_some() && !editing).then(|| view! {
                <a class="btn edit ml-auto" href=format!("?edit={section}")>{format!("Edit {lower}")}</a>
            })}
        </div>
    };
    let body = if editing && record.edit.is_some() {
        view! { <SectionForm id section lower values record save/> }.into_any()
    } else {
        let mut rows: Vec<(&str, Option<String>, bool)> = values
            .into_iter()
            .map(|(f, label, _, shown)| (label, shown, recent.iter().any(|r| r == f)))
            .collect();
        if section == "job" {
            rows.insert(0, ("Work email", Some(record.work_email.clone()), false));
        }
        view! {
            <dl>
                {rows.into_iter().map(|(label, value, changed)| view! {
                    <div class=ROW>
                        <dt class="text-sm text-ink-3">{label}{changed.then(|| view! {
                            <i class="ml-1.5 inline-block size-1.5 rounded-full bg-action align-middle" aria-hidden="true"></i>
                            <span class="sr-only">" changed recently"</span>
                        })}</dt>
                        <dd>{match value {
                            Some(v) => v.into_any(),
                            None => view! { <span class="text-ink-3">"Not set"</span> }.into_any(),
                        }}</dd>
                    </div>
                }).collect_view()}
            </dl>
        }
        .into_any()
    };
    view! {
        <section class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby=heading>
            {head}
            {body}
        </section>
    }
}

/// The edit form of one S9 section: what it opened with (`version`, `opened[...]`) travels with
/// the typed `values[...]`, so the server can tell what someone else changed meanwhile.
#[component]
fn SectionForm(
    id: String,
    section: &'static str,
    lower: String,
    values: Vec<(&'static str, &'static str, String, Option<String>)>,
    record: Record,
    save: ServerAction<SaveProfile>,
) -> impl IntoView {
    let lines = move || -> Vec<String> {
        failure(save.value().get())
            .map(|m| m.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let conflict = move || {
        let lines = lines();
        let who = lines.first()?.strip_prefix("conflict ")?.to_owned();
        let theirs: Vec<(String, String)> = lines[1..]
            .iter()
            .map(|l| {
                let (f, v) = l.split_once(' ').unwrap_or((l, ""));
                (f.to_owned(), v.to_owned())
            })
            .collect();
        Some((who, theirs))
    };
    let bad = move |field: &'static str| Signal::derive(move || lines().iter().any(|l| l == field));
    let alert = Signal::derive(move || {
        let lines = lines();
        match lines.len() {
            _ if conflict().is_some() => None,
            0 => None,
            n if lines
                .iter()
                .all(|l| JOB.iter().chain(&PERSONAL).any(|(f, _)| f == l)) =>
            {
                Some(if n == 1 {
                    "1 thing to fix. Nothing was saved yet.".to_owned()
                } else {
                    format!("{n} things to fix. Nothing was saved yet.")
                })
            }
            _ => Some(lines.join(" ")),
        }
    });
    let (departments, people) = record.edit.clone().unwrap_or_default();
    let df = record.date_format.clone();
    let example = format::date("2026-01-05", &df);
    let labels: Vec<(&'static str, &'static str)> =
        values.iter().map(|(f, l, ..)| (*f, *l)).collect();
    let callout_record = record.clone();
    let here = format!("/people/{id}");
    let form_label = format!("Edit {lower} details");
    let inputs = values.into_iter().map(|(field, label, raw, shown)| {
        let name = format!("values[{field}]");
        let choose = |list: Vec<(String, String)>, none: &'static str| {
            let mut list: Vec<_> = list.into_iter().filter(|(i, _)| *i != id).collect();
            // keep a current choice that's no longer offered (an archived Department)
            if !raw.is_empty() && !list.iter().any(|(i, _)| *i == raw) {
                list.insert(0, (raw.clone(), shown.clone().unwrap_or_default()));
            }
            view! {
                <label class=LABEL>
                    {label}
                    <select class=SELECT name=name.clone() aria-invalid=move || bad(field).get().then_some("true")>
                        <option value="">{none}</option>
                        {list.into_iter().map(|(i, n)| view! { <option value=i.clone() selected=i == raw>{n}</option> }).collect_view()}
                    </select>
                </label>
            }.into_any()
        };
        match field {
            "department_id" => choose(departments.clone(), "No department"),
            "manager_id" => choose(people.clone(), "No manager"),
            "employment_type" => view! {
                <div class="min-[1280px]:col-span-2">
                    <Options legend="Employment" name="values[employment_type]"
                        options=EMPLOYMENT.map(|(v, l)| (v, l.to_owned())).into() current=raw/>
                </div>
            }.into_any(),
            _ => {
                let date = field == "start_date" || field == "date_of_birth";
                let value = if date && !raw.is_empty() { format::date(&raw, &df) } else { raw.clone() };
                let kind = match field { "personal_email" => "email", "phone" => "tel", _ => "text" };
                let error = match field {
                    "first_name" => "Enter a first name".to_owned(),
                    "last_name" => "Enter a last name".to_owned(),
                    "job_title" => "Keep the job title to 200 characters".to_owned(),
                    "start_date" => format!("Enter a date like {example}, on or before their first pay and last day"),
                    "date_of_birth" => format!("Enter a date like {example}"),
                    "personal_email" => "Enter an email, like name@example.com".to_owned(),
                    "phone" => "Keep the phone number to 50 characters".to_owned(),
                    _ => "Keep the address to 500 characters".to_owned(),
                };
                let wide = field == "address";
                view! {
                    <div class=if wide { "min-[1280px]:col-span-2" } else { "" }>
                        <Checked label name kind value bad=bad(field) error=move || error.clone()
                            optional=!matches!(field, "first_name" | "last_name" | "start_date")
                            placeholder=if date { format!("e.g. {example}") } else { String::new() }/>
                    </div>
                }
                .into_any()
            }
        }
        .into_any()
    }).collect_view();
    view! {
        <ActionForm action=save attr:novalidate=true attr:aria-label=form_label>
            <input type="hidden" name="id" value=id.clone()/>
            <input type="hidden" name="section" value=section/>
            <input type="hidden" name="version" value=record.version/>
            {labels.iter().map(|(f, _)| {
                let raw = record.fields.iter().find(|(k, ..)| k == f).map(|(_, r, _)| r.clone()).unwrap_or_default();
                view! { <input type="hidden" name=format!("opened[{f}]") value=raw/> }
            }).collect_view()}
            <div class="grid gap-4">
                <Alert message=alert/>
                {move || conflict().map(|(who, theirs)| {
                    let list = theirs.into_iter().map(|(f, v)| {
                        let label = labels.iter().find(|(k, _)| *k == f).map_or(f.clone(), |(_, l)| (*l).to_owned());
                        view! { <li>{format!("{label}: {}", shown_value(&callout_record, &f, &v))}</li> }
                    }).collect_view();
                    view! {
                        <div role="alert" class="rounded-md border border-danger-line bg-danger-tint px-4 py-3 text-sm text-danger">
                            <p class="font-semibold text-ink">{format!("{who} changed this while you were editing.")}</p>
                            <p>"Their version:"</p>
                            <ul class="list-disc pl-5">{list}</ul>
                            <p>"If you save, yours replaces it, and both stay in the history."</p>
                            <div class="mt-2.5 flex gap-2">
                                <a class="btn" href=here.clone()>"Use their version"</a>
                                <button class="btn" type="submit" name="force" value="on">"Keep mine"</button>
                            </div>
                        </div>
                    }
                })}
                <div class="grid gap-x-10 gap-y-4 min-[1280px]:grid-cols-2">{inputs}</div>
            </div>
            <div class="mt-5 flex flex-wrap items-center justify-end gap-2">
                <a class="btn" href=format!("/people/{id}")>"Cancel"</a>
                <button type="submit" class="btn pri" disabled=move || save.pending().get()
                    aria-busy=move || save.pending().get().to_string()>
                    {move || if save.pending().get() { "Saving".to_owned() } else { format!("Save {lower}") }}
                </button>
            </div>
        </ActionForm>
    }
}
