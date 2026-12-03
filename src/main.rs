mod app;
mod collectors;
mod model;
mod ui;
mod util;

use std::io::{self, Stdout};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::app::{App, InputMode};
use crate::collectors::battery::collect_battery_stats;
use crate::collectors::bios::collect_bios_stats;
use crate::collectors::files::{default_scan_root, home_dir, sort_file_entries};
use crate::collectors::memory::MemoryCollector;
use crate::collectors::system::SystemCollector;
use crate::model::{BatteryGenTier, BatteryHealthLevel, FileSort, ProcessSort, Tab};
use crate::util::{format_bytes, format_bytes_rate, format_duration};

struct CliArgs {
    initial_tab: Tab,
    scan_path: Option<PathBuf>,
    interval_ms: u64,
    snapshot_mode: bool,
}

fn parse_args() -> Result<Option<CliArgs>, String> {
    let mut initial_tab = Tab::Overview;
    let mut scan_path: Option<PathBuf> = None;
    let mut interval_ms = 1000u64;
    let mut snapshot_mode = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("taskman {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-s" | "--snapshot" | "--once" => {
                snapshot_mode = true;
            }
            "-t" | "--tab" => {
                let val = args.next().ok_or("Missing value for --tab")?;
                initial_tab = Tab::from_name(&val)
                    .ok_or_else(|| format!("Unknown tab '{}'. Use: overview, processes, memory, files, bios, battery", val))?;
            }
            "-p" | "--path" => {
                let val = args.next().ok_or("Missing value for --path")?;
                scan_path = Some(expand_tilde(&val));
            }
            "-i" | "--interval" => {
                let val = args.next().ok_or("Missing value for --interval")?;
                interval_ms = val
                    .parse::<u64>()
                    .map_err(|_| format!("Invalid interval '{}'", val))?;
            }
            other if !other.starts_with('-') && scan_path.is_none() => {
                scan_path = Some(expand_tilde(other));
            }
            other => {
                return Err(format!("Unknown argument: {}", other));
            }
        }
    }

    Ok(Some(CliArgs {
        initial_tab,
        scan_path,
        interval_ms,
        snapshot_mode,
    }))
}

fn print_help() {
    println!(
        "\
taskman {} — Cross-platform Task Manager for Linux & macOS

USAGE:
    taskman [OPTIONS] [PATH]

OPTIONS:
    -t, --tab <TAB>        Initial tab: overview, processes, memory, files, bios, battery
    -p, --path <PATH>      Directory to scan for Files Sorted by Size (default: cwd)
    -i, --interval <MS>    Refresh interval in milliseconds (default: 1000)
    -s, --snapshot         Print one-shot colorized summary to stdout and exit
    -h, --help             Show this help message
    -V, --version          Print version

INTERACTIVE KEYS:
    1-6 / Tab / ← →        Switch tabs
    ↑ ↓ / j k              Navigate tables
    s                      Cycle sort order (Processes / Files)
    /                      Filter list
    k                      End selected process (Processes tab)
    p / ~ / h              Change path / Jump to Home / Toggle hidden (Files tab)
    x                      Mask/unmask Serial & UUID (BIOS / Battery tabs)
    Space / r / ? / q      Pause / Refresh / Help / Quit",
        env!("CARGO_PKG_VERSION")
    );
}

fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        return home_dir();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    PathBuf::from(raw)
}

fn main() {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return,
        Err(e) => {
            eprintln!("Error: {}\nRun `taskman --help` for usage.", e);
            std::process::exit(2);
        }
    };

    if args.snapshot_mode {
        run_snapshot(args.scan_path);
        return;
    }

    if let Err(e) = run_tui(args) {
        eprintln!("taskman error: {}", e);
        std::process::exit(1);
    }
}

fn run_snapshot(scan_path: Option<PathBuf>) {
    let mut sys_col = SystemCollector::new();
    std::thread::sleep(Duration::from_millis(250));
    let snap = sys_col.refresh(ProcessSort::CpuDesc, "");
    let mut mem_col = MemoryCollector::new();
    let mem = mem_col.collect(sys_col.sys());
    let bios = collect_bios_stats();
    let bat = collect_battery_stats();

    let root = scan_path.unwrap_or_else(default_scan_root);
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(&root)
        .follow_links(false)
        .same_file_system(true)
        .max_depth(4)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                files.push(crate::model::FileEntry {
                    name: entry.file_name().to_string_lossy().to_string(),
                    path: entry.path().to_path_buf(),
                    size_bytes: meta.len(),
                    is_dir: false,
                    modified: meta.modified().ok(),
                    extension: String::new(),
                });
            }
        }
    }
    sort_file_entries(&mut files, FileSort::SizeDesc);

    println!("\x1b[1;36m=== TASKMAN SNAPSHOT ({} · {} {}) ===\x1b[0m", snap.hostname, snap.os_name, snap.arch);
    println!(
        "Uptime: {} | Load: {:.2}, {:.2}, {:.2} | CPU: {:.1}% ({}C/{}T) | Net: ↓ {} ↑ {}",
        format_duration(snap.uptime_secs),
        snap.load_avg.0,
        snap.load_avg.1,
        snap.load_avg.2,
        snap.global_cpu_percent,
        snap.physical_cores,
        snap.logical_cores,
        format_bytes_rate(snap.net_rx_bytes_per_sec),
        format_bytes_rate(snap.net_tx_bytes_per_sec),
    );

    println!("\n\x1b[1;36m[Internal Memory Stats]\x1b[0m");
    println!(
        "RAM: {} / {} used | Available: {} | Swap: {} / {} | Pressure: {}",
        format_bytes(mem.used_bytes),
        format_bytes(mem.total_bytes),
        format_bytes(mem.available_bytes),
        format_bytes(mem.swap_used_bytes),
        format_bytes(mem.swap_total_bytes),
        mem.pressure_label
    );
    for m in &mem.modules {
        println!(
            "  Module: {} {} {} {}",
            m.slot, m.size, m.mem_type, m.manufacturer
        );
    }

    println!("\n\x1b[1;36m[Device BIOS Stats]\x1b[0m");
    println!(
        "Product: {} ({}) | Vendor: {} | Boot: {}",
        bios.product_name, bios.model_identifier, bios.manufacturer, bios.boot_mode
    );
    println!(
        "BIOS/FW: {} | Date: {} | Security: {}",
        bios.bios_version, bios.bios_date, bios.security_status
    );

    println!("\n\x1b[1;36m[Battery Health, Condition & Generation]\x1b[0m");
    if !bat.has_battery || bat.batteries.is_empty() {
        println!("  \x1b[36m{}\x1b[0m (Power: {})", bat.note, bat.power_source);
    } else {
        for b in &bat.batteries {
            let hc = match b.health_level {
                BatteryHealthLevel::Excellent | BatteryHealthLevel::Good => "\x1b[32m",
                BatteryHealthLevel::Fair => "\x1b[33m",
                BatteryHealthLevel::Poor | BatteryHealthLevel::Critical => "\x1b[31m",
                _ => "\x1b[36m",
            };
            let gc = match b.generation_tier {
                BatteryGenTier::CurrentGen => "\x1b[32m",
                BatteryGenTier::RecentGen => "\x1b[36m",
                BatteryGenTier::AgingGen => "\x1b[33m",
                BatteryGenTier::LegacyGen => "\x1b[31m",
                BatteryGenTier::Unknown => "\x1b[37m",
            };
            println!(
                "  Charge: {} ({}) | Health: {}{}%\x1b[0m ({}) | Cycles: {}",
                b.charge_percent
                    .map(|p| format!("{:.0}%", p))
                    .unwrap_or_else(|| "N/A".into()),
                b.state,
                hc,
                b.health_percent
                    .map(|p| format!("{:.1}", p))
                    .unwrap_or_else(|| "?".into()),
                b.condition_raw,
                b.cycle_count
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "N/A".into()),
            );
            println!(
                "  Generation: {}{}\x1b[0m ({})",
                gc, b.generation_label, b.generation_tier.label()
            );
        }
    }

    println!(
        "\n\x1b[1;36m[Top 10 Files Sorted by Size in {}]\x1b[0m",
        root.display()
    );
    for f in files.iter().take(10) {
        println!("  {:>10}  {}", format_bytes(f.size_bytes), f.path.display());
    }
}

fn setup_terminal() -> io::Result<Terminal<CrosstermBackend<Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    Terminal::new(backend)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()
}

fn run_tui(args: CliArgs) -> io::Result<()> {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        default_hook(info);
    }));

    let mut terminal = setup_terminal()?;
    let mut app = App::new(args.initial_tab, args.scan_path, args.interval_ms);

    let mut last_tick = Instant::now();

    loop {
        terminal.draw(|f| ui::render(f, &mut app))?;

        let timeout = app
            .refresh_interval
            .saturating_sub(last_tick.elapsed())
            .min(Duration::from_millis(100));

        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                handle_key(&mut app, key);
            }
        }

        if app.should_quit {
            break;
        }

        if last_tick.elapsed() >= app.refresh_interval {
            app.tick();
            last_tick = Instant::now();
        } else {
            // Still drain background file-scan messages quickly for responsive progress
            app.paused = {
                let p = app.paused;
                app.paused = true;
                app.tick();
                p
            };
        }
    }

    restore_terminal(&mut terminal)?;
    Ok(())
}

fn handle_key(app: &mut App, key: KeyEvent) {
    // Ctrl+C always quits cleanly
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    if app.show_help {
        match key.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') | KeyCode::Char('q') => {
                app.show_help = false;
            }
            _ => {}
        }
        return;
    }

    if app.confirm_kill.is_some() {
        match key.code {
            KeyCode::Char('y') | KeyCode::Enter => app.execute_kill(false),
            KeyCode::Char('K') => app.execute_kill(true),
            KeyCode::Char('n') | KeyCode::Esc => {
                app.confirm_kill = None;
                app.set_status("End Task cancelled", false);
            }
            _ => {}
        }
        return;
    }

    if app.input_mode != InputMode::Normal {
        handle_input_mode_key(app, key);
        return;
    }

    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('?') => app.show_help = true,
        KeyCode::Char(' ') => {
            app.paused = !app.paused;
            app.set_status(
                if app.paused {
                    "Live refresh paused"
                } else {
                    "Live refresh resumed"
                },
                false,
            );
        }
        KeyCode::Char('r') => {
            if app.active_tab == Tab::Files {
                app.start_file_scan(app.scan_root.clone());
            } else {
                app.force_refresh();
            }
        }
        KeyCode::Tab | KeyCode::Right => app.active_tab = app.active_tab.next(),
        KeyCode::BackTab | KeyCode::Left => app.active_tab = app.active_tab.prev(),
        KeyCode::Char(c @ '1'..='6') => {
            if let Some(tab) = Tab::from_index((c as u8 - b'1') as usize) {
                app.active_tab = tab;
            }
        }
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
        KeyCode::Up | KeyCode::Char('k') if app.active_tab != Tab::Processes || key.code == KeyCode::Up => {
            app.move_selection(-1);
        }
        KeyCode::PageDown => app.move_selection(15),
        KeyCode::PageUp => app.move_selection(-15),
        KeyCode::Home | KeyCode::Char('g') => app.move_selection(-100_000),
        KeyCode::End | KeyCode::Char('G') => app.move_selection(100_000),
        KeyCode::Char('s') => match app.active_tab {
            Tab::Processes | Tab::Overview => app.cycle_process_sort(),
            Tab::Files => app.cycle_file_sort(),
            _ => {}
        },
        KeyCode::Char('/') => match app.active_tab {
            Tab::Processes => app.input_mode = InputMode::ProcessFilter,
            Tab::Files => app.input_mode = InputMode::FileFilter,
            _ => {}
        },
        KeyCode::Char('k') if app.active_tab == Tab::Processes => {
            app.request_kill_selected();
        }
        KeyCode::Char('p') if app.active_tab == Tab::Files => {
            app.path_input = app.scan_root.to_string_lossy().to_string();
            app.input_mode = InputMode::PathPrompt;
        }
        KeyCode::Char('~') if app.active_tab == Tab::Files => app.jump_home(),
        KeyCode::Backspace if app.active_tab == Tab::Files => app.jump_parent(),
        KeyCode::Enter if app.active_tab == Tab::Files => app.open_selected_file_dir(),
        KeyCode::Char('h') if app.active_tab == Tab::Files => {
            app.include_hidden = !app.include_hidden;
            app.start_file_scan(app.scan_root.clone());
        }
        KeyCode::Char('x') => {
            app.mask_sensitive = !app.mask_sensitive;
        }
        _ => {}
    }
}

fn handle_input_mode_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            match app.input_mode {
                InputMode::ProcessFilter => app.process_filter.clear(),
                InputMode::FileFilter => app.file_filter.clear(),
                InputMode::PathPrompt | InputMode::Normal => {}
            }
            app.input_mode = InputMode::Normal;
        }
        KeyCode::Enter => {
            let mode = app.input_mode;
            app.input_mode = InputMode::Normal;
            if mode == InputMode::PathPrompt {
                let target = expand_tilde(app.path_input.trim());
                app.start_file_scan(target);
            }
        }
        KeyCode::Backspace => match app.input_mode {
            InputMode::ProcessFilter => {
                app.process_filter.pop();
            }
            InputMode::FileFilter => {
                app.file_filter.pop();
            }
            InputMode::PathPrompt => {
                app.path_input.pop();
            }
            InputMode::Normal => {}
        },
        KeyCode::Char(c) => match app.input_mode {
            InputMode::ProcessFilter => {
                app.process_filter.push(c);
            }
            InputMode::FileFilter => {
                app.file_filter.push(c);
            }
            InputMode::PathPrompt => {
                app.path_input.push(c);
            }
            InputMode::Normal => {}
        },
        _ => {}
    }
}
