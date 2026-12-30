# Task for Claude: Hankyu TUI design

Hankyu is a tiny Rust server dashboard: ratatui + crossterm, reads /proc,
one binary, no database, no slop. Muse owns logic and review; the user
is product owner and tests on a Steam Deck. All code/comments in English.

Your job: UI only. Do not change metric collection or history format.

Design:
- Grafana-style panels, black background.
- Charts in green (CPU) and orange (RAM/network). No rainbow palette.
- Tabs: Dashboard, Statistics, Uptime, Network. Tab key and 1-4 switch.
- Statistics range: week / month / year / all time, key r cycles.
- Numbers: dot decimals only, short form (1.5 GiB, 320 KiB), never
  long digit strings, never comma decimals.
- Steam Deck friendly: readable at 1280x800, works in a plain terminal,
  no mouse required, q/Esc quits.
- Panels: CPU gauge+sparkline, RAM gauge+sparkline, load, uptime,
  network download/upload totals and rate, disk usage.

Deliver: changed UI code, cargo build output, terminal screenshot notes.
Muse reviews before merge.
