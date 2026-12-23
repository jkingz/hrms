//! Leave (M5, TRD §6). `count` is the pure arithmetic: Working days per month, and where
//! Unpaid days fall. `store` reads Balances and saves leave requests.

use crate::{Alert, Failed, INTERNAL, failure};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};

/// One Leave type's Balance in one Leave year. `allowance` is None for an Untracked leave
/// type, which only counts days taken (`approved`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub type_id: String,
    pub name: String,
    pub paid: bool,
    /// Days beyond the Balance go as Unpaid days (true) or the request is blocked (false).
    pub overflow_as_unpaid: bool,
    pub allowance: Option<f64>,
    pub carried_over: f64,
    pub adjustment: f64,
    pub approved: f64,
    pub pending: f64,
}

/// What a choice of Leave type and dates comes to before it's sent: E2's summary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The chosen Leave type, with its Balance in the Leave year the request starts in.
    pub kind: Balance,
    /// Each month as (first day, Working days, Unpaid days).
    pub months: Vec<(String, u32, u32)>,
    pub counted: u32,
    pub unpaid: u32,
    /// Each Leave year as (year, days available before it, None when Untracked; days asked).
    pub years: Vec<(i64, Option<f64>, u32)>,
    /// Days beyond what's available, summed over the Leave years.
    pub short: u32,
    /// Company holidays in the range, as (day, name).
    pub holidays: Vec<(String, String)>,
    pub weekend: bool,
    /// A pending or approved request it overlaps, as (id, start, end).
    pub overlap: Option<(String, String, String)>,
}

impl Balance {
    /// Allowance + Carried over + Adjustment − approved days; None when Untracked.
    pub fn left(&self) -> Option<f64> {
        self.allowance
            .map(|a| a + self.carried_over + self.adjustment - self.approved)
    }
}

pub mod count {
    /// Working days from `start` to `end` (ISO dates, both counted), per calendar month as (its
    /// first day, days), months with none left out. Weekends and `holidays` aren't counted.
    /// None for a date that isn't one, or an end before the start.
    pub fn working_days(start: &str, end: &str, holidays: &[String]) -> Option<Vec<(String, u32)>> {
        let (from, to) = (day_number(start)?, day_number(end)?);
        if to < from {
            return None;
        }
        let mut months: Vec<(String, u32)> = Vec::new();
        for n in from..=to {
            let (y, m, d) = civil(n);
            let iso = format!("{y:04}-{m:02}-{d:02}");
            if weekday(n) >= 5 || holidays.contains(&iso) {
                continue;
            }
            let month = format!("{y:04}-{m:02}-01");
            match months.last_mut() {
                Some((last, days)) if *last == month => *days += 1,
                _ => months.push((month, 1)),
            }
        }
        Some(months)
    }

    /// Days since 1970-01-01 of an ISO date; None when it isn't a real one.
    pub fn day_number(iso: &str) -> Option<i64> {
        let mut parts = iso.splitn(3, '-').map(|p| p.parse::<i64>().ok());
        let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
        if !(1..=12).contains(&m) || d < 1 || d > month_length(y, m) {
            return None;
        }
        // Howard Hinnant's days_from_civil
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(era * 146_097 + doe - 719_468)
    }

    /// The (year, month, day) of a day number.
    pub fn civil(n: i64) -> (i64, i64, i64) {
        let z = n + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (
            if m <= 2 {
                yoe + era * 400 + 1
            } else {
                yoe + era * 400
            },
            m,
            d,
        )
    }

    /// 0 for Monday through 6 for Sunday.
    pub fn weekday(n: i64) -> i64 {
        // 1970-01-01 was a Thursday
        (n + 3).rem_euclid(7)
    }

    pub fn month_length(y: i64, m: i64) -> i64 {
        match m {
            2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    /// Each month as (first day, days, Unpaid days): each Leave year's `short` days, as (year,
    /// days), fall on that year's last working days in the request.
    pub fn with_unpaid(months: &[(String, u32)], short: &[(i64, u32)]) -> Vec<(String, u32, u32)> {
        let mut left: Vec<(i64, u32)> = short.to_vec();
        let mut out: Vec<(String, u32, u32)> =
            months.iter().map(|(m, d)| (m.clone(), *d, 0)).collect();
        for (month, days, unpaid) in out.iter_mut().rev() {
            let year: i64 = month[..4].parse().unwrap_or_default();
            if let Some((_, s)) = left.iter_mut().find(|(y, _)| *y == year) {
                *unpaid = (*s).min(*days);
                *s -= *unpaid;
            }
        }
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn months(m: &[(&str, u32)]) -> Vec<(String, u32)> {
            m.iter().map(|(m, d)| ((*m).to_owned(), *d)).collect()
        }

        #[test]
        fn unpaid_days_are_the_last_ones_of_their_leave_year() {
            let req = months(&[("2025-11-01", 2), ("2025-12-01", 3), ("2026-01-01", 1)]);
            // 2025 is 4 days short: December's 3, then 1 of November's
            assert_eq!(
                with_unpaid(&req, &[(2025, 4)]),
                [
                    ("2025-11-01".to_owned(), 2, 1),
                    ("2025-12-01".to_owned(), 3, 3),
                    ("2026-01-01".to_owned(), 1, 0)
                ]
            );
            // only 2026 is short: its own day, never one of 2025's
            assert_eq!(
                with_unpaid(&req, &[(2025, 0), (2026, 1)]),
                [
                    ("2025-11-01".to_owned(), 2, 0),
                    ("2025-12-01".to_owned(), 3, 0),
                    ("2026-01-01".to_owned(), 1, 1)
                ]
            );
        }

        #[test]
        fn never_more_unpaid_than_the_days_there_are() {
            assert_eq!(
                with_unpaid(&months(&[("2026-03-01", 2)]), &[(2026, 5)]),
                [("2026-03-01".to_owned(), 2, 2)]
            );
        }

        fn hol(days: &[&str]) -> Vec<String> {
            days.iter().map(|d| (*d).to_owned()).collect()
        }

        #[test]
        fn a_week_less_its_holiday() {
            // Mon 19 – Fri 23 Jan 2026, Mon 19 Jan a holiday (the E2 design's example)
            assert_eq!(
                working_days("2026-01-19", "2026-01-23", &hol(&["2026-01-19"])),
                Some(vec![("2026-01-01".to_owned(), 4)])
            );
        }

        #[test]
        fn across_the_new_year_each_month_keeps_its_days() {
            // Mon 29 Dec 2025 – Fri 2 Jan 2026, Thu 1 Jan a holiday
            assert_eq!(
                working_days("2025-12-29", "2026-01-02", &hol(&["2026-01-01"])),
                Some(vec![
                    ("2025-12-01".to_owned(), 3),
                    ("2026-01-01".to_owned(), 1)
                ])
            );
        }

        #[test]
        fn across_a_month_end_and_a_weekend() {
            // Fri 30 May – Tue 2 Jun 2025
            assert_eq!(
                working_days("2025-05-30", "2025-06-02", &[]),
                Some(vec![
                    ("2025-05-01".to_owned(), 1),
                    ("2025-06-01".to_owned(), 1)
                ])
            );
            // Sat 30 May – Tue 2 Jun 2026: May has no working day left in it
            assert_eq!(
                working_days("2026-05-30", "2026-06-02", &[]),
                Some(vec![("2026-06-01".to_owned(), 2)])
            );
        }

        #[test]
        fn a_weekend_alone_counts_nothing() {
            assert_eq!(working_days("2026-01-24", "2026-01-25", &[]), Some(vec![]));
        }

        #[test]
        fn a_leap_day_is_a_day() {
            // Thu 28 Feb – Mon 2 Mar 2028
            assert_eq!(
                working_days("2028-02-28", "2028-03-02", &[]),
                Some(vec![
                    ("2028-02-01".to_owned(), 2),
                    ("2028-03-01".to_owned(), 2)
                ])
            );
        }

        #[test]
        fn refuses_what_isnt_a_range_of_dates() {
            assert_eq!(working_days("2026-01-23", "2026-01-19", &[]), None);
            assert_eq!(working_days("2026-02-30", "2026-03-02", &[]), None);
            assert_eq!(working_days("someday", "2026-03-02", &[]), None);
        }
    }
}

/// E1's leave: this Leave year's Balances, and the Employee's pending and coming leave as
/// (id, Leave type, start, end, Working days, status), soonest first.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LeaveHome {
    pub year: i64,
    pub balances: Vec<Balance>,
    pub requests: Vec<(String, String, String, String, f64, String)>,
    pub date_format: String,
    pub number_format: String,
}

/// E2: the Leave types with this year's Balances, what the chosen dates come to (`plan`, or
/// `problem` when they can't be counted), who approves, and the month the calendar shows with
/// its Company holidays as (day, name) and the Employee's booked leave as (start, end).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Form {
    /// The Employee an HR admin records leave for (#156), "" when it's the signed-in one's own.
    pub who: String,
    /// Their name, when recording for them.
    pub name: Option<String>,
    pub types: Vec<Balance>,
    pub kind: String,
    pub plan: Option<Plan>,
    pub problem: Option<String>,
    pub approver: Option<String>,
    pub date_format: String,
    pub number_format: String,
    pub today: String,
    pub month: String,
    pub holidays: Vec<(String, String)>,
    pub booked: Vec<(String, String)>,
}

/// A sent request as E2's done state shows it: Leave type, start, end, Working days, approver
/// (None: HR), the Company's date and number format.
pub type SentRequest = (String, String, String, f64, Option<String>, String, String);

/// A day count in the Company's `number_format`, without a needless ".0": `1.5`, `1,5`.
pub fn days(n: f64, number_format: &str) -> String {
    // f64's Display drops a whole number's ".0" and never uses an exponent
    crate::format::number(&n.to_string(), number_format)
}

pub(crate) const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
pub(crate) const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[cfg(feature = "ssr")]
async fn own(c: &mut sqlx::PgConnection, user: &str) -> sqlx::Result<Option<String>> {
    use crate::authorize::{Action, Target, actor, authorize};
    let me = actor(c, user).await?;
    let target = Target::Employee {
        id: me.employee_id,
        manager_id: None,
    };
    Ok(authorize(&me, Action::RequestLeave, &target)
        .is_ok()
        .then(|| me.employee_id.to_string()))
}

/// "You have", or "Ruth Alvarez has" when HR records leave for `name`.
fn subject(name: Option<&str>) -> (String, &'static str) {
    match name {
        Some(n) => (n.to_owned(), "has"),
        None => ("You".to_owned(), "have"),
    }
}

#[cfg(feature = "ssr")]
const RECORD_ONLY: &str = "Only HR admins can record leave for someone else.";

/// The Employee E2 is for: the signed-in one, or `who` when an HR admin records for them (#156).
#[cfg(feature = "ssr")]
async fn whose(
    c: &mut sqlx::PgConnection,
    user: &str,
    who: &str,
) -> sqlx::Result<Result<String, String>> {
    if who.is_empty() {
        return Ok(own(c, user)
            .await?
            .ok_or_else(|| "Sign in to request leave.".to_owned()));
    }
    Ok(
        crate::may(c, user, who, crate::authorize::Action::RecordLeave)
            .await?
            .map(|()| who.to_owned())
            .map_err(|_| RECORD_ONLY.to_owned()),
    )
}

#[cfg(feature = "ssr")]
fn say(r: &store::Refusal, date_format: &str, number_format: &str, name: Option<&str>) -> String {
    use store::Refusal::*;
    let (you, have) = subject(name);
    match r {
        NoSuchType => "Choose a type of leave.".into(),
        BadDates => "Choose your first and last day.".into(),
        NoWorkingDays => {
            "These days are all weekends or holidays, so there's nothing to request.".into()
        }
        NoteTooLong => "Keep the note to 500 characters.".into(),
        AfterLastDay(day) => {
            let whose = name.map_or("Your".to_owned(), |n| format!("{n}'s"));
            let day = crate::format::date(day, date_format);
            format!("{whose} last day is {day}. Choose days up to then.")
        }
        Short {
            left,
            need,
            as_unpaid: true,
        } => format!(
            "{you} {have} {} days left, and this needs {need}. Send the extra days as unpaid, or choose fewer days.",
            days(*left, number_format)
        ),
        Short { left, need, .. } => format!(
            "{you} {have} {} days left, and this needs {need}. Choose fewer days.",
            days(*left, number_format)
        ),
        Overlap { start, end, .. } => format!(
            "{you} already {have} leave on {}. Change these dates so they don't overlap.",
            range(start, end, date_format)
        ),
        NotAllowed if name.is_some() => RECORD_ONLY.into(),
        NotAllowed => "Sign in to request leave.".into(),
    }
}

/// `19 Jan`, or `19 Jan – 23 Jan`, in the Company's format.
pub fn range(start: &str, end: &str, date_format: &str) -> String {
    let d = |iso: &str| crate::format::day_month(iso, date_format);
    if start == end {
        d(start)
    } else {
        format!("{} – {}", d(start), d(end))
    }
}

/// E1: the signed-in Employee's Balances this Leave year and their pending and coming leave.
#[server]
pub async fn my_leave() -> Result<LeaveHome, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        let Some(me) = own(c, &user).await? else {
            return Ok(None);
        };
        let (year, date_format, number_format): (i32, String, String) = sqlx::query_as(
            "select extract(year from now() at time zone time_zone)::int, date_format, number_format from company",
        )
        .fetch_one(&mut *c)
        .await?;
        let balances = store::balances(c, &me, year.into()).await?;
        let requests = sqlx::query_as(
            "select r.id::text, t.name, r.start_date::text, r.end_date::text, r.days::float8, r.status::text
             from leave_request r join leave_type t on t.id = r.leave_type_id join company co on co.id = r.company_id
             where r.employee_id = $1::uuid and r.status in ('pending', 'approved')
               and r.end_date >= (now() at time zone co.time_zone)::date
             order by r.start_date",
        )
        .bind(&me)
        .fetch_all(c)
        .await?;
        Ok(Some(LeaveHome { year: year.into(), balances, requests, date_format, number_format }))
    })
    .await
    .map_err(|e| crate::internal("my leave", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your leave."))
}

/// E2 for Leave type `kind` ("" for the first) from `from` to `to` (ISO, "" when not picked
/// yet), with the calendar on `month` (`YYYY-MM`; "" for the start's month, or this one).
/// `who` is the Employee an HR admin records leave for (#156), "" for one's own.
#[server]
pub async fn leave_form(
    #[server(default)] kind: String,
    #[server(default)] from: String,
    #[server(default)] to: String,
    #[server(default)] month: String,
    #[server(default)] who: String,
) -> Result<Form, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        let me = match whose(c, &user, &who).await? {
            Ok(me) => me,
            Err(m) => return Ok(Err(m)),
        };
        let (today, date_format, number_format, approver, name): (String, String, String, Option<String>, String) = sqlx::query_as(
            "select (now() at time zone co.time_zone)::date::text, co.date_format, co.number_format,
                    (select m.first_name || ' ' || m.last_name from employee m where m.id = e.manager_id),
                    e.first_name || ' ' || e.last_name
             from employee e join company co on co.id = e.company_id where e.id = $1::uuid",
        )
        .bind(&me)
        .fetch_one(&mut *c)
        .await?;
        let name = (!who.is_empty()).then_some(name);
        let year: i64 = today[..4].parse().unwrap_or_default();
        let types = store::balances(c, &me, year).await?;
        let kind = if types.iter().any(|t| t.type_id == kind) {
            kind
        } else {
            types.first().map(|t| t.type_id.clone()).unwrap_or_default()
        };
        let (plan, problem) = if from.is_empty() || to.is_empty() {
            (None, None)
        } else {
            match store::plan(c, &me, &kind, &from, &to, None).await? {
                Ok(p) => (Some(p), None),
                Err(r) => (None, Some(say(&r, &date_format, &number_format, name.as_deref()))),
            }
        };
        let shown = [format!("{month}-01"), from.clone(), today.clone()]
            .into_iter()
            .find(|d| count::day_number(d).is_some())
            .unwrap_or_else(|| today.clone());
        let month = format!("{}-01", &shown[..7]);
        let holidays = sqlx::query_as(
            "select day::text, name from holiday
             where day >= $1::date and day < $1::date + interval '1 month' order by day",
        )
        .bind(&month)
        .fetch_all(&mut *c)
        .await?;
        let booked = sqlx::query_as(
            "select start_date::text, end_date::text from leave_request
             where employee_id = $1::uuid and status in ('pending', 'approved')
               and daterange(start_date, end_date, '[]') && daterange($2::date, ($2::date + interval '1 month')::date)",
        )
        .bind(&me)
        .bind(&month)
        .fetch_all(c)
        .await?;
        Ok(Ok(Form { who, name, types, kind, plan, problem, approver, date_format, number_format, today, month, holidays, booked }))
    })
    .await
    .map_err(|e| crate::internal("leave form", e))?;
    r.unwrap_or_else(|| Err("Sign in to request leave.".into()))
        .map_err(ServerFnError::new)
}

/// Sends the signed-in Employee's leave request (#152), then shows it sent. `as_unpaid` is
/// "on" when they chose to send days beyond their Balance as Unpaid days. With `who`, an HR
/// admin records it, approved, for that Employee (#156), and S9 shows it.
#[server]
pub async fn send_leave(
    kind: String,
    from: String,
    to: String,
    #[server(default)] note: String,
    #[server(default)] as_unpaid: String,
    #[server(default)] who: String,
) -> Result<(), ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        let (note, as_unpaid) = (note.trim(), as_unpaid == "on");
        let sent = if who.is_empty() {
            store::request(c, &user, &kind, &from, &to, note, as_unpaid).await?
        } else {
            store::record(c, &user, &who, &kind, &from, &to, note, as_unpaid).await?
        };
        match sent {
            Ok(s) => Ok(Ok(s.id)),
            Err(r) => {
                let (f, nf, name): (String, String, Option<String>) = sqlx::query_as(
                    "select date_format, number_format, (select first_name || ' ' || last_name from employee where id::text = $1)
                     from company",
                )
                .bind(&who)
                .fetch_one(c)
                .await?;
                Ok(Err(say(&r, &f, &nf, name.as_deref().filter(|_| !who.is_empty()))))
            }
        }
    })
    .await
    .map_err(|e| crate::internal("send leave", e))?;
    match r {
        Some(Ok(_)) if !who.is_empty() => {
            leptos_axum::redirect(&format!("/people/{who}?saved=leave#leave"));
            Ok(())
        }
        Some(Ok(id)) => {
            leptos_axum::redirect(&format!("/leave/request?sent={id}"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new("Sign in to request leave.")),
    }
}

/// E2's done state for the signed-in Employee's own request `id`.
#[server]
pub async fn sent_leave(id: String) -> Result<SentRequest, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        let Some(me) = own(c, &user).await? else {
            return Ok(None);
        };
        sqlx::query_as(
            "select t.name, r.start_date::text, r.end_date::text, r.days::float8,
                    (select m.first_name || ' ' || m.last_name from employee m where m.id = r.approver_id),
                    co.date_format, co.number_format
             from leave_request r join leave_type t on t.id = r.leave_type_id join company co on co.id = r.company_id
             where r.id::text = $1 and r.employee_id = $2::uuid",
        )
        .bind(&id)
        .bind(&me)
        .fetch_optional(c)
        .await
    })
    .await
    .map_err(|e| crate::internal("sent leave", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("We couldn't find that request."))
}

fn link(f: &Form, kind: &str, from: &str, to: &str, month: &str) -> String {
    let who = if f.who.is_empty() {
        String::new()
    } else {
        format!("&for={}", f.who)
    };
    format!(
        "/leave/request?kind={kind}&from={from}&to={to}&m={}{who}",
        &month[..7.min(month.len())]
    )
}

/// The month to pick days on: each day a link, so it works without JavaScript. The first tap
/// picks one day; a second extends it to a range; the next tap starts again.
fn calendar(f: &Form, from: &str, to: &str) -> impl IntoView + use<> {
    let first = count::day_number(&f.month).unwrap_or_default();
    let (y, m, _) = count::civil(first);
    let len = count::month_length(y, m);
    let prev = count::civil(first - 1);
    let prev = format!("{:04}-{:02}-01", prev.0, prev.1);
    let next = count::civil(first + len);
    let next = format!("{:04}-{:02}-01", next.0, next.1);
    let title = format!("{} {y}", MONTH_NAMES[(m - 1) as usize]);
    let lead = count::weekday(first);
    let cells = (1..=len)
        .map(|d| {
            let iso = format!("{y:04}-{m:02}-{d:02}");
            let n = first + d - 1;
            let weekend = count::weekday(n) >= 5;
            let holiday = f.holidays.iter().find(|h| h.0 == iso).map(|h| h.1.clone());
            let booked = f.booked.iter().any(|(s, e)| *s <= iso && iso <= *e);
            let picked = !from.is_empty() && from <= iso.as_str() && iso.as_str() <= to;
            let (nf, nt) = if from.is_empty() || from != to {
                (iso.clone(), iso.clone())
            } else if iso.as_str() < from {
                (iso.clone(), from.to_owned())
            } else {
                (from.to_owned(), iso.clone())
            };
            let mut class = vec![];
            if weekend {
                class.push("we")
            }
            if holiday.is_some() {
                class.push("hol")
            }
            if booked {
                class.push("bk")
            }
            if picked && booked {
                class.push("clash")
            } else if picked && (iso == from || iso == to) {
                class.push("end")
            } else if picked {
                class.push("in")
            }
            let mut label = format!("{d} {}", MONTH_NAMES[(m - 1) as usize]);
            if let Some(h) = &holiday {
                label.push_str(&format!(", holiday, {h}"))
            }
            if booked {
                label.push_str(if f.name.is_some() {
                    ", leave already booked"
                } else {
                    ", you have leave booked"
                })
            }
            if picked {
                label.push_str(", chosen")
            }
            view! {
                <a class=class.join(" ") href=link(f, &f.kind, &nf, &nt, &f.month) aria-label=label
                    aria-current=picked.then_some("true")>{d}</a>
            }
        })
        .collect_view();
    view! {
        <div class="mon">
            <div class="mh">
                <a href=link(f, &f.kind, from, to, &prev) aria-label="Previous month">"‹"</a>
                <b>{title}</b>
                <a href=link(f, &f.kind, from, to, &next) aria-label="Next month">"›"</a>
            </div>
            <div class="g">
                {WEEKDAYS.map(|w| view! { <span class="w" aria-hidden="true">{&w[..2]}</span> }).collect_view()}
                {(0..lead).map(|_| view! { <span></span> }).collect_view()}
                {cells}
            </div>
            <div class="key" aria-hidden="true">
                <span><i class="mine"></i>"Your request"</span><span><s>"19"</s>" Holiday"</span><span>"• Already booked"</span>
            </div>
        </div>
    }
}

/// E2's summary of what the chosen dates come to.
fn summary(f: &Form, p: &Plan) -> impl IntoView + use<> {
    let fmt = &f.date_format;
    let days = |n: f64| days(n, &f.number_format);
    let mut notes: Vec<String> = p
        .holidays
        .iter()
        .map(|(d, name)| {
            let wd = count::day_number(d).map_or("", |n| WEEKDAYS[count::weekday(n) as usize]);
            format!(
                "{wd} {} is a company holiday, {name}",
                crate::format::day_month(d, fmt)
            )
        })
        .collect();
    if p.weekend {
        notes.push("Weekends aren't counted".into());
    }
    let name = p.kind.name.clone();
    let rows = if p.kind.allowance.is_none() {
        let text = if p.kind.paid {
            "Not taken from a balance".to_owned()
        } else {
            format!("All {} days unpaid", p.counted)
        };
        vec![view! { <div class="row bal"><span>{format!("{name} leave")}</span><b>{text}</b></div> }.into_any()]
    } else {
        p.years
            .iter()
            .map(|(y, left, need)| {
                let before = left.unwrap_or_default();
                let after = before - f64::from(*need);
                let label = if p.years.len() > 1 { format!("{name} balance, {y}") } else { format!("{name} balance") };
                let after = if after < 0.0 {
                    view! { <span class="neg">{format!("short by {}", days(-after))}</span> }.into_any()
                } else {
                    view! { <span>{days(after)}</span> }.into_any()
                };
                view! {
                    <div class="row bal"><span>{label}</span>
                        <b>{days(before)}" "<span class="ar" aria-label="becomes">"→"</span>" "{after}</b>
                    </div>
                }
                .into_any()
            })
            .collect()
    };
    let of = (p.kind.allowance.is_some() && p.years.len() == 1).then(|| {
        let k = &p.kind;
        let mut parts = vec![days(k.allowance.unwrap_or_default())];
        if k.carried_over != 0.0 { parts.push(format!("{} carried over", days(k.carried_over))) }
        if k.adjustment != 0.0 { parts.push(format!("{} adjusted", days(k.adjustment))) }
        if k.approved != 0.0 { parts.push(format!("{} taken", days(-k.approved))) }
        if k.pending != 0.0 { parts.push(format!("{} pending", days(-k.pending))) }
        let year = p.years[0].0;
        view! { <p class="of">{if parts.len() > 1 { format!("for {year} ({})", parts.join(" + ").replace("+ -", "− ")) } else { format!("for {year}") }}</p> }
    });
    view! {
        <div class="sum">
            <div class="row"><span>"Days counted"</span><b>{format!("{} working day{}", p.counted, if p.counted == 1 { "" } else { "s" })}</b></div>
            {(!notes.is_empty()).then(|| view! { <ul>{notes.into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul> })}
            {rows}
            {of}
        </div>
    }
}

/// E2 Request leave (#152, `designs/final/e2-request-leave.html`): pick a Leave type and days
/// on a month, see what they come to, and send it. Complete without JavaScript.
#[component]
pub fn RequestLeave() -> impl IntoView {
    let q = use_query_map();
    let get = move |k: &str| q.read().get(k).unwrap_or_default();
    let form = Resource::new(
        move || (get("kind"), get("from"), get("to"), get("m"), get("for")),
        |(k, f, t, m, w)| leave_form(k, f, t, m, w),
    );
    let sent = Resource::new(
        move || get("sent"),
        |id| async move {
            if id.is_empty() {
                Ok(None)
            } else {
                sent_leave(id).await.map(Some)
            }
        },
    );
    let send = ServerAction::<SendLeave>::new();
    view! {
        <Title text="Request leave — HRMS"/>
        <Suspense fallback=crate::phone::skeleton>
            {move || Suspend::new(async move {
                match (sent.await, form.await) {
                    (Ok(Some((kind, start, end, n, approver, fmt, nf))), _) => {
                        let to = approver.clone().unwrap_or_else(|| "HR".into());
                        view! {
                            <main class="phone">
                                <div class="sent" role="status">
                                    <span class="okc" aria-hidden="true">"✓"</span>
                                    <h1>{format!("Sent to {to}")}</h1>
                                    <p>{format!("{kind} leave, {}, {} working day{}. You'll get a notification when {} decide{}. Until then it's marked Pending.",
                                        range(&start, &end, &fmt), days(n, &nf), if n == 1.0 { "" } else { "s" },
                                        if approver.is_some() { "they" } else { "HR" }, if approver.is_some() { "" } else { "s" })}</p>
                                    <a class="pbtn pri" href="/">"Back to home"</a>
                                </div>
                            </main>
                        }.into_any()
                    }
                    (_, Ok(f)) => {
                        let (from, to) = (get("from"), get("to"));
                        let note = q.read().get("note").unwrap_or_default();
                        let p = f.plan.clone();
                        // shortcut: HR's Record leave reuses E2's phone layout; no desktop design yet, give it one if HR finds it cramped
                        let recording = f.name.is_some();
                        let (you, have) = subject(f.name.as_deref());
                        let your = if recording { "their" } else { "your" };
                        let can_send = p.as_ref().is_some_and(|p| p.counted > 0 && p.overlap.is_none() && p.short == 0);
                        let message = match (&p, &f.problem) {
                            (_, Some(m)) => Some(view! { <div class="pmsg bad" role="alert"><b>{m.clone()}</b></div> }.into_any()),
                            (Some(p), _) if p.counted == 0 => Some(view! {
                                <div class="pmsg warn" role="alert"><b>"Nothing to request"</b><p>"These days are all weekends or holidays."</p></div>
                            }.into_any()),
                            (Some(p), _) if p.overlap.is_some() => {
                                let (id, s, e) = p.overlap.clone().unwrap_or_default();
                                let r = range(&s, &e, &f.date_format);
                                Some(view! {
                                    <div class="pmsg bad" role="alert">
                                        <b>{format!("{you} already {have} leave on {r}")}</b>
                                        <p>"Change these dates so they don't overlap."</p>
                                        <a class="pbtn" href=if recording { format!("/leave/requests/{id}") } else { format!("/#leave-{id}") }>{format!("Open {r}")}</a>
                                    </div>
                                }.into_any())
                            }
                            (Some(p), _) if p.short > 0 => {
                                let left: f64 = p.years.iter().filter_map(|y| y.1).map(|l| l.max(0.0)).sum();
                                let head = format!("{you} {have} {} {} days left, and this needs {}", days(left, &f.number_format), p.kind.name.to_lowercase(), p.counted);
                                let who = f.approver.clone().unwrap_or_else(|| "HR".into());
                                let (verb, decides) = if recording { ("record", "It's approved".to_owned()) } else { ("send", format!("{who} decides")) };
                                let button = format!("{} {} days as unpaid", if recording { "Record" } else { "Send" }, p.short);
                                Some(if p.kind.overflow_as_unpaid {
                                    view! {
                                        <div class="pmsg warn" role="alert">
                                            <b>{head}</b>
                                            <p>{format!("Choose fewer days, or {verb} the {} extra days as unpaid leave. {decides} either way.", p.short)}</p>
                                            <button type="submit" name="as_unpaid" value="on" class="pbtn">{button}</button>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="pmsg bad" role="alert">
                                            <b>{head}</b>
                                            <p>{format!("Choose fewer days. {} leave can't go beyond {your} balance.", p.kind.name)}</p>
                                        </div>
                                    }.into_any()
                                })
                            }
                            _ => None,
                        };
                        let sum = match &p {
                            Some(p) => summary(&f, p).into_any(),
                            None => view! { <p class="text-sm text-ink-3">{format!("Tap {your} first and last day to see how many working days they come to.")}</p> }.into_any(),
                        };
                        let send_label = if recording { "Record leave" } else { "Send request" };
                        let label = if can_send { format!("{send_label} · {}", range(&from, &to, &f.date_format)) } else { send_label.into() };
                        let who = match (&f.name, &f.approver) {
                            (Some(n), _) => format!("Approved as you record it, and taken from {n}'s balance"),
                            (None, Some(m)) => format!("{m}, your manager, approves this"),
                            (None, None) => "HR approves this, as you have no manager on record".into(),
                        };
                        let (back, back_label, title) = match &f.name {
                            Some(n) => (format!("/people/{}#leave", f.who), format!("Back to {n}"), format!("Record leave for {n}")),
                            None => ("/".to_owned(), "Back to home".to_owned(), "Request leave".to_owned()),
                        };
                        let note_label = if recording { "Note (optional)" } else { "Note for your approver (optional)" };
                        let who_id = f.who.clone();
                        let types = f.types.iter().map(|t| {
                            let current = t.type_id == f.kind;
                            view! {
                                <a href=link(&f, &t.type_id, &from, &to, &f.month) aria-current=current.then_some("true")>{t.name.clone()}</a>
                            }
                        }).collect_view();
                        let cal = calendar(&f, &from, &to);
                        let kind = f.kind.clone();
                        view! {
                            <main class="phone">
                                <div class="ehead"><a href=back aria-label=back_label>"‹"</a><h1>{title}</h1></div>
                                <section class="psec" aria-labelledby="type-h">
                                    <h2 id="type-h">"Type of leave"</h2>
                                    <nav class="types-row" aria-labelledby="type-h">{types}</nav>
                                </section>
                                <section class="psec" aria-labelledby="days-h">
                                    <h2 id="days-h">{format!("Tap {your} first and last day")}</h2>
                                    {cal}
                                </section>
                                <ActionForm action=send attr:class="grid">
                                    <input type="hidden" name="kind" value=kind/>
                                    <input type="hidden" name="from" value=from.clone()/>
                                    <input type="hidden" name="to" value=to.clone()/>
                                    <input type="hidden" name="who" value=who_id/>
                                    <section class="psec grid gap-3">
                                        <Alert message=Signal::derive(move || failure(send.value().get()))/>
                                        {message}
                                        {sum}
                                        <label class="fld">{note_label}
                                            <textarea name="note" rows="2" maxlength="500">{note}</textarea>
                                        </label>
                                    </section>
                                    <div class="psec send">
                                        <button type="submit" class="pbtn pri" disabled=!can_send>{label}</button>
                                        <p class="who">{who}</p>
                                    </div>
                                </ActionForm>
                            </main>
                        }.into_any()
                    }
                    (_, Err(e)) => {
                        let m = failure(Some(Err::<(), _>(e))).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Failed message=m retry=move |_| form.refetch() page=true/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// S9's Leave (#156): an Employee's Balances this Leave year and their pending and coming
/// leave, as E1 has them, and whether the viewer may record leave for them.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LeaveOnProfile {
    pub home: LeaveHome,
    pub record: bool,
    /// The viewer may edit Balances (`EditBalance`, #157).
    pub edit: bool,
    /// This Leave year is the Employee's first, so its Allowance may be edited.
    pub first_year: bool,
}

/// S9's Leave section (#156): read-only for a Manager; HR also gets Record leave and, at
/// `?edit=leave`, a form per tracked Balance (#157).
#[component]
pub fn LeaveSection(id: String, leave: LeaveOnProfile) -> impl IntoView {
    let q = use_query_map();
    let saved = q.read_untracked().get("saved");
    let LeaveOnProfile {
        home: l,
        record,
        edit,
        first_year,
    } = leave;
    let editing = edit && q.read_untracked().get("edit").as_deref() == Some("leave");
    let note = match saved.as_deref() {
        Some("leave") => Some("Leave recorded"),
        Some("balance") => Some("Balance saved"),
        _ => None,
    };
    let forms = editing.then(|| {
        let year = l.year;
        l.balances.iter().filter(|b| b.allowance.is_some()).map(|b| view! {
            <BalanceForms id=id.clone() kind=b.type_id.clone() name=b.name.clone() year first_year
                // shortcut: settings::days reads only a "." decimal mark, so the input keeps it; parse the Company's mark if HR types "12,5"
                allowance=days(b.allowance.unwrap_or_default(), "1,234.56")/>
        }).collect_view()
    });
    let fmt = l.date_format.clone();
    let days = |n: f64| days(n, &l.number_format);
    let balances = l.balances.iter().map(|b| {
        let value = match b.allowance {
            Some(a) => format!("{} of {} days left", days(b.left().unwrap_or_default()), days(a + b.carried_over + b.adjustment)),
            None => format!("{} days taken", days(b.approved)),
        };
        view! { <div><dt class="text-sm text-ink-2">{b.name.clone()}</dt><dd class="text-ink">{value}</dd></div> }
    }).collect_view();
    let requests = if l.requests.is_empty() {
        view! { <p class="mt-4 text-sm text-ink-3">"No pending or coming leave."</p> }.into_any()
    } else {
        view! {
            <ul class="mt-4 grid gap-2">
                {l.requests.iter().map(|(rid, kind, s, e, n, status)| {
                    let pending = status == "pending";
                    view! {
                        <li class="flex flex-wrap items-center gap-x-3 gap-y-1">
                            <a class="font-medium text-ink underline" href=format!("/leave/requests/{rid}")>{range(s, e, &fmt)}</a>
                            <span class="text-sm text-ink-2">{format!("{kind} · {} working day{}", days(*n), if *n == 1.0 { "" } else { "s" })}</span>
                            <span class=if pending { "chip pending" } else { "chip ok" }>{if pending { "Pending" } else { "Approved" }}</span>
                        </li>
                    }
                }).collect_view()}
            </ul>
        }.into_any()
    };
    view! {
        <section id="leave" class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="leave-h">
            <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
                <h2 id="leave-h" class="text-lg font-semibold text-ink">"Leave"</h2>
                <span class="text-sm text-ink-2">{l.year}</span>
                {note.map(|n| view! { <span class="text-sm text-ok" role="status">{n}</span> })}
                <div class="ml-auto flex flex-wrap gap-2">
                    {(edit && !editing).then(|| view! {
                        <a class="btn" href=format!("/people/{id}?edit=leave#leave")>"Edit balances"</a>
                    })}
                    {record.then(|| view! {
                        <a class="btn" href=format!("/leave/request?for={id}")>"Record leave"</a>
                    })}
                </div>
            </div>
            <dl class="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2">{balances}</dl>
            {forms.map(|f| view! {
                <div class="mt-5 grid gap-4">
                    {f}
                    <a class="btn justify-self-end" href=format!("/people/{id}#leave")>"Done"</a>
                </div>
            })}
            {requests}
        </section>
    }
}

/// S9 (#157): one tracked Leave type's first-year Allowance (in the first Leave year only) and
/// an Adjustment with its reason, each its own form so either saves alone.
#[component]
fn BalanceForms(
    id: String,
    kind: String,
    name: String,
    year: i64,
    first_year: bool,
    allowance: String,
) -> impl IntoView {
    let set = ServerAction::<SaveAllowance>::new();
    let add = ServerAction::<AdjustBalance>::new();
    let set_alert = Signal::derive(move || failure(set.value().get()));
    let add_alert = Signal::derive(move || failure(add.value().get()));
    let none = || Signal::stored(false);
    let allowance_form = first_year.then({
        let (id, kind, label) = (id.clone(), kind.clone(), format!("{name} allowance"));
        move || view! {
                <ActionForm action=set attr:novalidate=true attr:aria-label=label
                    attr:class="grid gap-3">
                    <input type="hidden" name="id" value=id/>
                    <input type="hidden" name="kind" value=kind/>
                    <Alert message=set_alert/>
                    <div class="flex flex-wrap items-end gap-3">
                        <crate::Checked label="Allowance this first Leave year, in days" name="days" value=allowance
                            hint="Their first year only; later years use the Leave type's." bad=none() error=|| ""/>
                        <button type="submit" class="btn" disabled=move || set.pending().get()>"Save allowance"</button>
                    </div>
                </ActionForm>
    }});
    view! {
        <fieldset class="grid gap-4 rounded-md border border-line px-4 py-4">
            <legend class="px-1 font-semibold text-ink">{name.clone()}</legend>
            {allowance_form}
            <ActionForm action=add attr:novalidate=true attr:aria-label=format!("{name} adjustment")
                attr:class="grid gap-3">
                <input type="hidden" name="id" value=id/>
                <input type="hidden" name="kind" value=kind/>
                <input type="hidden" name="year" value=year/>
                <Alert message=add_alert/>
                <div class="grid gap-3 sm:grid-cols-[10rem_1fr]">
                    <crate::Checked label="Adjustment, in days" name="by" placeholder="2 or -1.5" bad=none() error=|| ""/>
                    <crate::Checked label="Reason" name="reason" hint="Shown in field history." bad=none() error=|| ""/>
                </div>
                <button type="submit" class="btn justify-self-start" disabled=move || add.pending().get()>"Add adjustment"</button>
            </ActionForm>
        </fieldset>
    }
}

/// Back on S9 with "Balance saved", or the reason it wasn't.
#[cfg(feature = "ssr")]
fn balance_saved(id: &str, r: Option<Result<(), String>>) -> Result<(), ServerFnError> {
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("/people/{id}?saved=balance#leave"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new("Sign in to edit balances.")),
    }
}

/// S9 (#157): Employee `id`'s first-year Allowance of Leave type `kind`.
#[server]
pub async fn save_allowance(id: String, kind: String, days: String) -> Result<(), ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        store::first_year_allowance(c, &user, &id, &kind, &days).await
    })
    .await
    .map_err(|e| crate::internal("save allowance", e))?;
    balance_saved(&id, r)
}

/// S9 (#157): an Adjustment of `by` days, with `reason`, to Employee `id`'s Balance of
/// Leave type `kind` in Leave `year`.
#[server]
pub async fn adjust_balance(
    id: String,
    kind: String,
    year: i64,
    by: String,
    reason: String,
) -> Result<(), ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        store::adjust(c, &user, &id, &kind, year, &by, &reason).await
    })
    .await
    .map_err(|e| crate::internal("adjust balance", e))?;
    balance_saved(&id, r)
}

/// E1's leave: this year's Balances, Request leave, and pending and coming leave.
pub fn on_home(l: LeaveHome) -> impl IntoView {
    let fmt = l.date_format.clone();
    let days = |n: f64| days(n, &l.number_format);
    let boxes = l
        .balances
        .iter()
        .take(2)
        .map(|b| {
            let (label, value) = match b.left() {
                Some(left) => (format!("{} left", b.name), days(left)),
                None => (format!("{} taken", b.name), days(b.approved)),
            };
            view! { <div class="b"><span>{label}</span><b>{value}</b></div> }
        })
        .collect_view();
    let requests = (!l.requests.is_empty()).then(|| view! {
        <section class="psec" aria-labelledby="your-leave-h">
            <h2 id="your-leave-h">"Your leave"</h2>
            <div class="pcard">
                {l.requests.iter().map(|(id, kind, s, e, n, status)| {
                    let pending = status == "pending";
                    view! {
                        <a class="prow" id=format!("leave-{id}") href=format!("/leave/requests/{id}")>
                            <span><b>{range(s, e, &fmt)}</b><small>{format!("{kind} · {} working day{}", days(*n), if *n == 1.0 { "" } else { "s" })}</small></span>
                            <span class="end"><span class=if pending { "chip pending" } else { "chip ok" }>{if pending { "Pending" } else { "Approved" }}</span></span>
                        </a>
                    }
                }).collect_view()}
            </div>
        </section>
    });
    view! {
        <section class="psec" aria-label=format!("Leave in {}", l.year)>
            <div class="strip">{boxes}<a class="pbtn pri" href="/leave/request">"Request leave"</a></div>
        </section>
        {requests}
    }
}

#[cfg(feature = "ssr")]
pub mod store {
    use super::{Balance, LeaveHome, LeaveOnProfile, Plan, count};
    use crate::authorize::{Action, Target, actor, authorize};
    use sqlx::PgConnection;

    /// Why a leave request can't be sent as it is.
    #[derive(Debug, PartialEq)]
    pub enum Refusal {
        NoSuchType,
        BadDates,
        NoWorkingDays,
        NoteTooLong,
        /// They are leaving, and this ISO day is their last (#203).
        AfterLastDay(String),
        /// `left` days available for `need`; `as_unpaid` when the rest may go as Unpaid days.
        Short {
            left: f64,
            need: u32,
            as_unpaid: bool,
        },
        Overlap {
            id: String,
            start: String,
            end: String,
        },
        NotAllowed,
    }

    /// A request sent: its id, and its approver's name (None: HR).
    #[derive(Debug)]
    pub struct Sent {
        pub id: String,
        pub approver: Option<String>,
    }

    /// Employee `employee`'s Balance for each active Leave type in Leave `year`, by name. A year
    /// with no Allowance row yet starts from the Leave type's yearly allowance.
    pub async fn balances(
        c: &mut PgConnection,
        employee: &str,
        year: i64,
    ) -> sqlx::Result<Vec<Balance>> {
        let all = balances_of(c, &[(employee, year)]).await?;
        Ok(all.into_iter().map(|(.., b)| b).collect())
    }

    /// The same for several (Employee, Leave year) pairs in one query, each Balance with its pair.
    pub(crate) async fn balances_of(
        c: &mut PgConnection,
        whose: &[(&str, i64)],
    ) -> sqlx::Result<Vec<(String, i64, Balance)>> {
        type Row = (
            String,
            i32,
            String,
            String,
            bool,
            bool,
            Option<f64>,
            f64,
            f64,
            f64,
            f64,
        );
        let (employees, years): (Vec<&str>, Vec<i32>) =
            whose.iter().map(|(e, y)| (*e, *y as i32)).unzip();
        let rows: Vec<Row> = sqlx::query_as(
            "select w.employee::text, w.year, t.id::text, t.name, t.paid, t.overflow_as_unpaid,
                    case when t.yearly_allowance is not null
                         then coalesce(a.allowance, t.yearly_allowance)::float8 end,
                    coalesce(a.carried_over, 0)::float8, coalesce(a.adjustment, 0)::float8,
                    coalesce(sum(d.days) filter (where r.status = 'approved'), 0)::float8,
                    coalesce(sum(d.days) filter (where r.status = 'pending'), 0)::float8
             -- distinct: a pair asked for twice would count its days twice
             from (select distinct * from unnest($1::text[]::uuid[], $2::int[]) u (employee, year)) w
             cross join leave_type t
             left join leave_allowance a on a.leave_type_id = t.id and a.employee_id = w.employee and a.year = w.year
             left join leave_request r on r.leave_type_id = t.id and r.employee_id = w.employee
             left join leave_request_month m on m.request_id = r.id and extract(year from m.month) = w.year
             -- Unpaid days don't come off a Balance; an Untracked leave type counts every day
             left join lateral (select case when t.yearly_allowance is null then m.days
                                            else m.days - m.unpaid_days end as days) d on true
             where t.archived_at is null
             group by w.employee, w.year, t.id, a.allowance, a.carried_over, a.adjustment
             order by t.name",
        )
        .bind(employees)
        .bind(years)
        .fetch_all(c)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    employee,
                    year,
                    type_id,
                    name,
                    paid,
                    overflow_as_unpaid,
                    allowance,
                    carried_over,
                    adjustment,
                    approved,
                    pending,
                )| {
                    let b = Balance {
                        type_id,
                        name,
                        paid,
                        overflow_as_unpaid,
                        allowance,
                        carried_over,
                        adjustment,
                        approved,
                        pending,
                    };
                    (employee, year.into(), b)
                },
            )
            .collect())
    }

    /// S9's Leave for Employee `id`: this Leave year's Balances and their pending and coming
    /// leave; `record` when the viewer may record leave for them.
    pub async fn on_profile(
        c: &mut PgConnection,
        id: &str,
        record: bool,
        edit: bool,
    ) -> sqlx::Result<LeaveOnProfile> {
        // shortcut: S9 shows this Leave year only, so someone starting in a later year gets their
        // first-year Allowance edited once that year comes; add a year picker if HR asks sooner.
        let (year, date_format, number_format, first_year): (i32, String, String, bool) = sqlx::query_as(
            "select extract(year from now() at time zone co.time_zone)::int, co.date_format, co.number_format,
                    extract(year from e.start_date) = extract(year from now() at time zone co.time_zone)
             from company co join employee e on e.company_id = co.id where e.id::text = $1",
        )
        .bind(id)
        .fetch_one(&mut *c)
        .await?;
        let balances = balances(c, id, year.into()).await?;
        let requests = sqlx::query_as(
            "select r.id::text, t.name, r.start_date::text, r.end_date::text, r.days::float8, r.status::text
             from leave_request r join leave_type t on t.id = r.leave_type_id join company co on co.id = r.company_id
             where r.employee_id = $1::uuid and r.status in ('pending', 'approved')
               and r.end_date >= (now() at time zone co.time_zone)::date
             order by r.start_date",
        )
        .bind(id)
        .fetch_all(c)
        .await?;
        let home = LeaveHome {
            year: year.into(),
            balances,
            requests,
            date_format,
            number_format,
        };
        Ok(LeaveOnProfile {
            home,
            record,
            edit,
            first_year,
        })
    }

    /// What Employee `employee` asking for Leave type `kind` from `start` to `end` comes to.
    /// `except` is a request being re-dated (#154), which doesn't overlap itself.
    pub async fn plan(
        c: &mut PgConnection,
        employee: &str,
        kind: &str,
        start: &str,
        end: &str,
        except: Option<&str>,
    ) -> sqlx::Result<Result<Plan, Refusal>> {
        let (Some(from), Some(to)) = (count::day_number(start), count::day_number(end)) else {
            return Ok(Err(Refusal::BadDates));
        };
        let holidays: Vec<(String, String)> = sqlx::query_as(
            "select day::text, name from holiday where day between $1::date and $2::date order by day",
        )
        .bind(start)
        .bind(end)
        .fetch_all(&mut *c)
        .await?;
        let days: Vec<String> = holidays.iter().map(|h| h.0.clone()).collect();
        let Some(months) = count::working_days(start, end, &days) else {
            return Ok(Err(Refusal::BadDates));
        };
        let last_day: Option<String> = sqlx::query_scalar(
            "select end_date::text from employee where id = $1::uuid and end_date < $2::date",
        )
        .bind(employee)
        .bind(end)
        .fetch_optional(&mut *c)
        .await?;
        if let Some(day) = last_day {
            return Ok(Err(Refusal::AfterLastDay(day)));
        }
        let mut years: Vec<(i64, Option<f64>, u32)> = Vec::new();
        let mut kind_now = None;
        for (m, d) in &months {
            let y: i64 = m[..4].parse().unwrap_or_default();
            match years.last_mut() {
                Some((last, _, n)) if *last == y => *n += d,
                _ => {
                    let Some(b) = balances(c, employee, y)
                        .await?
                        .into_iter()
                        .find(|b| b.type_id == kind)
                    else {
                        return Ok(Err(Refusal::NoSuchType));
                    };
                    // what's pending is spoken for, so it can't be asked for twice
                    years.push((y, b.left().map(|l| l - b.pending), *d));
                    kind_now.get_or_insert(b);
                }
            }
        }
        let kind_now = match kind_now {
            Some(b) => b,
            None => {
                let y = count::civil(from).0;
                let Some(b) = balances(c, employee, y)
                    .await?
                    .into_iter()
                    .find(|b| b.type_id == kind)
                else {
                    return Ok(Err(Refusal::NoSuchType));
                };
                b
            }
        };
        let shorts: Vec<(i64, u32)> = years
            .iter()
            .map(|(y, left, need)| {
                let short = left.map_or(0.0, |l| (f64::from(*need) - l.max(0.0)).max(0.0).ceil());
                (*y, short as u32)
            })
            .collect();
        let short = shorts.iter().map(|s| s.1).sum();
        let months = if kind_now.allowance.is_none() && !kind_now.paid {
            months.iter().map(|(m, d)| (m.clone(), *d, *d)).collect()
        } else if kind_now.overflow_as_unpaid {
            count::with_unpaid(&months, &shorts)
        } else {
            count::with_unpaid(&months, &[])
        };
        let overlap: Option<(String, String, String)> = sqlx::query_as(
            "select id::text, start_date::text, end_date::text from leave_request
             where employee_id = $1::uuid and status in ('pending', 'approved')
               and daterange(start_date, end_date, '[]') && daterange($2::date, $3::date, '[]')
               and id::text is distinct from $4
             order by start_date limit 1",
        )
        .bind(employee)
        .bind(start)
        .bind(end)
        .bind(except)
        .fetch_optional(&mut *c)
        .await?;
        Ok(Ok(Plan {
            counted: months.iter().map(|m| m.1).sum(),
            unpaid: months.iter().map(|m| m.2).sum(),
            months,
            years,
            short,
            holidays,
            weekend: (from..=to).any(|n| count::weekday(n) >= 5),
            overlap,
            kind: kind_now,
        }))
    }

    /// The signed-in `user` asks for Leave type `kind` from `start` to `end` (`RequestLeave`).
    /// It goes to their Manager on record, or to HR without one. Days beyond the Balance go as
    /// Unpaid days only when `as_unpaid` and the Leave type allows it. Writes the request, its
    /// months, any missing Allowance rows and its Field history in the caller's transaction.
    pub async fn request(
        c: &mut PgConnection,
        user: &str,
        kind: &str,
        start: &str,
        end: &str,
        note: &str,
        as_unpaid: bool,
    ) -> sqlx::Result<Result<Sent, Refusal>> {
        let me = actor(c, user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        if authorize(&me, Action::RequestLeave, &own).is_err() {
            return Ok(Err(Refusal::NotAllowed));
        }
        let employee = me.employee_id.to_string();
        save(c, user, &employee, kind, start, end, note, as_unpaid, false).await
    }

    /// HR admin `user` records leave for current Employee `employee` (`RecordLeave`, #156):
    /// as `request`, with the same rules, but approved on entry and created by HR.
    #[expect(
        clippy::too_many_arguments,
        reason = "a request's fields, as `request` takes them"
    )]
    pub async fn record(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
        kind: &str,
        start: &str,
        end: &str,
        note: &str,
        as_unpaid: bool,
    ) -> sqlx::Result<Result<Sent, Refusal>> {
        if crate::may(c, user, employee, Action::RecordLeave)
            .await?
            .is_err()
        {
            return Ok(Err(Refusal::NotAllowed));
        }
        save(c, user, employee, kind, start, end, note, as_unpaid, true).await
    }

    /// HR admin `user` sets current Employee `employee`'s Allowance of tracked Leave type `kind`
    /// to `typed` days for their first Leave year, the one they start in, while it's this Leave
    /// year or later (`EditBalance`, #157). Writes Field history; `Err` is what to tell them.
    pub async fn first_year_allowance(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
        kind: &str,
        typed: &str,
    ) -> sqlx::Result<Result<(), String>> {
        if let Err(m) = crate::may(c, user, employee, Action::EditBalance).await? {
            return Ok(Err(m));
        }
        let Ok(Some(days)) = crate::settings::days(typed) else {
            return Ok(Err("Enter the days as a number, like 15 or 12.5.".into()));
        };
        let (year, now): (i32, i32) = sqlx::query_as(
            "select extract(year from e.start_date)::int,
                    extract(year from now() at time zone co.time_zone)::int
             from employee e join company co on co.id = e.company_id where e.id = $1::uuid",
        )
        .bind(employee)
        .fetch_one(&mut *c)
        .await?;
        if year < now {
            return Ok(Err(
                "The Allowance can be changed only in someone's first Leave year. Add an Adjustment instead.".into(),
            ));
        }
        let old: Option<String> = sqlx::query_scalar(
            "select trim_scale(coalesce(a.allowance, t.yearly_allowance))::text
             from leave_type t
             left join leave_allowance a on a.leave_type_id = t.id and a.employee_id = $1::uuid and a.year = $3
             where t.id::text = $2 and t.yearly_allowance is not null and t.archived_at is null",
        )
        .bind(employee)
        .bind(kind)
        .bind(year as i16)
        .fetch_optional(&mut *c)
        .await?;
        let Some(old) = old else {
            return Ok(Err(
                "Choose a type of leave that has a yearly allowance.".into()
            ));
        };
        if old == days {
            return Ok(Ok(()));
        }
        sqlx::query(
            "insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance)
             select company_id, id, $2::uuid, $3, $4::numeric from employee where id = $1::uuid
             on conflict (employee_id, leave_type_id, year) do update set allowance = excluded.allowance",
        )
        .bind(employee)
        .bind(kind)
        .bind(year as i16)
        .bind(&days)
        .execute(&mut *c)
        .await?;
        balance_history(
            c,
            user,
            employee,
            kind,
            &[(format!("allowance {year}"), Some(old), days)],
        )
        .await?;
        Ok(Ok(()))
    }

    /// HR admin `user` adds `typed` days ("2", "+2", "-1.5" or "−1.5") to current Employee
    /// `employee`'s Balance of tracked Leave type `kind` in Leave `year`, with `reason`
    /// (`EditBalance`, #157). Writes Field history; `Err` is what to tell them.
    pub async fn adjust(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
        kind: &str,
        year: i64,
        typed: &str,
        reason: &str,
    ) -> sqlx::Result<Result<(), String>> {
        if let Err(m) = crate::may(c, user, employee, Action::EditBalance).await? {
            return Ok(Err(m));
        }
        let t = typed.trim();
        let (minus, t) = match t.strip_prefix(['-', '−']) {
            Some(rest) => (true, rest),
            None => (false, t.strip_prefix('+').unwrap_or(t)),
        };
        let by = match crate::settings::days(t) {
            Ok(Some(d)) if d != "0" => {
                if minus {
                    format!("-{d}")
                } else {
                    d
                }
            }
            _ => {
                return Ok(Err(
                    "Enter the days to add, like 2, or to take off, like -1.5.".into(),
                ));
            }
        };
        let reason = reason.trim();
        if reason.is_empty() {
            return Ok(Err("Say why the Balance changes.".into()));
        }
        if reason.chars().count() > 500 {
            return Ok(Err("Keep the reason to 500 characters.".into()));
        }
        let year = i16::try_from(year).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let changed: Option<(String, String)> = sqlx::query_as(
            "insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance, adjustment)
             select e.company_id, e.id, t.id, $3, t.yearly_allowance, $4::numeric
             from employee e join leave_type t on t.company_id = e.company_id
             where e.id = $1::uuid and t.id::text = $2 and t.yearly_allowance is not null and t.archived_at is null
             on conflict (employee_id, leave_type_id, year)
                do update set adjustment = leave_allowance.adjustment + excluded.adjustment
             returning trim_scale(adjustment - $4::numeric)::text, trim_scale(adjustment)::text",
        )
        .bind(employee)
        .bind(kind)
        .bind(year)
        .bind(&by)
        .fetch_optional(&mut *c)
        .await?;
        let Some((old, new)) = changed else {
            return Ok(Err(
                "Choose a type of leave that has a yearly allowance.".into()
            ));
        };
        let rows = [
            (format!("adjustment {year}"), Some(old), new),
            (format!("adjustment_reason {year}"), None, reason.to_owned()),
        ];
        balance_history(c, user, employee, kind, &rows).await?;
        Ok(Ok(()))
    }

    /// Carry-over (#158, TRD §6, §10): sets Leave `year`'s Carried over, for each Leave type
    /// with carry-over, to the unused Balance of the year before, never below zero, for each
    /// current Employee who was employed then. Writes Field history (`system`) only where the
    /// value changes, so it's safe to repeat, and a late change to last year moves it again.
    pub async fn carry_over(c: &mut PgConnection, year: i64) -> sqlx::Result<()> {
        let year = i16::try_from(year).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        sqlx::query(
            "with unused as (
                 select e.company_id, e.id as employee_id, t.id as leave_type_id, t.yearly_allowance,
                        coalesce(cur.carried_over, 0) as old,
                        greatest(coalesce(a.allowance, t.yearly_allowance) + coalesce(a.carried_over, 0)
                                 + coalesce(a.adjustment, 0) - coalesce(used.days, 0), 0) as new
                 from employee e
                 join leave_type t on t.company_id = e.company_id and t.carry_over
                                  and t.yearly_allowance is not null and t.archived_at is null
                 left join leave_allowance a on a.employee_id = e.id and a.leave_type_id = t.id and a.year = $1 - 1
                 left join leave_allowance cur on cur.employee_id = e.id and cur.leave_type_id = t.id and cur.year = $1
                 -- as balances() counts them: approved days, less their Unpaid days
                 left join lateral (select sum(m.days - m.unpaid_days) as days
                                    from leave_request r join leave_request_month m on m.request_id = r.id
                                    where r.employee_id = e.id and r.leave_type_id = t.id and r.status = 'approved'
                                      and extract(year from m.month) = $1 - 1) used on true
                 where e.delete_after is null and e.start_date < make_date($1, 1, 1)
                   and (e.end_date is null or e.end_date >= make_date($1, 1, 1))
             ),
             changed as (select * from unused where old <> new),
             saved as (
                 insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance, carried_over)
                 select company_id, employee_id, leave_type_id, $1, yearly_allowance, new from changed
                 on conflict (employee_id, leave_type_id, year) do update set carried_over = excluded.carried_over
             )
             insert into field_change (company_id, employee_id, entity, entity_id, field, old_value, new_value, source)
             select company_id, employee_id, 'leave_allowance', leave_type_id, 'carried_over ' || $1,
                    trim_scale(old)::text, trim_scale(new)::text, 'system'
             from changed",
        )
        .bind(year)
        .execute(c)
        .await
        .map(|_| ())
    }

    /// Field history rows (field, old, new) on Leave type `kind`'s Balance of `employee`, by `user`.
    async fn balance_history(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
        kind: &str,
        rows: &[(String, Option<String>, String)],
    ) -> sqlx::Result<()> {
        for (field, old, new) in rows {
            sqlx::query(
                "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value, new_value,
                                           source, changed_by, changed_by_name)
                 select x.company_id, x.id, 'leave_allowance', $2::uuid, $3, $4, $5,
                        'manual', u.id, e.first_name || ' ' || e.last_name
                 from employee x, app_user u join employee e on e.id = u.employee_id
                 where x.id = $1::uuid and u.id = $6::uuid",
            )
            .bind(employee)
            .bind(kind)
            .bind(field)
            .bind(old)
            .bind(new)
            .bind(user)
            .execute(&mut *c)
            .await?;
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "a request's fields, and who it's for"
    )]
    async fn save(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
        kind: &str,
        start: &str,
        end: &str,
        note: &str,
        as_unpaid: bool,
        recorded: bool,
    ) -> sqlx::Result<Result<Sent, Refusal>> {
        let employee = employee.to_owned();
        if note.chars().count() > 500 {
            return Ok(Err(Refusal::NoteTooLong));
        }
        // one request at a time per Employee, so two can't both spend the same Balance
        if !crate::employees::lock(c, &employee).await? {
            return Ok(Err(Refusal::NotAllowed));
        }
        let plan = match plan(c, &employee, kind, start, end, None).await? {
            Ok(p) => p,
            Err(r) => return Ok(Err(r)),
        };
        if plan.counted == 0 {
            return Ok(Err(Refusal::NoWorkingDays));
        }
        if let Some((id, start, end)) = plan.overlap {
            return Ok(Err(Refusal::Overlap { id, start, end }));
        }
        if plan.short > 0 && (!plan.kind.overflow_as_unpaid || !as_unpaid) {
            let left = plan
                .years
                .iter()
                .filter_map(|y| y.1)
                .map(|l| l.max(0.0))
                .sum();
            return Ok(Err(Refusal::Short {
                left,
                need: plan.counted,
                as_unpaid: plan.kind.overflow_as_unpaid,
            }));
        }
        for (year, ..) in &plan.years {
            sqlx::query(
                "insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance)
                 select e.company_id, e.id, t.id, $3, t.yearly_allowance
                 from employee e join leave_type t on t.id = $2::uuid
                 where e.id = $1::uuid and t.yearly_allowance is not null
                 on conflict do nothing",
            )
            .bind(&employee)
            .bind(kind)
            .bind(*year as i16)
            .execute(&mut *c)
            .await?;
        }
        let (id, approver): (String, Option<String>) = sqlx::query_as(
            "insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date,
                                        days, unpaid_days, note, approver_id, created_by,
                                        status, decided_by, decided_at)
             select e.company_id, e.id, $2::uuid, $3::date, $4::date, $5, $6, nullif($7, ''), e.manager_id, $8::uuid,
                    case when $9 then 'approved' else 'pending' end::leave_status,
                    case when $9 then $8::uuid end, case when $9 then now() end
             from employee e where e.id = $1::uuid
             returning id::text, (select m.first_name || ' ' || m.last_name from employee m where m.id = approver_id)",
        )
        .bind(&employee)
        .bind(kind)
        .bind(start)
        .bind(end)
        .bind(plan.counted as i32)
        .bind(plan.unpaid as i32)
        .bind(note)
        .bind(user)
        .bind(recorded)
        .fetch_one(&mut *c)
        .await?;
        for (month, days, unpaid) in &plan.months {
            sqlx::query(
                "insert into leave_request_month (company_id, request_id, month, days, unpaid_days)
                 select company_id, id, $2::date, $3, $4 from leave_request where id = $1::uuid",
            )
            .bind(&id)
            .bind(month)
            .bind(*days as i32)
            .bind(*unpaid as i32)
            .execute(&mut *c)
            .await?;
        }
        sqlx::query(
            "insert into field_change (company_id, employee_id, entity, entity_id, field, new_value,
                                       source, changed_by, changed_by_name)
             select r.company_id, r.employee_id, 'leave_request', r.id, f.field, f.value,
                    case when $3 then 'manual' else 'self_service' end::change_source,
                    u.id, e.first_name || ' ' || e.last_name
             from leave_request r
             join leave_type t on t.id = r.leave_type_id
             join app_user u on u.id = $2::uuid join employee e on e.id = u.employee_id
             cross join lateral (values ('leave_type', t.name), ('start_date', r.start_date::text),
                                        ('end_date', r.end_date::text), ('days', r.days::text),
                                        ('unpaid_days', r.unpaid_days::text), ('status', r.status::text)) f(field, value)
             where r.id = $1::uuid",
        )
        .bind(&id)
        .bind(user)
        .bind(recorded)
        .execute(c)
        .await?;
        Ok(Ok(Sent { id, approver }))
    }
}
