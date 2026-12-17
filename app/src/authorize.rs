//! The one permission check (TRD §3). Every server function calls `authorize` first.
//! Manager is a relationship worked out from the target's manager on record, never stored (ADR 0003).
//! Tenancy is RLS's job: the target was loaded inside the actor's Company.

use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    HrAdmin,
    Employee,
}

/// The signed-in User, as the Employee they belong to.
pub struct Actor {
    pub role: Role,
    pub employee_id: Uuid,
}

/// What an action is about: an Employee and their manager on record, or the Company as a whole.
pub enum Target {
    Company,
    Employee { id: Uuid, manager_id: Option<Uuid> },
}

/// One per cell of TRD §3's permission table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    ViewDirectory,
    /// Job details: title, Department, Manager, employment type, start date
    EditJob,
    ViewPersonal,
    EditPersonal,
    ProposePersonalEdit,
    RevealPay,
    EditPay,
    /// Bank and ID numbers, and Documents of a sensitive kind
    RevealSensitive,
    EditSensitive,
    ProposeSensitiveEdit,
    /// Documents of any kind: see them listed, download a non-sensitive one
    ViewDocuments,
    UploadDocument,
    /// E4: send a Document to HR as a Proposed change (#112)
    ProposeDocument,
    RecordLeave,
    OverrideLeave,
    EditLeaveDates,
    /// S9: a starter's first-year Allowance, and Adjustments to any Balance (#157)
    EditBalance,
    DecideLeave,
    /// S14: see an Employee's leave on the team calendar (#160)
    ViewTeamLeave,
    RequestLeave,
    CancelLeave,
    ViewFieldHistory,
    /// Field history of pay and sensitive fields
    ViewSensitiveFieldHistory,
    /// A Rehire's "previously employed" link (ADR 0004)
    ViewRehireLink,
    /// S9 Completeness: which items of an Employee are missing, which includes Pay and Bank & ID
    ViewCompleteness,
    /// S20: who revealed which sensitive value of whom
    ViewAccessLog,
    ManageSettings,
    /// S7: approve or decline an Employee's proposed change, or undo that
    DecideChange,
    Import,
    PayrollExport,
    Invite,
    Offboard,
    DownloadOwnData,
    ChangeOwnPassword,
    /// E5: read one's own Notifications, which marks them read (#113)
    ViewOwnNotifications,
    /// Ask an Employee for a missing detail or a Document (#114)
    AskEmployee,
    /// HR's copy of an archived Employee's data, the same zip as E6 (#116)
    DownloadEmployeeData,
}

/// A refusal. It carries nothing, so it can't leak the target or its values.
#[derive(PartialEq, Eq, Debug)]
pub struct Denied;

/// The signed-in User as an Actor, read inside their Company's transaction.
pub async fn actor(c: &mut sqlx::PgConnection, user: &str) -> sqlx::Result<Actor> {
    let (hr, employee_id): (bool, String) = sqlx::query_as(
        "select role = 'hr_admin', employee_id::text from app_user where id = $1::uuid",
    )
    .bind(user)
    .fetch_one(c)
    .await?;
    Ok(Actor {
        role: if hr { Role::HrAdmin } else { Role::Employee },
        employee_id: employee_id
            .parse()
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
    })
}

pub fn authorize(actor: &Actor, action: Action, target: &Target) -> Result<(), Denied> {
    use Action::*;
    let hr = actor.role == Role::HrAdmin;
    let (own, report) = match *target {
        Target::Company => (false, false),
        Target::Employee { id, manager_id } => (
            id == actor.employee_id,
            manager_id == Some(actor.employee_id),
        ),
    };
    // no `_` arm, so a new Action must be placed here to compile; give it a test TABLE row too
    let allowed = match action {
        ViewDirectory | ViewPersonal | ViewFieldHistory => hr || report || own,
        DecideLeave | ViewTeamLeave => hr || report,
        // Managers never: pay, bank and ID numbers, sensitive Documents (TRD §3)
        RevealPay | RevealSensitive | ViewSensitiveFieldHistory | ViewDocuments => hr || own,
        ProposePersonalEdit | ProposeSensitiveEdit | ProposeDocument | RequestLeave
        | CancelLeave | DownloadOwnData | ChangeOwnPassword | ViewOwnNotifications => own,
        EditJob | EditPersonal | EditPay | EditSensitive | UploadDocument | RecordLeave
        | OverrideLeave | EditLeaveDates | EditBalance | ViewRehireLink | ViewCompleteness
        | ViewAccessLog | ManageSettings | DecideChange | Import | PayrollExport | Invite
        | Offboard | AskEmployee | DownloadEmployeeData => hr,
    };
    if allowed { Ok(()) } else { Err(Denied) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    const ME: Uuid = Uuid::from_u128(1);
    const BOSS: Uuid = Uuid::from_u128(2);
    const REPORT: Uuid = Uuid::from_u128(3);
    const OTHER: Uuid = Uuid::from_u128(4);

    fn employee(id: Uuid, manager_id: Option<Uuid>) -> Target {
        Target::Employee { id, manager_id }
    }

    // Columns: who acts on whom. "Manager" is an Employee-role User with one Direct report.
    const COLUMNS: [&str; 8] = [
        "HR admin → other",
        "HR admin → self",
        "HR admin → own report",
        "manager → report",
        "manager → self",
        "manager → other",
        "Employee → self",
        "Employee → other",
    ];

    fn cases() -> [(Actor, Target); 8] {
        let hr = || Actor {
            role: Role::HrAdmin,
            employee_id: ME,
        };
        let emp = || Actor {
            role: Role::Employee,
            employee_id: ME,
        };
        [
            (hr(), employee(OTHER, Some(BOSS))),
            (hr(), employee(ME, Some(BOSS))),
            (hr(), employee(REPORT, Some(ME))),
            (emp(), employee(REPORT, Some(ME))),
            (emp(), employee(ME, Some(BOSS))),
            (emp(), employee(OTHER, Some(BOSS))),
            (emp(), employee(ME, None)),
            (emp(), employee(OTHER, None)),
        ]
    }

    /// TRD §3, row by row. Y = allowed, . = denied, in COLUMNS order.
    const TABLE: &[(Action, &str)] = &[
        // Directory and job details: all, edit / direct reports / self
        (ViewDirectory, "YYY YY. Y."),
        (EditJob, "YYY ... .."),
        // Personal and emergency details: all, edit / reports, read-only / self: propose edits
        (ViewPersonal, "YYY YY. Y."),
        (EditPersonal, "YYY ... .."),
        (ProposePersonalEdit, ".Y. .Y. Y."),
        // Pay: reveal, edit / never / self: reveal, read-only
        (RevealPay, "YYY .Y. Y."),
        (EditPay, "YYY ... .."),
        // Bank and ID numbers, sensitive documents: reveal, edit / never / self: reveal, propose edits
        (RevealSensitive, "YYY .Y. Y."),
        (EditSensitive, "YYY ... .."),
        (ProposeSensitiveEdit, ".Y. .Y. Y."),
        // Documents: all, upload / never / self, read-only
        (ViewDocuments, "YYY .Y. Y."),
        (UploadDocument, "YYY ... .."),
        // E4: self, sent to HR as a Proposed change (#112)
        (ProposeDocument, ".Y. .Y. Y."),
        // Leave: all: record, override, edit dates / reports: approve, decline / self: request, cancel
        (RecordLeave, "YYY ... .."),
        (OverrideLeave, "YYY ... .."),
        (EditLeaveDates, "YYY ... .."),
        // Balances: first-year Allowance and Adjustments, HR admin only (#157)
        (EditBalance, "YYY ... .."),
        (DecideLeave, "YYY Y.. .."),
        // Team leave calendar: all / reports (#160)
        (ViewTeamLeave, "YYY Y.. .."),
        (RequestLeave, ".Y. .Y. Y."),
        (CancelLeave, ".Y. .Y. Y."),
        // Field history: all / reports, without pay or sensitive fields / self
        (ViewFieldHistory, "YYY YY. Y."),
        (ViewSensitiveFieldHistory, "YYY .Y. Y."),
        // A Rehire's "previously employed" link: HR admin only
        (ViewRehireLink, "YYY ... .."),
        // Completeness (what is missing, including Pay and Bank & ID): HR admin only
        (ViewCompleteness, "YYY ... .."),
        // The Access log: HR admin only
        (ViewAccessLog, "YYY ... .."),
        // Settings, import, export, invites, offboarding: HR admin only
        (ManageSettings, "YYY ... .."),
        (DecideChange, "YYY ... .."),
        (Import, "YYY ... .."),
        (PayrollExport, "YYY ... .."),
        (Invite, "YYY ... .."),
        (Offboard, "YYY ... .."),
        // Download own data: everyone, for themselves
        (DownloadOwnData, ".Y. .Y. Y."),
        (ChangeOwnPassword, ".Y. .Y. Y."),
        // Own Notifications: everyone, their own only (#113)
        (ViewOwnNotifications, ".Y. .Y. Y."),
        // Ask an Employee for a missing detail or a Document: HR admin only (#114)
        (AskEmployee, "YYY ... .."),
        // An archived Employee's data download: HR admin only (#116)
        (DownloadEmployeeData, "YYY ... .."),
    ];

    #[test]
    fn permission_table() {
        let mut wrong = Vec::new();
        for (action, row) in TABLE {
            let want: Vec<bool> = row
                .chars()
                .filter(|c| *c != ' ')
                .map(|c| c == 'Y')
                .collect();
            assert_eq!(
                want.len(),
                COLUMNS.len(),
                "{action:?} row has the wrong width"
            );
            for ((actor, target), (column, want)) in cases().iter().zip(COLUMNS.iter().zip(want)) {
                if authorize(actor, *action, target).is_ok() != want {
                    wrong.push(format!(
                        "{action:?}, {column}: want {}",
                        if want { "allowed" } else { "denied" }
                    ));
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn company_actions_are_hr_admin_only() {
        let hr = Actor {
            role: Role::HrAdmin,
            employee_id: ME,
        };
        let emp = Actor {
            role: Role::Employee,
            employee_id: ME,
        };
        for action in [
            ManageSettings,
            DecideChange,
            Import,
            PayrollExport,
            Invite,
            Offboard,
        ] {
            assert_eq!(
                authorize(&hr, action, &Target::Company),
                Ok(()),
                "{action:?}"
            );
            assert_eq!(
                authorize(&emp, action, &Target::Company),
                Err(Denied),
                "{action:?}"
            );
        }
        // self and Direct report rights need an Employee target
        assert_eq!(
            authorize(&emp, DownloadOwnData, &Target::Company),
            Err(Denied)
        );
    }

    #[test]
    fn losing_the_last_report_removes_manager_rights() {
        let me = Actor {
            role: Role::Employee,
            employee_id: ME,
        };
        assert_eq!(
            authorize(&me, ViewPersonal, &employee(REPORT, Some(ME))),
            Ok(())
        );
        // the report moves to someone else: nothing stored about me changes
        assert_eq!(
            authorize(&me, ViewPersonal, &employee(REPORT, Some(BOSS))),
            Err(Denied)
        );
    }
}
