# Administration

Check the organization and role at the top of **Administration** before making changes. Open the page from **Menu & search**. The sample profile can demonstrate controls but cannot issue real credentials. The [API](../../ecoscan-api/ARCHITECTURE.md#authorization-and-operations) authorizes each action.

## Choose the least access needed

| Role | Additional actions |
|---|---|
| Viewer | Read dashboards and manage personal sessions |
| Developer | Assign findings, change work status and comment |
| Team lead | Manage team ownership and authorize timed exceptions |
| Sustainability manager | Manage timed exceptions, targets, policies and rule packs |
| Security auditor | Read audit events |
| Organization or platform administrator | Administer keys, audit, teams and sustainability settings |

## Roll out a rule pack

![Governance separates repository gate thresholds from the organization rule pack.](../../docs/images/governance.png)

The **Effective quality gate** answers whether a scan passes. The **Organization rule pack** determines which rule IDs a publisher must declare when enforcement is enabled. A repository threshold override affects later scans of that repository. Leaving **Repository scope** empty edits the organization default.

1. Review the current policy and any repository preview. For a first trial, leave **Require the saved pack for uploads** unchecked.
2. Select rules in the catalog or enter comma-separated IDs such as `ES-PY-21,ES-PY-22`. Give the selection a version, for example `payments-1`. **Save rule pack** replaces the organization selection. Preserve the previous manifest for recovery.
3. Choose **Download saved manifest**. From the project root, with the CLI on your path, run `ecoscan scan . --rule-pack ecoscan-rules.json --metadata-preview`. Inspect `rulePackVersion`, `ruleIds` and `scanScope`. A local custom ID must be registered on each runner.
4. Trial the same file with an authorized publisher. A submitted pack before enforcement stays in receipt history. Confirm that each runner supports the IDs before requiring the saved pack.
5. Enable enforcement and save. Verify a subsequent repository-wide default-branch receipt and check the job outcome for queued publishers. On mismatch, compare the saved version and IDs with the file deployed to CI. Retrying the same invalid body will fail again.

## Review exceptions and credentials

Exceptions require a reason and a future expiry no more than 365 days away. Concurrent edits return a conflict. Close the review and reopen it before reapplying a change.

Use Administration to revoke other sessions, rotate CI keys or review audit events. Narrow key scopes to the intended team and repository. Recent jobs show a user's own submissions or organization submissions for administrators.

## Account access

A signed-in administrator can invite a regular member for 24 hours, revoke pending codes, issue a 15-minute recovery code or change a regular role. Verify identity independently and share codes through a private channel. New invitations replace earlier invitations for that email in this organization. Use Forgot password on the sign-in form to redeem a recovery code. Password changes and role changes revoke active sessions. Operator assistance is required for administrator accounts.

### Issue or recover a regular account

1. In API mode, open **Account access**, confirm **Work email** and pick **Invite for 24 hours** with the intended role, or **Issue 15-minute recovery code** for an existing account.
2. Choose **Apply**. Transfer the code privately to the verified recipient and choose **Hide**. If the recipient is wrong, use **Revoke pending codes** before issuing a replacement.
3. Ask the recipient to register with the invited email and organization, or redeem recovery using **Forgot password**. After a password or role change, the user signs in again. Check **Active sessions** and the relevant audit events.

### Rotate one publisher

Under **CI API keys**, set a recognizable name, the intended team, repository and validity. Empty scopes allow organization-wide submissions. Transfer the one-time value to the CI secret store, then choose **Dismiss secret**. **Rotate** invalidates the existing secret immediately. If runners must overlap, create a replacement scoped key first, verify a successful submission with it, then revoke the original key. Read the receipt through a user session.
