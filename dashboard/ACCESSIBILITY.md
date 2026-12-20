# Accessibility

The acceptance target is WCAG 2.2 AA. Automated checks cover a subset of the requirements. Manual assistive technology review and visual review are pending.

Use Tab to reach the skip link, then Enter to move to the main region. Press Ctrl+K or Command+K to open the workspace. Tab and Shift+Tab stay in the dialog. Escape closes it. Use the account button and the arrow keys, Home and End to navigate account actions.

The workspace offers light, system and dark themes, compact density and a separate high-contrast preference. Enable reduced motion in the operating system to stop decorative motion and automatic KPI rotation. Every gate must have a text label. Missing data must be distinguishable from a successful measurement.

## Review during validation

1. Exercise login, filtering, repository navigation, assignment, exception submission and conflict recovery without a mouse.
2. Review the navigation landmark, dialog names, loading announcements, pagination and field validation using VoiceOver and NVDA.
3. Review at 200% and 400% zoom, portrait and landscape, high contrast and reduced motion. Inspect every focus indicator.
4. Compare the charts with textual readings. Record any missing descriptions and contrast issues before making a conformance claim.

## Run a keyboard walkthrough

![The workspace dialog groups navigation, saved pages, refresh settings and display preferences.](../docs/images/workspace.png)

Use the [standard mock profile](MOCK_DATA.md) first. Repeat the review and conflict steps with permitted accounts in a disposable live workspace. Record each failed expectation with the browser, assistive technology, viewport, theme and exact keystrokes.

| Action | Expected feedback |
|---|---|
| Start at the top and Tab to the skip link | A visible indicator appears. Enter moves navigation into the main content. |
| Open **Menu & search**, then cycle in both directions | The workspace has a spoken name. Focus stays inside until Escape and then returns to the opener. |
| Filter a directory until there are no results | The empty state is readable without relying on a change of color. Clearing the filter restores results. |
| Open a rule and submit an exception without a reason | Validation identifies the required field. The dialog stays usable and the draft can be corrected. |
| Inspect coverage and a trend at high zoom | The progress control has a name and matching text. Missing dates and unavailable values remain distinguishable from zero. |

Run `npm run podman:test:mock` and `npm run podman:test:ct` from `dashboard/`. Review the [browser cases](playwright/e2e/accessibility.spec.ts) and [modal tests](playwright/ct/ModalsAndBreadcrumb.spec.ts) before adding a regression. Keep real names and keys out of screenshots.
