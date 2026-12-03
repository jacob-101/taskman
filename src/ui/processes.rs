use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table};
use ratatui::Frame;

use crate::app::App;
use crate::ui::{usage_color, ACCENT, BORDER_DIM};
use crate::util::{format_bytes, format_duration, truncate_middle};

pub fn render(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Filter / Sort / Stats bar
            Constraint::Min(8),    // Process table
            Constraint::Length(3), // Selected process command line
        ])
        .split(area);

    let filter_display = if app.process_filter.is_empty() {
        "(none — press / to filter)".to_string()
    } else {
        format!("'{}'", app.process_filter)
    };

    let info = Paragraph::new(Line::from(vec![
        Span::styled(" Showing: ", Style::default().fg(Color::Gray)),
        Span::styled(
            format!("{}", app.snapshot.processes.len()),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" / {} processes   ", app.snapshot.total_processes),
            Style::default().fg(Color::Gray),
        ),
        Span::styled("Sort: ", Style::default().fg(Color::Gray)),
        Span::styled(
            app.process_sort.label(),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled("   Filter: ", Style::default().fg(Color::Gray)),
        Span::styled(filter_display, Style::default().fg(Color::Yellow)),
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Processes (Windows Task Manager View) ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(info, chunks[0]);

    let rows: Vec<Row> = app
        .snapshot
        .processes
        .iter()
        .map(|p| {
            let cpu_col = usage_color(p.cpu_percent as f64);
            let mem_pct = if app.memory.total_bytes > 0 {
                (p.memory_bytes as f64 / app.memory.total_bytes as f64) * 100.0
            } else {
                0.0
            };
            Row::new(vec![
                Cell::from(format!("{:>6}", p.pid)).style(Style::default().fg(Color::Gray)),
                Cell::from(truncate_middle(&p.name, 26))
                    .style(Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
                Cell::from(truncate_middle(&p.status, 8)).style(Style::default().fg(Color::Gray)),
                Cell::from(format!("{:>6.1}%", p.cpu_percent)).style(Style::default().fg(cpu_col)),
                Cell::from(format!("{:>10}", format_bytes(p.memory_bytes)))
                    .style(Style::default().fg(Color::Cyan)),
                Cell::from(format!("{:>5.1}%", mem_pct))
                    .style(Style::default().fg(usage_color(mem_pct))),
                Cell::from(format!("{:>10}", format_bytes(p.disk_read_bytes)))
                    .style(Style::default().fg(Color::Gray)),
                Cell::from(format!("{:>10}", format_bytes(p.disk_written_bytes)))
                    .style(Style::default().fg(Color::Gray)),
                Cell::from(format_duration(p.run_time_secs)).style(Style::default().fg(Color::Gray)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(7),
            Constraint::Min(20),
            Constraint::Length(9),
            Constraint::Length(8),
            Constraint::Length(11),
            Constraint::Length(7),
            Constraint::Length(11),
            Constraint::Length(11),
            Constraint::Length(11),
        ],
    )
    .header(
        Row::new(vec![
            "PID", "Name", "Status", "CPU %", "Memory", "Mem %", "Disk Read", "Disk Write", "Runtime",
        ])
        .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .highlight_style(
        Style::default()
            .bg(Color::Rgb(35, 58, 78))
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▶ ")
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM)),
    );

    frame.render_stateful_widget(table, chunks[1], &mut app.proc_table_state);

    let cmd_line = if let Some(sel) = app.selected_process() {
        let cmd_text = if sel.cmd.is_empty() {
            sel.name.clone()
        } else {
            sel.cmd.clone()
        };
        Line::from(vec![
            Span::styled(
                format!(" PID {} (PPID {}): ", sel.pid, sel.ppid.map(|v| v.to_string()).unwrap_or_else(|| "-".into())),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                truncate_middle(&cmd_text, chunks[2].width.saturating_sub(28) as usize),
                Style::default().fg(Color::White),
            ),
        ])
    } else {
        Line::from(Span::styled(" No process selected", Style::default().fg(Color::Gray)))
    };

    let footer = Paragraph::new(cmd_line).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Command Line (k = End Task) ",
                Style::default().fg(Color::Gray),
            )),
    );
    frame.render_widget(footer, chunks[2]);
}
