pub mod battery;
pub mod bios;
pub mod files;
pub mod memory;
pub mod overview;
pub mod processes;

use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Tabs, Wrap};
use ratatui::Frame;

use crate::app::{App, InputMode};
use crate::model::{BatteryGenTier, BatteryHealthLevel, Tab};
use crate::util::{format_bytes, format_duration};

pub const ACCENT: Color = Color::Cyan;
pub const BORDER_DIM: Color = Color::DarkGray;
pub const BG_BAR: Color = Color::Rgb(24, 30, 42);

pub fn usage_color(pct: f64) -> Color {
    if pct >= 85.0 {
        Color::Red
    } else if pct >= 60.0 {
        Color::Yellow
    } else {
        Color::Green
    }
}

pub fn health_color(level: BatteryHealthLevel) -> Color {
    match level {
        BatteryHealthLevel::Excellent => Color::LightGreen,
        BatteryHealthLevel::Good => Color::Green,
        BatteryHealthLevel::Fair => Color::Yellow,
        BatteryHealthLevel::Poor => Color::LightRed,
        BatteryHealthLevel::Critical => Color::Red,
        BatteryHealthLevel::NoBattery => Color::Cyan,
        BatteryHealthLevel::Unknown => Color::Gray,
    }
}

pub fn generation_color(tier: BatteryGenTier) -> Color {
    match tier {
        BatteryGenTier::CurrentGen => Color::LightGreen,
        BatteryGenTier::RecentGen => Color::Cyan,
        BatteryGenTier::AgingGen => Color::Yellow,
        BatteryGenTier::LegacyGen => Color::Red,
        BatteryGenTier::Unknown => Color::Gray,
    }
}

pub fn pressure_color(label: &str) -> Color {
    let l = label.to_ascii_lowercase();
    if l.contains("critical") || l.contains("high") {
        Color::Red
    } else if l.contains("warning") || l.contains("elevated") {
        Color::Yellow
    } else {
        Color::Green
    }
}

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header / top telemetry bar
            Constraint::Length(3), // Tab bar
            Constraint::Min(10),   // Main content
            Constraint::Length(2), // Footer / keybindings
        ])
        .split(area);

    render_header(frame, app, chunks[0]);
    render_tabs(frame, app, chunks[1]);

    match app.active_tab {
        Tab::Overview => overview::render(frame, app, chunks[2]),
        Tab::Processes => processes::render(frame, app, chunks[2]),
        Tab::Memory => memory::render(frame, app, chunks[2]),
        Tab::Files => files::render(frame, app, chunks[2]),
        Tab::Bios => bios::render(frame, app, chunks[2]),
        Tab::Battery => battery::render(frame, app, chunks[2]),
    }

    render_footer(frame, app, chunks[3]);

    if app.show_help {
        render_help_modal(frame, area);
    } else if let Some((pid, name)) = &app.confirm_kill {
        render_kill_modal(frame, area, *pid, name);
    } else if app.input_mode != InputMode::Normal {
        render_input_modal(frame, area, app);
    }
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let cpu = app.snapshot.global_cpu_percent as f64;
    let mem_pct = if app.memory.total_bytes > 0 {
        (app.memory.used_bytes as f64 / app.memory.total_bytes as f64) * 100.0
    } else {
        0.0
    };

    let bat_span = if let Some(b) = app.battery.batteries.first() {
        let charge = b
            .charge_percent
            .map(|c| format!("{:.0}%", c))
            .unwrap_or_else(|| "?".into());
        let health = b
            .health_percent
            .map(|h| format!("{:.0}%", h))
            .unwrap_or_else(|| "?".into());
        Span::styled(
            format!(" BAT {} (Health {}) ", charge, health),
            Style::default()
                .fg(health_color(b.health_level))
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            " PWR: AC / Desktop ",
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )
    };

    let paused_badge = if app.paused {
        Span::styled(
            " [PAUSED] ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(" LIVE ", Style::default().fg(Color::Black).bg(Color::Green).add_modifier(Modifier::BOLD))
    };

    let line = Line::from(vec![
        Span::styled(
            " TASKMAN ",
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        paused_badge,
        Span::styled(
            format!(
                " {} ({} {})  Up {} ",
                app.snapshot.hostname,
                app.snapshot.os_name,
                app.snapshot.arch,
                format_duration(app.snapshot.uptime_secs)
            ),
            Style::default().fg(Color::White),
        ),
        Span::raw("│ "),
        Span::styled(
            format!("CPU {:5.1}%", cpu),
            Style::default()
                .fg(usage_color(cpu))
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" │ "),
        Span::styled(
            format!(
                "MEM {}/{} ({:.0}%)",
                format_bytes(app.memory.used_bytes),
                format_bytes(app.memory.total_bytes),
                mem_pct
            ),
            Style::default()
                .fg(usage_color(mem_pct))
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" │"),
        bat_span,
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_DIM))
        .style(Style::default().bg(BG_BAR));
    let widget = Paragraph::new(line).block(block);
    frame.render_widget(widget, area);
}

fn render_tabs(frame: &mut Frame, app: &App, area: Rect) {
    let titles: Vec<Line> = Tab::ALL
        .iter()
        .map(|t| {
            let s = t.title();
            if *t == app.active_tab {
                Line::from(Span::styled(
                    format!(" {} ", s),
                    Style::default()
                        .fg(Color::Black)
                        .bg(ACCENT)
                        .add_modifier(Modifier::BOLD),
                ))
            } else {
                Line::from(Span::styled(
                    format!(" {} ", s),
                    Style::default().fg(Color::Gray),
                ))
            }
        })
        .collect();

    let idx = Tab::ALL
        .iter()
        .position(|&t| t == app.active_tab)
        .unwrap_or(0);

    let tabs = Tabs::new(titles)
        .select(idx)
        .divider(Span::styled("│", Style::default().fg(BORDER_DIM)))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " System Monitor & Diagnostics ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        );
    frame.render_widget(tabs, area);
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = Vec::new();
    if let Some((msg, is_err, _)) = &app.status_banner {
        lines.push(Line::from(Span::styled(
            format!(" {} ", msg),
            Style::default()
                .fg(Color::Black)
                .bg(if *is_err { Color::Red } else { Color::Green })
                .add_modifier(Modifier::BOLD),
        )));
    } else {
        let context_keys = match app.active_tab {
            Tab::Overview => "1-6:Switch Tab  Tab/←→:Next/Prev  Space:Pause  r:Refresh  ?:Help  q:Quit",
            Tab::Processes => "↑↓/jk:Select  s:Sort  /:Filter  k:End Task  Space:Pause  ?:Help  q:Quit",
            Tab::Memory => "1-6:Switch Tab  r:Refresh  Space:Pause  ?:Help  q:Quit",
            Tab::Files => "↑↓/jk:Select  Enter:Open Dir  Backspace:Up  p:Path  ~:Home  h:Hidden  s:Sort  /:Filter  r:Rescan",
            Tab::Bios => "x:Toggle Serial/UUID Mask  r:Refresh  1-6:Switch Tab  ?:Help  q:Quit",
            Tab::Battery => "x:Toggle Serial Mask  r:Refresh  1-6:Switch Tab  ?:Help  q:Quit",
        };
        lines.push(Line::from(Span::styled(
            format!(" {}", context_keys),
            Style::default().fg(Color::Gray),
        )));
    }

    let p = Paragraph::new(lines).style(Style::default().bg(Color::Reset));
    frame.render_widget(p, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn render_help_modal(frame: &mut Frame, area: Rect) {
    let popup = centered_rect(70, 72, area);
    frame.render_widget(Clear, popup);

    let text = vec![
        Line::from(Span::styled(
            "TASKMAN — Linux & macOS Task Manager",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled("Global Controls", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))),
        Line::from("  1 - 6 / Tab / ← →   Switch between tabs"),
        Line::from("  Space               Pause / resume live telemetry"),
        Line::from("  r                   Force immediate refresh (or rescan files)"),
        Line::from("  ?                   Toggle this help window"),
        Line::from("  q / Ctrl+C          Quit"),
        Line::from(""),
        Line::from(Span::styled("Processes Tab (2)", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))),
        Line::from("  ↑↓ / j k / PgUpDn   Navigate process list"),
        Line::from("  s                   Cycle sort (CPU % -> Memory -> PID -> Name)"),
        Line::from("  /                   Filter processes by name, PID, or command"),
        Line::from("  k                   End selected process (with confirmation)"),
        Line::from(""),
        Line::from(Span::styled("Files by Size Tab (4)", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))),
        Line::from("  s                   Cycle sort (Largest -> Smallest -> Name -> Modified)"),
        Line::from("  p                   Enter custom folder path to scan"),
        Line::from("  ~                   Jump to Home directory"),
        Line::from("  Enter / Backspace   Scan parent folder of selected file / go up"),
        Line::from("  h                   Toggle hidden dotfiles"),
        Line::from("  /                   Filter scanned files"),
        Line::from(""),
        Line::from(Span::styled("BIOS & Battery Tabs (5, 6)", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))),
        Line::from("  x                   Mask / unmask serial numbers and hardware UUID"),
        Line::from(""),
        Line::from(Span::styled("Press Esc, ?, or Enter to close", Style::default().fg(Color::DarkGray))),
    ];

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .title(Span::styled(" Help ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)));
    let p = Paragraph::new(text).block(block).wrap(Wrap { trim: false });
    frame.render_widget(p, popup);
}

fn render_kill_modal(frame: &mut Frame, area: Rect, pid: u32, name: &str) {
    let popup = centered_rect(54, 28, area);
    frame.render_widget(Clear, popup);

    let text = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("End process '{}' (PID {})?", name, pid),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  [y / Enter] ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::raw("Send SIGTERM (graceful)"),
        ]),
        Line::from(vec![
            Span::styled("  [K]         ", Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
            Span::raw("Send SIGKILL (force terminate)"),
        ]),
        Line::from(vec![
            Span::styled("  [n / Esc]   ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::raw("Cancel"),
        ]),
    ];

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Red))
        .title(Span::styled(" End Task ", Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)));
    let p = Paragraph::new(text)
        .block(block)
        .alignment(Alignment::Left)
        .wrap(Wrap { trim: false });
    frame.render_widget(p, popup);
}

fn render_input_modal(frame: &mut Frame, area: Rect, app: &App) {
    let popup = centered_rect(64, 22, area);
    frame.render_widget(Clear, popup);

    let (title, val, hint) = match app.input_mode {
        InputMode::ProcessFilter => (
            " Filter Processes (name, PID, or command) ",
            app.process_filter.as_str(),
            "Type to filter live. Enter to apply, Esc to clear.",
        ),
        InputMode::FileFilter => (
            " Filter Scanned Files ",
            app.file_filter.as_str(),
            "Type to filter live. Enter to apply, Esc to clear.",
        ),
        InputMode::PathPrompt => (
            " Scan Directory Path ",
            app.path_input.as_str(),
            "Enter path (supports ~), press Enter to scan, Esc to cancel.",
        ),
        InputMode::Normal => ("", "", ""),
    };

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(" > ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(val, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::styled("█", Style::default().fg(ACCENT)),
        ]),
        Line::from(""),
        Line::from(Span::styled(format!(" {}", hint), Style::default().fg(Color::Gray))),
    ];

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT))
        .title(Span::styled(title, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)));
    frame.render_widget(Paragraph::new(text).block(block), popup);
}
