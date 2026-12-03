use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table};
use ratatui::Frame;

use crate::app::App;
use crate::ui::{ACCENT, BORDER_DIM};
use crate::util::mask_sensitive;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(11), // Top: Firmware/BIOS + Hardware Identity
            Constraint::Min(10),    // Bottom: CPU/Virtualization + Platform Extras
        ])
        .split(area);

    let top_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[0]);

    let bot_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[1]);

    let b = &app.bios;

    // 1. BIOS & Firmware Card
    let fw_rows = vec![
        kv_row("Platform", or_na(&b.platform), Color::Cyan),
        kv_row("BIOS / FW Vendor", or_na(&b.bios_vendor), Color::White),
        kv_row("BIOS / FW Version", or_na(&b.bios_version), Color::LightGreen),
        kv_row("OS Loader / Release", or_na(&b.os_loader_version), Color::White),
        kv_row("Firmware Date", or_na(&b.bios_date), Color::Yellow),
        kv_row("Boot Mode", or_na(&b.boot_mode), Color::Cyan),
        kv_row("Security / SIP / SB", or_na(&b.security_status), security_color(&b.security_status)),
        kv_row("Activation Lock", or_na(&b.activation_lock), Color::White),
    ];
    frame.render_widget(
        Table::new(fw_rows, [Constraint::Length(22), Constraint::Min(16)]).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " Firmware & Boot (BIOS / UEFI / iBoot) ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        ),
        top_cols[0],
    );

    // 2. Device & Board Identity Card
    let serial = mask_sensitive(&or_na(&b.serial_number), app.mask_sensitive);
    let uuid = mask_sensitive(&or_na(&b.hardware_uuid), app.mask_sensitive);
    let mask_badge = if app.mask_sensitive { "Masked (x)" } else { "Visible (x)" };

    let hw_rows = vec![
        kv_row("Manufacturer", or_na(&b.manufacturer), Color::White),
        kv_row("Product Name", or_na(&b.product_name), Color::LightCyan),
        kv_row("Model Identifier", or_na(&b.model_identifier), Color::White),
        kv_row("Board Vendor", or_na(&b.board_vendor), Color::Gray),
        kv_row("Board / Target", or_na(&b.board_name), Color::White),
        kv_row("Chassis Type", or_na(&b.chassis_type), Color::Gray),
        kv_row("Serial Number", serial, Color::Yellow),
        kv_row("Hardware UUID", uuid, Color::Yellow),
    ];
    frame.render_widget(
        Table::new(hw_rows, [Constraint::Length(20), Constraint::Min(18)]).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    format!(" System Board & Identity [{}] ", mask_badge),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        ),
        top_cols[1],
    );

    // 3. CPU, ISA & Virtualization Card
    let cpu_rows = vec![
        kv_row("Processor / SoC", or_na(&b.cpu_model), Color::LightGreen),
        kv_row("Physical / Logical", format!("{} cores / {} threads", app.snapshot.physical_cores, app.snapshot.logical_cores), Color::White),
        kv_row("Family / Stepping", or_na(&b.cpu_family_or_stepping), Color::Gray),
        kv_row("Microcode / ISA", or_na(&b.microcode_or_isa), Color::Cyan),
        kv_row("Virtualization", or_na(&b.virtualization), Color::Yellow),
        kv_row("OS Version", format!("{} {}", app.snapshot.os_name, app.snapshot.os_version), Color::White),
        kv_row("Kernel Version", app.snapshot.kernel_version.clone(), Color::Gray),
    ];
    frame.render_widget(
        Table::new(cpu_rows, [Constraint::Length(22), Constraint::Min(18)]).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " Processor & Kernel Platform ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        ),
        bot_cols[0],
    );

    // 4. Additional Firmware / DMI Attributes
    if b.extra_fields.is_empty() {
        let p = Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                " No additional SMBIOS / Device Tree fields reported.",
                Style::default().fg(Color::Gray),
            )),
        ])
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " Additional Platform Attributes ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        );
        frame.render_widget(p, bot_cols[1]);
    } else {
        let extra_rows: Vec<Row> = b
            .extra_fields
            .iter()
            .map(|(k, v)| kv_row(k, v.clone(), Color::White))
            .collect();
        frame.render_widget(
            Table::new(extra_rows, [Constraint::Length(22), Constraint::Min(18)]).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(BORDER_DIM))
                    .title(Span::styled(
                        " Additional Platform Attributes ",
                        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                    )),
            ),
            bot_cols[1],
        );
    }
}

fn or_na(s: &str) -> String {
    if s.trim().is_empty() {
        "N/A".to_string()
    } else {
        s.to_string()
    }
}

fn security_color(s: &str) -> Color {
    let lower = s.to_ascii_lowercase();
    if lower.contains("enabled") {
        Color::LightGreen
    } else if lower.contains("disabled") {
        Color::Yellow
    } else {
        Color::Gray
    }
}

fn kv_row(label: &str, val: String, val_color: Color) -> Row<'static> {
    Row::new(vec![
        Cell::from(label.to_string()).style(Style::default().fg(Color::Gray)),
        Cell::from(val).style(Style::default().fg(val_color).add_modifier(Modifier::BOLD)),
    ])
}
