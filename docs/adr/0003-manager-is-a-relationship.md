---
status: accepted
---

# Manager is a relationship, not a role

There are two stored Roles, HR admin and Employee. Being a Manager is worked out from `employee.manager_id`: anyone with Direct reports is a Manager of those people, and an HR admin can be one too. We chose this over the PRD's three stored roles because a stored "manager" role would drift from the reporting lines that actually decide who approves leave and who sees whose record.

## Consequences

- `authorize()` checks the Role and then the reporting line. Nothing in the code checks "is a manager" without a target Employee.
- Moving someone's manager immediately moves their visibility and future leave approvals. Pending leave stays with the approver it was routed to when it was submitted.
- An HR admin deciding their own Direct report's leave is a normal decision, not an Override.
