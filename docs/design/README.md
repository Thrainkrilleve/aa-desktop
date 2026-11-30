# AA Desktop interface

The shell uses one set of tokens in `desktop/src/tokens.css`.

- Background `#0b0e13`, surface `#11161d`, raised `#151b23`, hairline `#1c2430`.
- Text `#e6edf3`, muted `#8b98a7`, accent `#2dd4bf`.
- Status colors: red hostile, amber unknown, green healthy.
- Inter is bundled as Latin woff2 files under `desktop/src/fonts` (SIL Open Font License, from the Inter project). Numbers use tabular figures. Spacing is a 4/8px scale. Body type is 13–14px. Corners are 8–10px.

Layout: a 240px sidebar (icon and label, teal active bar), a top bar with the page title, Ctrl+K jump field, mute, and alert count, the page, and a compact status bar. The inspector stays closed until a row is selected. The overview is a full-width grid: characters, system status, stat tiles, live intel, and recent sessions.
