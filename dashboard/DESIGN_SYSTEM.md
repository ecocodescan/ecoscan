# EcoScan design system

Use the standard mock profile as a repeatable visual reference. The interface uses the forest palette, light neutral surfaces, rounded panels and tabular numbers. Components inherit tokens in `src/styles/main.css` and `src/styles/workspace.css`.

## Screen structure

- Give each screen one descriptive heading. Put the main action beside the title and secondary actions near the object they affect.
- Use the workspace menu for global navigation. Keep the current repository name, active branch and selected section visible.
- Render standard and high-contrast themes from one component tree. System mode follows the browser. High contrast takes priority.
- Use concise headings and visible units. An increase in energy use or emissions is adverse. Lower waste is favorable.
- Distinguish missing values, measured samples, modeled values and scenarios in text. Pending gates use a neutral warning label. Preserve numerical zero when the source supplies it.
- Live directories use cards on narrow screens. Tables with many fields have an independently scrollable region. Keep filters visible on wider screens.
- Use a short loading message and local retry for each independent data panel.

See the [component library](docs/component-library.md) and [accessibility guide](ACCESSIBILITY.md).

## Anatomy of a repository page

![Repository example with identity, tabs, six metric cards and four gate conditions.](../docs/images/repository.png)

Read the screen from top to bottom. The header identifies the team and branch. Local links switch the investigation between summary, gate, trends and hotspots. The cards show magnitudes and units. The policy row explains the verdict with actual values and thresholds. Keep units alongside a value when cards wrap.

Use the [workspace tokens](src/styles/workspace.css) for new panels. `--paper` and `--ink` pair background and text, `--edge` separates adjacent regions, `--accent` identifies actions and `--muted` marks supporting surfaces. The night theme overrides the same variables. High contrast maps them to system colors.

### Review a new metric

1. State the question and unit. Display “Energy · kWh/yr” for a projection and include start and end times for a measurement.
2. Exercise a positive value, zero, unavailable data, a request in progress and a failed read. Supply a text label for each status.
3. Compare a long repository name at phone width and desktop width. Verify keyboard reachability of filters, headings and overflow content.
4. Check [empty and enterprise fixtures](MOCK_DATA.md), then review the API path. Sample month-over-month changes and equivalents belong only to the demo.
