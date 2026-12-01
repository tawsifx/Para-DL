# Design System

## Direction

Broadcast Engineering Patchbay & Oscilloscope Rack (`seed:c8f4eb9b4fda6fed`). Treats `paraDL` like a 16-channel studio rack: machined anodized-steel ground (`#eceef2`) paired with deep graphite instrument bays (`#15171c`) and signal-emerald/amber indicators.

## Tokens

### Palette
- `--ground`: `#eceef2` (main page surface)
- `--plate`: `#e2e5eb` (elevated table headers, inline code pills, secondary buttons)
- `--hairline`: `#c5cbd6` (1px machined rules)
- `--ink`: `#14161a` (primary text)
- `--ink-muted`: `#464c57` (secondary text)
- `--rack`: `#15171c` (instrument bay, install terminal, route patchbay, verify strip)
- `--rack-surface`: `#1e2128` (rack controls)
- `--rack-border`: `#2d323e` (rack hairlines)
- `--rack-ink`: `#f4f5f7` (primary ink on dark bays)
- `--rack-muted`: `#a3aab8` (secondary ink on dark bays)
- `--emerald`: `#10b981` (locked channel, active tab, verified status)
- `--amber`: `#f59e0b` (p90 watchdog socket cycling)
- `--red`: `#ef4444` (throttled channel state)

### Typography
- Display: `Bricolage Grotesque` (600, 700, 800), `-0.03em` tracking on hero display
- Body: `Hanken Grotesk` (400, 500, 600), `1rem`, `1.6` line-height, `60–65ch` measure
- Mono / Telemetry: `JetBrains Mono` (400, 500, 600), `font-variant-numeric: tabular-nums`

### Radii & Spacing
- `--radius`: `6px` (containers), `4px` (pills, buttons, code blocks), `2px` (meter tracks)
- Section vertical rhythm: `4rem` block padding with `1px` machined top divider
