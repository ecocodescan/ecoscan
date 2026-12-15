# EcoScan design system

Use the [Stitch reference](../README.md) as the visual baseline. The source archive remains external. The interface uses the forest palette, light neutral surfaces, rounded panels and tabular numbers. Components inherit tokens in `src/styles/main.css` and `src/styles/workspace.css`.

## Screen structure

- Give each screen one descriptive heading. Put the main action beside the title and secondary actions near the object they affect.
- Use the workspace menu for global navigation. Keep the current repository name, active branch and selected section visible.
- Render standard and high-contrast themes from one component tree. System mode follows the browser. High contrast takes priority.
- Use concise headings and visible units. An increase in energy use or emissions is adverse. Lower waste is favorable.
- Distinguish missing values, measured samples, modeled values and scenarios in text. Pending gates use a neutral warning label. Preserve numerical zero when the source supplies it.
- Live directories use cards on narrow screens. Tables with many fields have an independently scrollable region. Keep filters visible on wider screens.
- Use a short loading message and local retry for each independent data panel.

See the [component library](docs/component-library.md) and [accessibility guide](ACCESSIBILITY.md).
