use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Gauge, Paragraph, Row, Sparkline, Table};
use ratatui::Frame;

use crate::app::App;
use crate::ui::{pressure_color, usage_color, ACCENT, BORDER_DIM};
use crate::util::{format_bytes, truncate_middle};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7),  // RAM + Swap gauges & Sparkline
            Constraint::Length(12), // Internal Breakdown + Hardware Modules
            Constraint::Min(7),     // Top Memory Consumers
        ])
        .split(area);

    render_top_gauges(frame, app, rows[0]);
    render_details_and_modules(frame, app, rows[1]);
    render_top_consumers(frame, app, rows[2]);
}

fn render_top_gauges(frame: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
        .split(area);

    let total = app.memory.total_bytes;
    let used = app.memory.used_bytes;
    let ram_pct = if total > 0 {
        (used as f64 / total as f64) * 100.0
    } else {
        0.0
    };

    let swap_total = app.memory.swap_total_bytes;
    let swap_used = app.memory.swap_used_bytes;
    let swap_pct = if swap_total > 0 {
        (swap_used as f64 / swap_total as f64) * 100.0
    } else {
        0.0
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_DIM))
        .title(Span::styled(
            format!(
                " Physical RAM & Swap (Page size: {} B) ",
                app.memory.page_size_bytes
            ),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(cols[0]);
    frame.render_widget(block, cols[0]);

    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(1),
        ])
        .split(inner);

    frame.render_widget(
        Gauge::default()
            .gauge_style(Style::default().fg(usage_color(ram_pct)).bg(Color::Rgb(30, 34, 42)))
            .percent(ram_pct.round().clamp(0.0, 100.0) as u16)
            .label(format!(
                "RAM: {} / {} ({:.1}%)",
                format_bytes(used),
                format_bytes(total),
                ram_pct
            )),
        parts[0],
    );

    frame.render_widget(
        Gauge::default()
            .gauge_style(Style::default().fg(usage_color(swap_pct)).bg(Color::Rgb(30, 34, 42)))
            .percent(swap_pct.round().clamp(0.0, 100.0) as u16)
            .label(if swap_total > 0 {
                format!(
                    "Swap: {} / {} ({:.1}%)",
                    format_bytes(swap_used),
                    format_bytes(swap_total),
                    swap_pct
                )
            } else {
                "Swap: Disabled / 0 B".to_string()
            }),
        parts[1],
    );

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Pressure: ", Style::default().fg(Color::Gray)),
            Span::styled(
                &app.memory.pressure_label,
                Style::default()
                    .fg(pressure_color(&app.memory.pressure_label))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if app.memory.architecture_note.is_empty() {
                    "".to_string()
                } else {
                    format!("  │  {}", app.memory.architecture_note)
                },
                Style::default().fg(Color::Gray),
            ),
        ])),
        parts[2],
    );

    let spark = Sparkline::default()
        .data(&app.memory.memory_history)
        .max(100)
        .style(Style::default().fg(Color::Magenta))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " Memory Utilization History (60 ticks) ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        );
    frame.render_widget(spark, cols[1]);
}

fn render_details_and_modules(frame: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    let opt_bytes = |v: Option<u64>| v.map(format_bytes).unwrap_or_else(|| "N/A".to_string());
    let opt_count = |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or_else(|| "N/A".to_string());

    let breakdown_rows = vec![
        row2("Total Installed", format_bytes(app.memory.total_bytes), Color::White),
        row2("Used", format_bytes(app.memory.used_bytes), usage_color(
            if app.memory.total_bytes > 0 {
                (app.memory.used_bytes as f64 / app.memory.total_bytes as f64) * 100.0
            } else { 0.0 }
        )),
        row2("Available", format_bytes(app.memory.available_bytes), Color::Green),
        row2("Free (Unallocated)", format_bytes(app.memory.free_bytes), Color::Green),
        row2("Active", opt_bytes(app.memory.active_bytes), Color::Cyan),
        row2("Inactive", opt_bytes(app.memory.inactive_bytes), Color::Gray),
        row2("Wired / Kernel Slab", opt_bytes(app.memory.wired_or_kernel_bytes), Color::Yellow),
        row2("Compressed", opt_bytes(app.memory.compressed_bytes), Color::Magenta),
        row2("File Cache / Buffers", opt_bytes(app.memory.cached_or_buffers_bytes), Color::Blue),
        row2("Purgeable / Reclaim", opt_bytes(app.memory.purgeable_or_reclaimable_bytes), Color::Gray),
        row2("Page-ins / Page-outs", format!("{} / {}", opt_count(app.memory.page_ins), opt_count(app.memory.page_outs)), Color::Gray),
    ];

    let breakdown = Table::new(
        breakdown_rows,
        [Constraint::Length(24), Constraint::Min(18)],
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Internal Memory Segments ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(breakdown, cols[0]);

    let mod_rows: Vec<Row> = if app.memory.modules.is_empty() {
        vec![Row::new(vec![
            Cell::from("Hardware DIMM details require dmidecode/root on some Linux systems")
                .style(Style::default().fg(Color::Gray)),
        ])]
    } else {
        app.memory
            .modules
            .iter()
            .map(|m| {
                Row::new(vec![
                    Cell::from(truncate_middle(&m.slot, 18)).style(Style::default().fg(Color::White)),
                    Cell::from(m.size.clone()).style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                    Cell::from(m.mem_type.clone()).style(Style::default().fg(Color::Yellow)),
                    Cell::from(if m.speed.is_empty() { "-".into() } else { m.speed.clone() })
                        .style(Style::default().fg(Color::Gray)),
                    Cell::from(m.manufacturer.clone()).style(Style::default().fg(Color::Green)),
                ])
            })
            .collect()
    };

    let widths = if app.memory.modules.is_empty() {
        vec![Constraint::Min(20)]
    } else {
        vec![
            Constraint::Length(18),
            Constraint::Length(9),
            Constraint::Length(9),
            Constraint::Length(10),
            Constraint::Min(10),
        ]
    };

    let mod_table = Table::new(mod_rows, widths)
        .header(if app.memory.modules.is_empty() {
            Row::new(vec!["Note"]).style(Style::default().fg(ACCENT))
        } else {
            Row::new(vec!["Slot / Bank", "Size", "Type", "Speed", "Vendor"])
                .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " Hardware Memory Modules (DIMM / Unified) ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        );
    frame.render_widget(mod_table, cols[1]);
}

fn render_top_consumers(frame: &mut Frame, app: &App, area: Rect) {
    let mut by_mem = app.snapshot.processes.clone();
    by_mem.sort_by(|a, b| b.memory_bytes.cmp(&a.memory_bytes));

    let rows: Vec<Row> = by_mem
        .iter()
        .take(15)
        .map(|p| {
            let pct = if app.memory.total_bytes > 0 {
                (p.memory_bytes as f64 / app.memory.total_bytes as f64) * 100.0
            } else {
                0.0
            };
            Row::new(vec![
                Cell::from(format!("{:>6}", p.pid)).style(Style::default().fg(Color::Gray)),
                Cell::from(truncate_middle(&p.name, 26)).style(Style::default().fg(Color::White)),
                Cell::from(format_bytes(p.memory_bytes))
                    .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Cell::from(format!("{:>5.1}%", pct)).style(Style::default().fg(usage_color(pct))),
                Cell::from(format_bytes(p.virtual_bytes)).style(Style::default().fg(Color::Gray)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(8),
            Constraint::Min(22),
            Constraint::Length(12),
            Constraint::Length(8),
            Constraint::Length(12),
        ],
    )
    .header(
        Row::new(vec!["PID", "Process", "Resident RAM", "RAM %", "Virtual"])
            .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Top Memory Consumers ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(table, area);
}

fn row2(label: &str, val: String, val_color: Color) -> Row<'static> {
    Row::new(vec![
        Cell::from(label.to_string()).style(Style::default().fg(Color::Gray)),
        Cell::from(val).style(Style::default().fg(val_color).add_modifier(Modifier::BOLD)),
    ])
}
