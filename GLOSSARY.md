# HRMS

One trusted place for a small company's employee records, leave and payroll prep, run by HR admins with light self-service for employees.

## People and access

**Company**:
The business whose HR data the system holds; every other thing belongs to exactly one Company.
_Avoid_: Tenant, organisation, account

**Close the account**:
An HR admin ending the Company's use of HRMS: every User is disabled at once, and 30 days later the Company and everything it holds is deleted.
_Avoid_: Cancel, deactivate, delete the company (for this step)

**Time zone**:
The Company's time zone (an IANA name, like Europe/London), which decides what day it is for the Company and the day each change is shown on. Filled in from the browser at sign-up.
_Avoid_: Timezone, local time, server time

**Employee**:
The HR record of one person who works, has worked, or is about to work at the Company.
_Avoid_: Staff member, worker, person, profile

**Employment status**:
Where an Employee is in their employment, read from their dates: upcoming, employed, leaving or archived.
_Avoid_: Status (alone), active, draft

**Completeness**:
How much of an Employee's record HR has filled in, counted over 11 items: Job title, Department, Employment type, Phone, Address, Date of birth, Pay, Bank account, National ID, Tax ID and an Emergency contact. Read from the data, never stored. An Employee with any item missing is incomplete, which is not an Employment status. The Employee's own "Complete your profile" task (E1) counts only the seven items they fill in themselves: Phone, Address, Date of birth, Bank account, National ID, Tax ID and an Emergency contact. The other four are set by HR.
_Avoid_: Profile status, progress

**Offboard**:
HR setting an Employee's end date and reason, which makes their Employment status leaving.
_Avoid_: Terminate, fire, deactivate

**Retention period**:
How many months an archived Employee is kept after their end date before they are Purged.
_Avoid_: Grace period, archive period

**Purge**:
The permanent deletion of an Employee and everything about them when their Retention period ends.
_Avoid_: Delete (for this), erase, remove

**Rehire**:
A new Employee for a person who already has an archived Employee in the same Company; each employment keeps its own record.
_Avoid_: Reactivate, reopen, return

**User**:
The login of an Employee. Every User belongs to exactly one Employee; an Employee may have no User yet or a disabled one.
_Avoid_: Account, member

**Invite**:
A single-use link that gives an Employee their first User.
_Avoid_: Access link, signup link

**Reset link**:
A single-use link, issued by an HR admin, that lets an existing User set a new password.
_Avoid_: Access link, recovery link

**Login status**:
Where a User's access stands: none, invited, active or disabled. Independent of Employment status.
_Avoid_: Status (alone), invite state

**Role**:
What a User may do company-wide: either **HR admin** or **Employee**.
_Avoid_: Permission level, user type

**HR admin**:
The Role that can see and change everything in the Company.
_Avoid_: Admin, owner, HR

**Manager**:
A relationship, not a Role: an Employee is a Manager of the Employees who report directly to them. An HR admin can also be a Manager.
_Avoid_: Manager role, supervisor, approver (as a role)

**Direct report**:
An Employee whose manager on record is a given Manager.
_Avoid_: Team member, subordinate

**Department**:
A company-defined group an Employee's job belongs to, such as Sales. An archived Department stays on the Employees who have it but can't be chosen for new ones.
_Avoid_: Team, division, unit

## Changes and approvals

**Change request**:
One submission by an Employee proposing edits to their own details, made of one or more Proposed changes.
_Avoid_: Edit request, pending edits, changes tray (the tray is the UI that builds one)

**Proposed change**:
One field's new value inside a Change request, approved or declined on its own.
_Avoid_: Edit, pending edit

**Ask**:
An HR admin's request to one Employee for a missing detail or a Document of a given kind. It shows as a task on their phone and is done once they send what it names.
_Avoid_: Request (a Change request or leave), reminder, task (the task is how E1 shows it)

**Decided**:
A Change request whose Proposed changes have all been approved or declined; the outcome lives on each Proposed change.
_Avoid_: Partially approved, closed, completed

**Override**:
An HR admin deciding, or changing the dates of, leave whose approver on record is someone else.
_Avoid_: Admin approval, force-approve

**Declined**:
An approver said no to a request or a Proposed change.
_Avoid_: Rejected, denied

**Withdrawn**:
The requester pulled back a request while it was still pending.
_Avoid_: Cancelled (for pending requests), retracted

**Cancelled**:
Approved leave that is later called off, so its days return to the balance.
_Avoid_: Withdrawn (for approved leave), revoked

## Leave

**Leave type**:
A company-defined kind of leave with its own Allowance and carry-over rule.
_Avoid_: Leave category, PTO, absence type

**Untracked leave type**:
A Leave type with no Allowance, which only counts days taken and has no Balance.
_Avoid_: Unlimited leave, uncapped leave

**Leave year**:
The year that balances are counted in; a calendar year in v1.
_Avoid_: Holiday year, period

**Allowance**:
The days granted for one Leave type in one Leave year.
_Avoid_: Entitlement, accrual, quota

**Carried over**:
Unused days moved into a Leave year from the one before.
_Avoid_: Carried in, rollover

**Adjustment**:
A manual change to a Balance by an HR admin, with a reason.
_Avoid_: Correction, top-up

**Balance**:
Allowance plus Carried over plus Adjustment, minus approved days, for one Leave type in one Leave year.
_Avoid_: Days off, remaining PTO

**Unpaid days**:
The part of a leave request beyond the Balance, booked unpaid where the Leave type allows it.
_Avoid_: Overflow, negative balance

**Working day**:
A weekday that is not a Company holiday. A request's count of Working days is fixed when it is submitted.
_Avoid_: Business day

**Company holiday**:
A date the whole Company has off, which never counts as a Working day.
_Avoid_: Public holiday, bank holiday

## Payroll

**Pay period**:
The date range one Export covers; a calendar month in v1.
_Avoid_: Month, payroll run, cycle

**Export**:
The saved CSV of pay, changes and unpaid leave sent to the accountant for one Pay period.
_Avoid_: Payroll, payroll file, report

**Column mapping**:
A Company's saved choice of which fields fill which columns of the Export, and how.
_Avoid_: Export template, field mapping

**Back-dated adjustment**:
A pay change whose effective date falls in a Pay period that has already been exported.
_Avoid_: Retro change, correction

**Starter**:
An Employee whose start date falls inside a given Pay period, whatever their status.
_Avoid_: New hire, joiner (for period reporting)

**Leaver**:
An Employee whose end date falls inside a given Pay period, whatever their status.
_Avoid_: Archived employee, former employee (for period reporting)

## Records and oversight

**Field history**:
Every change to a value on an Employee, pay, leave or settings record: who, what, when, and who approved it.
_Avoid_: Change log, audit log, history (alone)

**Access log**:
Every Reveal of a sensitive value or download of a sensitive document.
_Avoid_: View log, audit log

**Audit trail**:
Field history and Access log together; never used for either one alone.
_Avoid_: Audit log

**Sensitive field**:
A value masked by default and visible only to its owner and HR admins: pay, bank details, ID and tax numbers.
_Avoid_: Private field, secure field, PII

**Reveal**:
The logged act of unmasking one Sensitive field, including an Employee's own.
_Avoid_: View, show, unmask

**Document**:
A file attached to an Employee, with a Document kind and an optional expiry date.
_Avoid_: Attachment, file, upload

**Document kind**:
A company-defined category of Document, such as contract or visa; a sensitive kind makes all its Documents sensitive.
_Avoid_: Document type, tag

**Sensitive document**:
A Document of a sensitive Document kind, downloaded only through a logged Reveal.
_Avoid_: Private document, confidential file

## Import

**Import**:
One CSV upload of Employees, from Header matching through to committed rows.
_Avoid_: Upload, migration, bulk add

**Header matching**:
HR confirming which field each column of an Import file fills.
_Avoid_: Column mapping (that is for Exports), field mapping

**Import row**:
One line of an Import that failed a check and waits in the Inbox to be fixed.
_Avoid_: Error row, failed record

## Work and messages

**Inbox**:
The computed queue of open work waiting on a person: everything for an HR admin, leave from Direct reports for a Manager.
_Avoid_: Queue, tasks, to-do

**Notification**:
A message to one person that needs no action, such as a decision on their leave.
_Avoid_: Alert, inbox item
