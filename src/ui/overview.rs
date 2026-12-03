use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Gauge, Paragraph, Row, Sparkline, Table, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::model::ScanStatus;
use crate::ui::{generation_color, health_color, pressure_color, usage_color, ACCENT, BORDER_DIM};
use crate::util::{format_bytes, format_bytes_rate, format_duration, truncate_middle};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(10), // Top: CPU + System/Net + Disks
            Constraint::Length(9),  // Mid: Memory + Battery (color-coded) + BIOS summary
            Constraint::Min(8),     // Bottom: Top Processes + Largest Files
        ])
        .split(area);

    render_top_row(frame, app, rows[0]);
    render_mid_row(frame, app, rows[1]);
    render_bottom_row(frame, app, rows[2]);
}

fn render_top_row(frame: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(42),
            Constraint::Percentage(30),
            Constraint::Percentage(28),
        ])
        .split(area);

    // 1. CPU Usage + Sparkline
    let cpu = app.snapshot.global_cpu_percent as f64;
    let cpu_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_DIM))
        .title(Span::styled(
            format!(
                " CPU Usage ({:.1}% · {}C/{}T) ",
                cpu, app.snapshot.physical_cores, app.snapshot.logical_cores
            ),
            Style::default().fg(usage_color(cpu)).add_modifier(Modifier::BOLD),
        ));
    let cpu_inner = cpu_block.inner(cols[0]);
    frame.render_widget(cpu_block, cols[0]);

    let cpu_parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(2), Constraint::Min(3)])
        .split(cpu_inner);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_middle(&app.snapshot.cpu_brand, cpu_inner.width.saturating_sub(1) as usize),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        ))),
        cpu_parts[0],
    );

    let gauge = Gauge::default()
        .gauge_style(Style::default().fg(usage_color(cpu)).bg(Color::Rgb(30, 34, 42)))
        .percent(cpu.round().clamp(0.0, 100.0) as u16)
        .label(format!("{:.1}% Utilization", cpu));
    frame.render_widget(gauge, cpu_parts[1]);

    let spark = Sparkline::default()
        .data(&app.snapshot.cpu_history)
        .max(100)
        .style(Style::default().fg(ACCENT));
    frame.render_widget(spark, cpu_parts[2]);

    // 2. System & Network Telemetry
    let sys_lines = vec![
        kv("OS / Kernel", format!("{} {} ({})", app.snapshot.os_name, app.snapshot.os_version, app.snapshot.kernel_version)),
        kv("Uptime", format_duration(app.snapshot.uptime_secs)),
        kv(
            "Load Avg",
            format!(
                "{:.2}, {:.2}, {:.2}",
                app.snapshot.load_avg.0, app.snapshot.load_avg.1, app.snapshot.load_avg.2
            ),
        ),
        kv(
            "Processes",
            format!(
                "{} total ({} running)",
                app.snapshot.total_processes, app.snapshot.running_processes
            ),
        ),
        kv(
            "Net Down / Up",
            format!(
                "↓ {}  ↑ {}",
                format_bytes_rate(app.snapshot.net_rx_bytes_per_sec),
                format_bytes_rate(app.snapshot.net_tx_bytes_per_sec)
            ),
        ),
        kv(
            "Net Totals",
            format!(
                "RX {} · TX {}",
                format_bytes(app.snapshot.net_rx_total),
                format_bytes(app.snapshot.net_tx_total)
            ),
        ),
    ];
    let sys_p = Paragraph::new(sys_lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " System & Network ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(sys_p, cols[1]);

    // 3. Storage Volumes
    let mut disk_lines: Vec<Line> = Vec::new();
    for d in app.snapshot.disks.iter().take(6) {
        let used = d.total_bytes.saturating_sub(d.available_bytes);
        let pct = if d.total_bytes > 0 {
            (used as f64 / d.total_bytes as f64) * 100.0
        } else {
            0.0
        };
        disk_lines.push(Line::from(vec![
            Span::styled(
                format!("{:<10} ", truncate_middle(&d.mount_point, 10)),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{:>4.0}% ", pct),
                Style::default().fg(usage_color(pct)).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}/{}", format_bytes(used), format_bytes(d.total_bytes)),
                Style::default().fg(Color::Gray),
            ),
        ]));
    }
    if disk_lines.is_empty() {
        disk_lines.push(Line::from("No mounted volumes detected"));
    }
    let disk_p = Paragraph::new(disk_lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Storage Volumes ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(disk_p, cols[2]);
}

fn render_mid_row(frame: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(36),
            Constraint::Percentage(34),
            Constraint::Percentage(30),
        ])
        .split(area);

    // 1. Internal Memory Summary
    let mem_pct = if app.memory.total_bytes > 0 {
        (app.memory.used_bytes as f64 / app.memory.total_bytes as f64) * 100.0
    } else {
        0.0
    };
    let mem_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_DIM))
        .title(Span::styled(
            format!(" Internal Memory ({:.1}%) ", mem_pct),
            Style::default()
                .fg(usage_color(mem_pct))
                .add_modifier(Modifier::BOLD),
        ));
    let mem_inner = mem_block.inner(cols[0]);
    frame.render_widget(mem_block, cols[0]);

    let mem_parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(3)])
        .split(mem_inner);

    let mem_gauge = Gauge::default()
        .gauge_style(
            Style::default()
                .fg(usage_color(mem_pct))
                .bg(Color::Rgb(30, 34, 42)),
        )
        .percent(mem_pct.round().clamp(0.0, 100.0) as u16)
        .label(format!(
            "{} / {} used",
            format_bytes(app.memory.used_bytes),
            format_bytes(app.memory.total_bytes)
        ));
    frame.render_widget(mem_gauge, mem_parts[0]);

    let mut mem_lines = vec![
        Line::from(vec![
            Span::styled("Pressure: ", Style::default().fg(Color::Gray)),
            Span::styled(
                &app.memory.pressure_label,
                Style::default()
                    .fg(pressure_color(&app.memory.pressure_label))
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        kv(
            "Available / Free",
            format!(
                "{} / {}",
                format_bytes(app.memory.available_bytes),
                format_bytes(app.memory.free_bytes)
            ),
        ),
        kv(
            "Swap Used",
            format!(
                "{} / {}",
                format_bytes(app.memory.swap_used_bytes),
                format_bytes(app.memory.swap_total_bytes)
            ),
        ),
    ];
    if let Some(mod0) = app.memory.modules.first() {
        mem_lines.push(kv(
            "Hardware",
            format!("{} {} ({})", mod0.size, mod0.mem_type, mod0.manufacturer),
        ));
    }
    frame.render_widget(Paragraph::new(mem_lines), mem_parts[1]);

    // 2. Color-Coded Battery Health, Condition & Generation
    let bat_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_DIM))
        .title(Span::styled(
            " Battery Health & Generation ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));

    let bat_lines = if let Some(b) = app.battery.batteries.first() {
        let hc = health_color(b.health_level);
        let gc = generation_color(b.generation_tier);
        vec![
            Line::from(vec![
                Span::styled("Charge:    ", Style::default().fg(Color::Gray)),
                Span::styled(
                    b.charge_percent
                        .map(|c| format!("{:.0}%", c))
                        .unwrap_or_else(|| "N/A".into()),
                    Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!(" · {}", b.state), Style::default().fg(Color::Cyan)),
            ]),
            Line::from(vec![
                Span::styled("Health:    ", Style::default().fg(Color::Gray)),
                Span::styled(
                    format!(
                        "{} ({})",
                        b.health_percent
                            .map(|h| format!("{:.1}%", h))
                            .unwrap_or_else(|| "N/A".into()),
                        b.health_level.label()
                    ),
                    Style::default().fg(hc).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Condition: ", Style::default().fg(Color::Gray)),
                Span::styled(
                    &b.condition_raw,
                    Style::default().fg(hc).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    b.cycle_count
                        .map(|c| format!(" · {} cycles", c))
                        .unwrap_or_default(),
                    Style::default().fg(Color::Gray),
                ),
            ]),
            Line::from(vec![
                Span::styled("Gen / Age: ", Style::default().fg(Color::Gray)),
                Span::styled(
                    truncate_middle(&b.generation_label, 34),
                    Style::default().fg(gc).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Tier:      ", Style::default().fg(Color::Gray)),
                Span::styled(b.generation_tier.label(), Style::default().fg(gc)),
            ]),
        ]
    } else {
        vec![
            Line::from(vec![
                Span::styled("Status:    ", Style::default().fg(Color::Gray)),
                Span::styled(
                    "AC Power / Desktop (No Battery)",
                    Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(Span::styled(
                &app.battery.note,
                Style::default().fg(Color::Gray),
            )),
            kv("Power Src", app.battery.power_source.clone()),
        ]
    };
    frame.render_widget(
        Paragraph::new(bat_lines).block(bat_block).wrap(Wrap { trim: true }),
        cols[1],
    );

    // 3. Device BIOS Summary
    let bios_lines = vec![
        kv("Device", format!("{} ({})", app.bios.product_name, app.bios.model_identifier)),
        kv("BIOS/FW", truncate_middle(&app.bios.bios_version, 24)),
        kv("Boot Mode", truncate_middle(&app.bios.boot_mode, 24)),
        kv("Security", truncate_middle(&app.bios.security_status, 24)),
        kv("FW Date", truncate_middle(&app.bios.bios_date, 24)),
    ];
    let bios_p = Paragraph::new(bios_lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Device BIOS & Firmware ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(bios_p, cols[2]);
}

fn render_bottom_row(frame: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    // Top Processes
    let proc_rows: Vec<Row> = app
        .snapshot
        .processes
        .iter()
        .take(12)
        .map(|p| {
            Row::new(vec![
                Cell::from(p.pid.to_string()).style(Style::default().fg(Color::Gray)),
                Cell::from(truncate_middle(&p.name, 22)).style(Style::default().fg(Color::White)),
                Cell::from(format!("{:>5.1}%", p.cpu_percent))
                    .style(Style::default().fg(usage_color(p.cpu_percent as f64))),
                Cell::from(format_bytes(p.memory_bytes)).style(Style::default().fg(Color::Cyan)),
            ])
        })
        .collect();

    let proc_table = Table::new(
        proc_rows,
        [
            Constraint::Length(7),
            Constraint::Min(14),
            Constraint::Length(8),
            Constraint::Length(10),
        ],
    )
    .header(
        Row::new(vec!["PID", "Process", "CPU", "Memory"])
            .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                format!(" Top Processes (Tab 2 for full list · {}) ", app.process_sort.label()),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(proc_table, cols[0]);

    // Largest Files
    let scan_title = match &app.files.status {
        ScanStatus::Scanning { files_seen, .. } => {
            format!(" Largest Files (Scanning {} files...) ", files_seen)
        }
        _ => format!(
            " Largest Files in {} (Tab 4) ",
            truncate_middle(&app.files.root.to_string_lossy(), 24)
        ),
    };

    let mut sorted = app.files.entries.clone();
    sorted.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    let file_rows: Vec<Row> = sorted
        .iter()
        .take(12)
        .map(|f| {
            let pct = if app.files.total_bytes > 0 {
                (f.size_bytes as f64 / app.files.total_bytes as f64) * 100.0
            } else {
                0.0
            };
            Row::new(vec![
                Cell::from(format_bytes(f.size_bytes))
                    .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
                Cell::from(format!("{:>4.1}%", pct)).style(Style::default().fg(Color::Gray)),
                Cell::from(truncate_middle(&f.name, 26)).style(Style::default().fg(Color::White)),
            ])
        })
        .collect();

    let file_table = Table::new(
        file_rows,
        [
            Constraint::Length(10),
            Constraint::Length(6),
            Constraint::Min(14),
        ],
    )
    .header(
        Row::new(vec!["Size", "Share", "File Name"])
            .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                scan_title,
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(file_table, cols[1]);
}

fn kv(label: &str, value: String) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{:<13}", format!("{}:", label)), Style::default().fg(Color::Gray)),
        Span::styled(value, Style::default().fg(Color::White)),
    ])
}
