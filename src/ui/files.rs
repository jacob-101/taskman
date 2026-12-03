use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table};
use ratatui::Frame;

use crate::app::App;
use crate::model::ScanStatus;
use crate::ui::{ACCENT, BORDER_DIM};
use crate::util::{format_bytes, format_system_time, truncate_middle};

pub fn render(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4), // Scan path & status bar
            Constraint::Min(8),    // Sorted files table
            Constraint::Length(3), // Selected full path & details
        ])
        .split(area);

    let status_line = match &app.files.status {
        ScanStatus::Idle => Span::styled("Idle", Style::default().fg(Color::Gray)),
        ScanStatus::Scanning {
            files_seen,
            dirs_seen,
            bytes_seen,
        } => Span::styled(
            format!(
                "Scanning... {} files, {} dirs ({})",
                files_seen,
                dirs_seen,
                format_bytes(*bytes_seen)
            ),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
        ScanStatus::Complete {
            elapsed,
            skipped_errors,
        } => Span::styled(
            format!(
                "Scanned {} files across {} dirs ({}) in {:.2}s{}",
                app.files.total_files,
                app.files.total_dirs,
                format_bytes(app.files.total_bytes),
                elapsed.as_secs_f64(),
                if *skipped_errors > 0 {
                    format!(" ({} unreadable skipped)", skipped_errors)
                } else {
                    String::new()
                }
            ),
            Style::default().fg(Color::Green),
        ),
        ScanStatus::Failed(err) => {
            Span::styled(format!("Error: {}", err), Style::default().fg(Color::Red))
        }
    };

    let filter_str = if app.file_filter.is_empty() {
        "none".to_string()
    } else {
        format!("'{}'", app.file_filter)
    };

    let header_lines = vec![
        Line::from(vec![
            Span::styled(" Root: ", Style::default().fg(Color::Gray)),
            Span::styled(
                app.files.root.to_string_lossy().to_string(),
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
            ),
            Span::styled("   Sort: ", Style::default().fg(Color::Gray)),
            Span::styled(
                app.file_sort.label(),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Status: ", Style::default().fg(Color::Gray)),
            status_line,
            Span::styled(
                format!(
                    "   Hidden: {}   Filter: {}",
                    if app.include_hidden { "ON" } else { "OFF" },
                    filter_str
                ),
                Style::default().fg(Color::Gray),
            ),
        ]),
    ];

    let header = Paragraph::new(header_lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Files Sorted by Size (Top 5,000 indexed) ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    );
    frame.render_widget(header, chunks[0]);

    let filtered = app.filtered_files();
    let max_file_size = filtered
        .iter()
        .map(|f| f.size_bytes)
        .max()
        .unwrap_or(1)
        .max(1);
    let total_bytes = app.files.total_bytes.max(1);

    let rows: Vec<Row> = filtered
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let pct = (f.size_bytes as f64 / total_bytes as f64) * 100.0;
            let bar = size_bar(f.size_bytes, max_file_size, 12);
            let size_color = if f.size_bytes >= 1_073_741_824 {
                Color::Red
            } else if f.size_bytes >= 104_857_600 {
                Color::Yellow
            } else if f.size_bytes >= 10_485_760 {
                Color::Cyan
            } else {
                Color::Green
            };

            let rel_path = f
                .path
                .strip_prefix(&app.files.root)
                .unwrap_or(&f.path)
                .to_string_lossy()
                .to_string();

            Row::new(vec![
                Cell::from(format!("{:>4}", i + 1)).style(Style::default().fg(Color::DarkGray)),
                Cell::from(format!("{:>10}", format_bytes(f.size_bytes)))
                    .style(Style::default().fg(size_color).add_modifier(Modifier::BOLD)),
                Cell::from(bar).style(Style::default().fg(size_color)),
                Cell::from(format!("{:>5.1}%", pct)).style(Style::default().fg(Color::Gray)),
                Cell::from(if f.extension.is_empty() {
                    "-".to_string()
                } else {
                    truncate_middle(&f.extension, 7)
                })
                .style(Style::default().fg(Color::Magenta)),
                Cell::from(format_system_time(f.modified)).style(Style::default().fg(Color::Gray)),
                Cell::from(truncate_middle(&rel_path, 52)).style(Style::default().fg(Color::White)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(5),
            Constraint::Length(11),
            Constraint::Length(13),
            Constraint::Length(7),
            Constraint::Length(8),
            Constraint::Length(17),
            Constraint::Min(20),
        ],
    )
    .header(
        Row::new(vec!["#", "Size", "Rel. Scale", "Share", "Ext", "Modified", "Relative Path"])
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

    frame.render_stateful_widget(table, chunks[1], &mut app.file_table_state);

    let footer_line = if let Some(sel) = app.selected_file() {
        Line::from(vec![
            Span::styled(" Full Path: ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(
                truncate_middle(
                    &sel.path.to_string_lossy(),
                    chunks[2].width.saturating_sub(15) as usize,
                ),
                Style::default().fg(Color::White),
            ),
        ])
    } else {
        Line::from(Span::styled(
            " Press 'p' to scan another folder, '~' for Home, 'h' to toggle hidden files",
            Style::default().fg(Color::Gray),
        ))
    };

    let footer = Paragraph::new(footer_line).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Selected File (Enter: Scan Containing Folder · Backspace: Parent) ",
                Style::default().fg(Color::Gray),
            )),
    );
    frame.render_widget(footer, chunks[2]);
}

fn size_bar(value: u64, max: u64, width: usize) -> String {
    if max == 0 || width == 0 {
        return String::new();
    }
    let ratio = (value as f64 / max as f64).clamp(0.0, 1.0);
    let filled = (ratio * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}
