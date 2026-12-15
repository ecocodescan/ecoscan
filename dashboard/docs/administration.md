# Administration

| Role | Additional actions |
|---|---|
| Viewer | Read dashboards and manage personal sessions |
| Developer | Assign findings, change work status and comment |
| Team lead | Manage team ownership and authorize timed exceptions |
| Sustainability manager | Manage timed exceptions, targets, policies and rule packs |
| Security auditor | Read audit events |
| Organization or platform administrator | Administer keys, audit, teams and sustainability settings |

Open Governance to inspect the effective policy. Leave the repository empty to change the organization default. A repository override applies to subsequent scans of that repository. Confirm changes after inspecting the current repository preview. Download the saved pack, pass it to CLI scans with `--rule-pack` and test a metadata preview. Enable enforcement only after publishers use the same version and IDs.

Exceptions require a reason and a future expiry no more than 365 days away. Concurrent edits return a conflict. Close the review and reopen it before reapplying a change.

Use Administration to revoke other sessions, rotate CI keys or review audit events. Narrow key scopes to the intended team and repository. Recent jobs show a user's own submissions or organization submissions for administrators.

## Account access

A signed-in administrator can invite a regular member for 24 hours, revoke pending codes, issue a 15-minute recovery code or change a regular role. Verify identity independently and share codes through a private channel. New invitations replace earlier invitations for that email in this organization. Use Forgot password on the sign-in form to redeem a recovery code. Password changes and role changes revoke active sessions. Operator assistance is required for administrator accounts.
