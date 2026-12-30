# Task for Claude: Hankyu server dashboard app

Hankyu is a tiny Rust server dashboard: ratatui + crossterm TUI,
reads /proc directly, one binary, no database, no agents, no slop.
Muse owns logic and review; the user is product owner and tests on a
Steam Deck. All code and comments in English.

Your job: UI improvement and turning it into a proper server dashboard
app. Do not change metric collection (/proc parsing) or the history
CSV format (~/.local/share/hankyu/history.csv, one sample per minute:
timestamp,cpu,mem,rx,tx).

Current state: tabs Dashboard / Statistics / Uptime / Network
(Tab or 1-4), statistics range week/month/year/all (r), CPU and RAM
gauges with sparkline history, load average, uptime, network totals.

Design direction:
- Grafana-style panels, black background, dense but readable.
- Charts green for CPU, orange for RAM and network. No rainbow.
- Numbers: dot decimals only, short units (1.5 GiB, 320 KiB),
  never comma decimals, never long digit strings.
- Steam Deck friendly: readable at 1280x800, no mouse required,
  q/Esc quits, works in a plain terminal over SSH.

Build the dashboard app:
1. Dashboard tab: CPU per-core mini bars, RAM and swap, load,
   uptime, disk usage per mount, network rate (down/up per second),
   temperature sensors if present (/sys/class/hwmon), top processes
   by CPU and memory.
2. Statistics tab: history charts for the selected range
   (week/month/year/all) drawn from the CSV, averages and peaks,
   total download/upload for the range.
3. Uptime tab: uptime, boot time, load history, service status
   placeholders with a clean layout.
4. Network tab: per-interface totals and rates, sparklines.
5. Alerts row: highlight panels in orange/red when CPU, RAM or disk
   cross thresholds (90 percent), calm otherwise.
6. Config file ~/.config/hankyu/config.toml for thresholds, refresh
   interval and which panels show. Sensible defaults, no config
   required to run.
7. Keep it one binary, dependencies only ratatui + crossterm
   (toml parsing by hand or a tiny crate if justified).

Deliver: changed code, cargo build --release output, binary size,
terminal screenshot notes for each tab. Muse reviews before merge.
