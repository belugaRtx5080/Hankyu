# Task for ChatGPT: Hankyu helper review

Hankyu is a tiny Rust server dashboard (ratatui + crossterm, /proc only,
one binary). Muse owns logic and review; Claude owns UI; user tests on
a Steam Deck. All code/comments in English.

Your job: helper tasks only, no UI redesign.
1. Review history storage: CSV at ~/.local/share/Hankyu/history.csv,
   one sample per minute (timestamp,cpu,mem,rx,tx). Propose compaction
   for year/all-time ranges without a database.
2. Check /proc parsing edge cases: CPU times, meminfo, net/dev with
   many interfaces, containers, Steam Deck (SteamOS) specifics.
3. Suggest temperature sensor sources on Linux (/sys/class/hwmon,
   thermal zones) and safe fallbacks when absent.
4. Number formatting: dot decimals, short units B/KiB/MiB/GiB/TiB.

Deliver: short findings list with severity, no full rewrites.
Muse reviews everything.
