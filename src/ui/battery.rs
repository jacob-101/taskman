use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Gauge, Paragraph, Row, Table, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::model::{BatteryDevice, BatteryHealthLevel};
use crate::ui::{generation_color, health_color, ACCENT, BORDER_DIM};
use crate::util::{format_minutes, mask_sensitive};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    if !app.battery.has_battery || app.battery.batteries.is_empty() {
        render_no_battery(frame, app, area);
        return;
    }

    let dev = &app.battery.batteries[0];
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7),  // Color-coded Health + Charge + Condition Banner
            Constraint::Length(8),  // Color-coded Generation & Cycle Lifecycle
            Constraint::Min(8),     // Detailed Electrical & Power Adapter Stats
        ])
        .split(area);

    render_health_and_charge(frame, dev, rows[0]);
    render_generation_and_cycles(frame, dev, rows[1]);
    render_telemetry_and_adapter(frame, app, dev, rows[2]);
}

fn render_no_battery(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(8), Constraint::Min(6)])
        .split(area);

    let banner = Paragraph::new(vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  STATUS: ", Style::default().fg(Color::Gray)),
            Span::styled(
                " NO INTERNAL BATTERY — AC / DESKTOP POWER ",
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {}", app.battery.note),
            Style::default().fg(Color::White),
        )),
        Line::from(vec![
            Span::styled("  Power Source: ", Style::default().fg(Color::Gray)),
            Span::styled(
                &app.battery.power_source,
                Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD),
            ),
        ]),
    ])
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(Span::styled(
                " Battery Health, Condition & Generation ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            )),
    )
    .wrap(Wrap { trim: false });

    frame.render_widget(banner, chunks[0]);

    let legend = Paragraph::new(vec![
        Line::from(Span::styled(
            " Color-Coded Health & Generation Scale (Active on Laptops / Battery Systems):",
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  ● Excellent (90–100%) ", Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD)),
            Span::styled("  ● Good / Normal (80–89%) ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::styled("  ● Fair / Aging (65–79%) ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::styled("  ● Service Soon (50–64%) ", Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD)),
            Span::styled("  ● Critical (<50%) ", Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  ● Current Gen (<1.5y) ", Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD)),
            Span::styled("  ● Recent Gen (1.5–3y) ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::styled("  ● Aging Gen (3–5y) ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::styled("  ● Legacy Gen (5y+) ", Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
        ]),
    ])
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER_DIM))
            .title(Span::styled(
                " Legend ",
                Style::default().fg(Color::Gray),
            )),
    );
    frame.render_widget(legend, chunks[1]);
}

fn render_health_and_charge(frame: &mut Frame, dev: &BatteryDevice, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    let hc = health_color(dev.health_level);
    let health_pct = dev.health_percent.unwrap_or(0.0);

    let health_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(hc))
        .title(Span::styled(
            " Battery Health & Condition (Color-Coded) ",
            Style::default().fg(hc).add_modifier(Modifier::BOLD),
        ));
    let health_inner = health_block.inner(cols[0]);
    frame.render_widget(health_block, cols[0]);

    let h_parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(2)])
        .split(health_inner);

    frame.render_widget(
        Gauge::default()
            .gauge_style(Style::default().fg(hc).bg(Color::Rgb(30, 34, 42)))
            .percent(health_pct.round().clamp(0.0, 100.0) as u16)
            .label(
                dev.health_percent
                    .map(|p| format!("Health: {:.1}% ({})", p, dev.health_level.label()))
                    .unwrap_or_else(|| format!("Health: Unknown ({})", dev.health_level.label())),
            ),
        h_parts[0],
    );

    let cond_badge_fg = match dev.health_level {
        BatteryHealthLevel::Critical | BatteryHealthLevel::Poor => Color::White,
        _ => Color::Black,
    };
    let h_info = Paragraph::new(vec![
        Line::from(vec![
            Span::styled(" Condition: ", Style::default().fg(Color::Gray)),
            Span::styled(
                format!(" {} ", dev.condition_raw),
                Style::default()
                    .fg(cond_badge_fg)
                    .bg(hc)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Capacity:  ", Style::default().fg(Color::Gray)),
            Span::styled(
                format!(
                    "{} / {} {} (Full / Design)",
                    dev.full_charge_capacity
                        .map(|v| format!("{:.0}", v))
                        .unwrap_or_else(|| "?".into()),
                    dev.design_capacity
                        .map(|v| format!("{:.0}", v))
                        .unwrap_or_else(|| "?".into()),
                    dev.capacity_unit
                ),
                Style::default().fg(Color::White),
            ),
        ]),
    ]);
    frame.render_widget(h_info, h_parts[1]);

    // Charge Card
    let charge_pct = dev.charge_percent.unwrap_or(0.0);
    let charge_col = if dev.state.contains("Charging") {
        Color::Cyan
    } else if charge_pct <= 15.0 {
        Color::Red
    } else if charge_pct <= 35.0 {
        Color::Yellow
    } else {
        Color::Green
    };

    let charge_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(charge_col))
        .title(Span::styled(
            " Live Charge & Power State ",
            Style::default().fg(charge_col).add_modifier(Modifier::BOLD),
        ));
    let charge_inner = charge_block.inner(cols[1]);
    frame.render_widget(charge_block, cols[1]);

    let c_parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(2)])
        .split(charge_inner);

    frame.render_widget(
        Gauge::default()
            .gauge_style(Style::default().fg(charge_col).bg(Color::Rgb(30, 34, 42)))
            .percent(charge_pct.round().clamp(0.0, 100.0) as u16)
            .label(
                dev.charge_percent
                    .map(|p| format!("Charge: {:.0}% — {}", p, dev.state))
                    .unwrap_or_else(|| format!("Charge: N/A — {}", dev.state)),
            ),
        c_parts[0],
    );

    let time_str = dev
        .time_remaining_mins
        .map(format_minutes)
        .unwrap_or_else(|| "Calculating / On AC".to_string());
    let c_info = Paragraph::new(vec![
        Line::from(vec![
            Span::styled(" Time Left: ", Style::default().fg(Color::Gray)),
            Span::styled(time_str, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled(" Power Draw:", Style::default().fg(Color::Gray)),
            Span::styled(
                dev.power_watts
                    .map(|w| format!(" {:.2} W", w))
                    .unwrap_or_else(|| " N/A".into()),
                Style::default().fg(Color::Yellow),
            ),
        ]),
    ]);
    frame.render_widget(c_info, c_parts[1]);
}

fn render_generation_and_cycles(frame: &mut Frame, dev: &BatteryDevice, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);

    let gc = generation_color(dev.generation_tier);
    let gen_lines = vec![
        Line::from(vec![
            Span::styled(" Generation Tier: ", Style::default().fg(Color::Gray)),
            Span::styled(
                format!(" {} ", dev.generation_tier.label()),
                Style::default()
                    .fg(Color::Black)
                    .bg(gc)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Summary:         ", Style::default().fg(Color::Gray)),
            Span::styled(&dev.generation_label, Style::default().fg(gc).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled(" Manufacture Date:", Style::default().fg(Color::Gray)),
            Span::styled(
                format!(
                    " {} ({})",
                    dev.manufacture_date.as_deref().unwrap_or("Unavailable"),
                    dev.age_description
                ),
                Style::default().fg(Color::White),
            ),
        ]),
        Line::from(vec![
            Span::styled(" Chemistry:       ", Style::default().fg(Color::Gray)),
            Span::styled(&dev.chemistry, Style::default().fg(Color::Cyan)),
        ]),
        Line::from(vec![
            Span::styled(" FW / HW Rev:     ", Style::default().fg(Color::Gray)),
            Span::styled(
                format!(
                    "{} / {}",
                    dev.firmware_revision.as_deref().unwrap_or("N/A"),
                    dev.hardware_revision.as_deref().unwrap_or("N/A")
                ),
                Style::default().fg(Color::Gray),
            ),
        ]),
    ];

    frame.render_widget(
        Paragraph::new(gen_lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(gc))
                .title(Span::styled(
                    " Battery Generation & Age (Color-Coded) ",
                    Style::default().fg(gc).add_modifier(Modifier::BOLD),
                )),
        ),
        cols[0],
    );

    // Cycle count lifecycle
    let cycles = dev.cycle_count.unwrap_or(0);
    let design_cycles = dev.design_cycle_count.unwrap_or(1000).max(1);
    let cycle_pct = ((cycles as f64 / design_cycles as f64) * 100.0).clamp(0.0, 100.0);
    let cycle_col = if cycle_pct >= 90.0 {
        Color::Red
    } else if cycle_pct >= 65.0 {
        Color::Yellow
    } else {
        Color::Green
    };

    let cyc_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER_DIM))
        .title(Span::styled(
            " Cycle Count & Wear Lifecycle ",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    let cyc_inner = cyc_block.inner(cols[1]);
    frame.render_widget(cyc_block, cols[1]);

    let cyc_parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(2)])
        .split(cyc_inner);

    frame.render_widget(
        Gauge::default()
            .gauge_style(Style::default().fg(cycle_col).bg(Color::Rgb(30, 34, 42)))
            .percent(cycle_pct.round() as u16)
            .label(format!(
                "Cycles: {} / {} rated ({:.0}%)",
                dev.cycle_count.map(|c| c.to_string()).unwrap_or_else(|| "N/A".into()),
                design_cycles,
                cycle_pct
            )),
        cyc_parts[0],
    );

    let wear_note = if let Some(h) = dev.health_percent {
        format!(" Estimated Capacity Loss: {:.1}%", (100.0 - h).max(0.0))
    } else {
        " Capacity loss unavailable".to_string()
    };
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(wear_note, Style::default().fg(Color::White))),
            Line::from(Span::styled(
                format!(" Remaining rated cycles: {}", design_cycles.saturating_sub(cycles)),
                Style::default().fg(Color::Gray),
            )),
        ]),
        cyc_parts[1],
    );
}

fn render_telemetry_and_adapter(
    frame: &mut Frame,
    app: &App,
    dev: &BatteryDevice,
    area: Rect,
) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    let elec_rows = vec![
        kv_row(
            "Voltage",
            dev.voltage_mv
                .map(|v| format!("{:.2} V ({:.0} mV)", v / 1000.0, v))
                .unwrap_or_else(|| "N/A".into()),
            Color::Cyan,
        ),
        kv_row(
            "Amperage",
            dev.amperage_ma
                .map(|a| format!("{:.0} mA", a))
                .unwrap_or_else(|| "N/A".into()),
            Color::Yellow,
        ),
        kv_row(
            "Power Draw",
            dev.power_watts
                .map(|w| format!("{:.2} W", w))
                .unwrap_or_else(|| "N/A".into()),
            Color::White,
        ),
        kv_row(
            "Temperature",
            dev.temperature_c
                .map(|t| format!("{:.1} °C", t))
                .unwrap_or_else(|| "N/A".into()),
            match dev.temperature_c {
                Some(t) if t >= 42.0 => Color::Red,
                Some(t) if t >= 35.0 => Color::Yellow,
                _ => Color::Green,
            },
        ),
        kv_row("Device / Model", format!("{} ({})", dev.name, dev.model), Color::White),
    ];

    frame.render_widget(
        Table::new(elec_rows, [Constraint::Length(18), Constraint::Min(18)]).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " Electrical & Thermal Telemetry ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        ),
        cols[0],
    );

    let serial = mask_sensitive(&dev.serial, app.mask_sensitive);
    let adapter_rows = vec![
        kv_row("Power Source", app.battery.power_source.clone(), Color::LightGreen),
        kv_row(
            "AC Adapter",
            app.battery
                .adapter_info
                .clone()
                .unwrap_or_else(|| "N/A".into()),
            Color::White,
        ),
        kv_row(
            "Adapter Wattage",
            app.battery
                .adapter_watts
                .map(|w| format!("{} W", w))
                .unwrap_or_else(|| "N/A".into()),
            Color::Cyan,
        ),
        kv_row(
            "Low Power Mode",
            app.battery
                .low_power_mode
                .map(|b| if b { "Enabled".into() } else { "Disabled".into() })
                .unwrap_or_else(|| "N/A".into()),
            Color::Gray,
        ),
        kv_row("OEM / Manufacturer", dev.manufacturer.clone(), Color::White),
        kv_row("Battery Serial", serial, Color::Yellow),
    ];

    frame.render_widget(
        Table::new(adapter_rows, [Constraint::Length(20), Constraint::Min(18)]).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER_DIM))
                .title(Span::styled(
                    " Power Adapter & Pack Metadata ",
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
        ),
        cols[1],
    );
}

fn kv_row(label: &str, val: String, val_color: Color) -> Row<'static> {
    Row::new(vec![
        Cell::from(label.to_string()).style(Style::default().fg(Color::Gray)),
        Cell::from(val).style(Style::default().fg(val_color).add_modifier(Modifier::BOLD)),
    ])
}
