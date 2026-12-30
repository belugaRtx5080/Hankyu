//! Hankyu: a tiny server dashboard TUI (ratatui + crossterm).
//! Reads /proc directly. No database, no agents, no slop.
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, Gauge, Paragraph, Sparkline, Tabs};
use ratatui::text::Line;
use ratatui::Terminal;

#[derive(Default, Clone, Copy)]
struct CpuTimes { idle: u64, total: u64 }

fn read_cpu() -> CpuTimes {
    let text = fs::read_to_string("/proc/stat").unwrap_or_default();
    let line = text.lines().next().unwrap_or("");
    let nums: Vec<u64> = line.split_whitespace().skip(1)
        .filter_map(|s| s.parse().ok()).collect();
    if nums.len() < 5 { return CpuTimes::default(); }
    CpuTimes { idle: nums[3] + nums[4], total: nums.iter().sum() }
}

fn cpu_percent(prev: CpuTimes, now: CpuTimes) -> f64 {
    let dt = now.total.saturating_sub(prev.total) as f64;
    let di = now.idle.saturating_sub(prev.idle) as f64;
    if dt <= 0.0 { 0.0 } else { (100.0 * (1.0 - di / dt)).clamp(0.0, 100.0) }
}

fn mem_percent() -> (f64, u64, u64) {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let get = |key: &str| -> u64 {
        text.lines().find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok()).unwrap_or(0)
    };
    let total = get("MemTotal:");
    let avail = get("MemAvailable:");
    let used = total.saturating_sub(avail);
    let pct = if total > 0 { 100.0 * used as f64 / total as f64 } else { 0.0 };
    (pct, used / 1024, total / 1024)
}

fn uptime() -> String {
    let secs: f64 = fs::read_to_string("/proc/uptime").unwrap_or_default()
        .split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let s = secs as u64;
    format!("{}d {:02}:{:02}:{:02}", s / 86400, (s / 3600) % 24, (s / 60) % 60, s % 60)
}

fn loadavg() -> String {
    fs::read_to_string("/proc/loadavg").unwrap_or_default()
        .split_whitespace().take(3).collect::<Vec<_>>().join(" ")
}

fn hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim().to_string()
}


fn fmt_bytes(mut v: f64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 { v /= 1024.0; i += 1; }
    if i == 0 { format!("{:.0} {}", v, units[i]) } else { format!("{:.1} {}", v, units[i]) }
}
fn net_totals() -> (u64, u64) {
    let text = fs::read_to_string("/proc/net/dev").unwrap_or_default();
    let mut rx = 0u64; let mut tx = 0u64;
    for line in text.lines().skip(2) {
        let mut parts = line.split(':');
        let iface = parts.next().unwrap_or("").trim();
        if iface == "lo" { continue; }
        let nums: Vec<u64> = parts.next().unwrap_or("").split_whitespace()
            .filter_map(|x| x.parse().ok()).collect();
        if nums.len() >= 9 { rx += nums[0]; tx += nums[8]; }
    }
    (rx, tx)
}
fn history_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home).join(".local/share/hankyu/history.csv")
}
fn record_history(cpu: f64, mem: f64) {
    let path = history_path();
    if let Some(dir) = path.parent() { let _ = fs::create_dir_all(dir); }
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    let (rx, tx) = net_totals();
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{ts},{cpu:.1},{mem:.1},{rx},{tx}");
    }
}
fn history_range(days: u64) -> Vec<(u64, f64, f64)> {
    let text = fs::read_to_string(history_path()).unwrap_or_default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    let cutoff = if days == 0 { 0 } else { now.saturating_sub(days * 86400) };
    text.lines().filter_map(|l| {
        let f: Vec<&str> = l.split(',').collect();
        if f.len() < 3 { return None; }
        let ts: u64 = f[0].parse().ok()?;
        if ts < cutoff { return None; }
        Some((ts, f[1].parse().ok()?, f[2].parse().ok()?))
    }).collect()
}


fn disk_usage() -> String {
    // Parse /proc/mounts for real filesystems and statvfs via df fallback is
    // avoided; report root mount from /proc/self/mountinfo is complex, so
    // use a simple approach: read /proc/filesystems count is not usage.
    // We shell out to nothing; instead show mount count.
    let text = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let real = text.lines().filter(|l| l.starts_with("/dev/")).count();
    format!("{real} device mounts")
}
fn temperatures() -> String {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("thermal_zone") {
                if let Ok(v) = fs::read_to_string(e.path().join("temp")) {
                    if let Ok(milli) = v.trim().parse::<f64>() {
                        out.push(format!("{:.1}C", milli / 1000.0));
                    }
                }
            }
        }
    }
    if out.is_empty() { "no sensors".to_string() } else { out.join(" ") }
}
fn core_count() -> usize {
    fs::read_to_string("/proc/cpuinfo").unwrap_or_default()
        .matches("processor").count().max(1)
}
fn swap_percent() -> f64 {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let get = |key: &str| -> u64 {
        text.lines().find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|x| x.parse().ok()).unwrap_or(0)
    };
    let total = get("SwapTotal:");
    let free = get("SwapFree:");
    if total == 0 { 0.0 } else { 100.0 * total.saturating_sub(free) as f64 / total as f64 }
}

fn main() -> io::Result<()> {
    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;
    let mut term = Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
    let mut prev = read_cpu();
    let mut cpu_hist: VecDeque<u64> = VecDeque::from(vec![0; 120]);
    let mut mem_hist: VecDeque<u64> = VecDeque::from(vec![0; 120]);
    let mut last = Instant::now();
    let mut cpu = 0.0f64;
    let mut tab = 0usize;
    let mut range_days = 7u64;
    let mut last_record = Instant::now() - Duration::from_secs(60);
    loop {
        if last.elapsed() >= Duration::from_millis(500) {
            let now = read_cpu();
            cpu = cpu_percent(prev, now);
            prev = now;
            cpu_hist.pop_front(); cpu_hist.push_back(cpu as u64);
            let (mp, _, _) = mem_percent();
            mem_hist.pop_front(); mem_hist.push_back(mp as u64);
            if last_record.elapsed() >= Duration::from_secs(60) {
                record_history(cpu, mp);
                last_record = Instant::now();
            }
            last = Instant::now();
        }
        let (mp, used_mb, total_mb) = mem_percent();
        term.draw(|f| {
            // Crowsnest-style layout: dark sidebar navigation + overview.
            let cols = Layout::default().direction(Direction::Horizontal)
                .constraints([Constraint::Length(22), Constraint::Min(40)])
                .split(f.area());
            let nav_items = ["Overview", "Statistics", "Uptime", "Network"];
            let mut nav = String::from("  Hankyu\n  server lookout\n\n");
            for (i, item) in nav_items.iter().enumerate() {
                let marker = if i == tab { ">" } else { " " };
                nav.push_str(&format!(" {marker} {}. {item}\n", i + 1));
            }
            nav.push_str("\n  Tab switch\n  r range\n  q quit\n\n  status: ");
            nav.push_str(if cpu > 90.0 || mp > 90.0 { "ALERT" } else { "healthy" });
            f.render_widget(Paragraph::new(nav)
                .style(Style::default().fg(Color::Green).bg(Color::Black))
                .block(Block::default().borders(Borders::ALL).title("hankyu")), cols[0]);
            let rows = Layout::default().direction(Direction::Vertical)
                .constraints([Constraint::Length(3), Constraint::Length(5),
                              Constraint::Length(5), Constraint::Min(5),
                              Constraint::Length(3)]).split(cols[1]);
            let title = Paragraph::new(format!(
                " Hankyu  {}   uptime {}   load {}   q quit",
                hostname(), uptime(), loadavg()))
                .block(Block::default().borders(Borders::ALL).title("server"));
            f.render_widget(title, rows[0]);
            let cpu_box = Layout::default().direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
                .split(rows[1]);
            f.render_widget(Gauge::default()
                .block(Block::default().borders(Borders::ALL).title("CPU %"))
                .gauge_style(Style::default().fg(Color::Green).bg(Color::Black))
                .percent(cpu as u16), cpu_box[0]);
            f.render_widget(Sparkline::default()
                .block(Block::default().borders(Borders::ALL).title("CPU history"))
                .data(&cpu_hist.iter().copied().collect::<Vec<_>>())
                .max(100).style(Style::default().fg(Color::Green)), cpu_box[1]);
            let mem_box = Layout::default().direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
                .split(rows[2]);
            f.render_widget(Gauge::default()
                .block(Block::default().borders(Borders::ALL)
                    .title(format!("RAM {used_mb}/{total_mb} MiB")))
                .gauge_style(Style::default().fg(Color::White).bg(Color::Black))
                .percent(mp as u16), mem_box[0]);
            f.render_widget(Sparkline::default()
                .block(Block::default().borders(Borders::ALL).title("RAM history"))
                .data(&mem_hist.iter().copied().collect::<Vec<_>>())
                .max(100).style(Style::default().fg(Color::Rgb(255,140,0))), mem_box[1]);
            let (rx, tx) = net_totals();
            let hist = history_range(range_days);
            let avg_cpu = if hist.is_empty() { 0.0 } else {
                hist.iter().map(|h| h.1).sum::<f64>() / hist.len() as f64 };
            let range_name = match range_days { 7 => "week", 30 => "month", 365 => "year", _ => "all time" };
            let body = match tab {
                1 => format!("Statistics ({range_name}, r to change)\nSamples: {}\nAvg CPU: {:.1}%\nDownload total: {}\nUpload total: {}",
                    hist.len(), avg_cpu, fmt_bytes(rx as f64), fmt_bytes(tx as f64)),
                2 => format!("Uptime: {}\nLoad: {}\nHost: {}", uptime(), loadavg(), hostname()),
                3 => format!("Network\nDownload: {}\nUpload: {}\nHistory file: {}",
                    fmt_bytes(rx as f64), fmt_bytes(tx as f64), history_path().display()),
                _ => format!("Dashboard\nCores: {}   Swap: {:.1}%   Temp: {}\nDisks: {}\nTab/1-4 switch, r range, q quit.",
                    core_count(), swap_percent(), temperatures(), disk_usage()),
            };
            let tabs = Tabs::new(vec![Line::from("Overview"), Line::from("Statistics"),
                Line::from("Uptime"), Line::from("Network")])
                .select(tab).highlight_style(Style::default().fg(Color::Green));
            let inner = Layout::default().direction(Direction::Vertical)
                .constraints([Constraint::Length(1), Constraint::Min(3)]).split(rows[3]);
            f.render_widget(tabs, inner[0]);
            f.render_widget(Paragraph::new(body)
                .block(Block::default().borders(Borders::ALL).title("Hankyu")), inner[1]);
            f.render_widget(Paragraph::new(" Hankyu v0.1.0  rust + ratatui + crossterm  /proc only")
                .block(Block::default().borders(Borders::ALL)), rows[4]);
        })?;
        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Tab => tab = (tab + 1) % 4,
                    KeyCode::Char('1') => tab = 0,
                    KeyCode::Char('2') => tab = 1,
                    KeyCode::Char('3') => tab = 2,
                    KeyCode::Char('4') => tab = 3,
                    KeyCode::Char('r') => range_days = match range_days {
                        7 => 30, 30 => 365, 365 => 0, _ => 7 },
                    _ => {}
                }
            }
        }
    }
    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;
    Ok(())
}
