# Using EcoScan

Follow the sample repository below to learn the screens. Then use the same steps on a live repository to check whether a change fixed a finding. The screenshots use the **standard** [mock profile](../MOCK_DATA.md). Its changes disappear on reload. Live sessions show only records the API returns for your organization.

[Overview](#1-find-a-repository) · [Quality gate](#2-read-the-gate) · [Findings](#3-review-a-finding) · [Scans](#4-compare-two-receipts) · [SCI](#5-check-the-carbon-evidence) · [Reports](#6-share-the-result)

## 1. Find a repository

Open **Overview**. In the sample organization, 61 of 61 repositories have coverage. This answers how many are represented. Check **Critical findings in latest scans** and **Failed quality gates** separately to find risk.

- Choose **Executive** for annual budgets, **Manager** for teams with the most issues or **Developer** for findings assigned to your email. Changing **Perspective** leaves your permissions unchanged.
- Open **Menu & search** with Ctrl+K or Command+K. Type at least two characters to search for teams or repositories. From here you can also reach Governance, Administration and Reports, change the theme or choose a refresh interval. Press Escape to return.
- Choose **Repositories**, filter by Rust and search for `acme/payment-gateway`. Select **View Repo**. If it is missing, remove the gate and language filters, then check the organization and mock badge.

![Workspace dialog with page links, saved and recent items, theme, refresh and contrast controls.](../../docs/images/workspace.png)

Use **Save** on a detail page to return during the same browser session. A shared directory URL can preserve filters. The recipient needs access to the same data. Avoid personal details and credentials in searches or shared URLs.

## 2. Read the gate

![The sample payment gateway on main has a score of 89.6 and passes four quality conditions.](../../docs/images/repository.png)

Read the team and branch beside the name before interpreting the cards. In the example, Checkout Velocity owns the Rust and SQL repository on `main`. Open **Quality gate** and read all four conditions.

| Condition | Sample value | Why it passes |
|---|---:|---|
| Eco-Score | 89.6 | At least 80 |
| Software Carbon Intensity (SCI) | 0.94 g CO₂e per 1,000 requests | At most 1.5 |
| Critical issues | 0 | No critical issues |
| Remediation debt ratio (EDR) | 1.8% | At most 5% |

A pass can coexist with lower-severity findings. Live policies can override these sample thresholds. When SCI is missing, a pending gate is possible even with default-branch coverage. **Trends** needs at least two observation dates. **Hotspots** helps prioritize files. Use **Findings** for the full review list.

## 3. Review a finding

![Findings table with rule, severity, repository and location, owner and status.](../../docs/images/findings.png)

1. Open **Findings**. Choose **active** and filter by repository or severity. If nothing matches, clear the filters before concluding there is no work.
2. Select a rule ID. Read the location, suggested fix, latest evidence when available, and **History**. **Rule guidance** opens the catalog. A location starting with `file-` may be a privacy label. Ask the publisher to match it locally.
3. If the form is available, fill in **Assign to**, select `in_progress` and describe what you will check. For example, “Compare query counts with and without fetching full rows.” Choose **Save review**.
4. If another reviewer saved first, close the dialog, refresh the list and reopen it. Read their change before saving again. For a time-limited exception, an authorized reviewer supplies an expiry and a reason.
5. Verify the change in the project and publish another eligible full default-branch scan. Check whether the finding moved to `resolved`. Earlier scans retain the original observation. A comment or exception alone does not change the scan's gate.

## 4. Compare two receipts

Open **Scans → history**. Enter the complete repository name and branch, then leave the field to apply the filter. Choose **Set baseline** beside an older receipt. Select the repository and branch button on a later row.

- Compare **Observed** and **Received** to catch delayed uploads. **Promoted** means the receipt updated current state when it arrived. **History only** means it did not. A legacy record may lack this information.
- Match repository, scope, rule digest and methodology. Use the same branch for a before-and-after check. A feature-branch comparison can answer a different question.
- In live mode, choose **Compare occurrences** to load both sets of locations. Two occurrences before and two after can represent different problems. A failed page read leaves the comparison incomplete. Legacy evidence without a scope or rule digest only supports a comparison of reported metrics.
- The **Provider comparison** uses the server's automatic predecessor. Your chosen baseline can be different. See the [timeline](../../ARCHITECTURE.md#which-scan-changes-the-score).

If you received a job ID, go to **Scans → jobs**, enter **Job UUID**, choose **Look up job** and use **Reload** for an updated state. An ingestion key cannot read jobs. Ask an organization administrator to inspect CI submissions. Use **branches**, **health**, **stale** and **unscanned** to distinguish missing publications from old observations.

## 5. Check the carbon evidence

Choose **Explore SCI** on a receipt. Confirm the repository and scan UUID. Expand the methodology and provenance, then inspect electricity, intensity, embodied emissions and annual request assumptions. A standalone reported number can lack the inputs needed to reproduce it.

![SCI Explorer, annual budgets and organization targets in the standard demo.](../../docs/images/sustainability.png)

To evaluate a real change, open **Measured samples** in API mode, select **Use as baseline** on the earlier window and **Use as candidate** on the later one. Choose the same repository, boundary and sources. A negative reduction indicates an increase. See the [worked measurement example](sustainability-methodology.md) for units and uncertainty.

## 6. Share the result

Open **Reports**, choose the report and inspect its scope before selecting **Generate report**. Check the row count and any partial-results warning before downloading. A browser report is limited to 10,000 rows and can span several requests. Record the filters, observation dates and relevant scan IDs with your conclusion. Store the export where only authorized readers can access it.

For access and policy changes, see [Administration](administration.md). For keyboard controls and display settings, see [Accessibility](../ACCESSIBILITY.md).
