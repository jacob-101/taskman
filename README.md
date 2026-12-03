# taskman — Linux & macOS Terminal Task Manager

A fast, zero-runtime-dependency terminal tool inspired by **Windows Task Manager**, built in Rust for **macOS** and **Linux**. Just build/download the single binary, run `taskman`, and inspect your system live.

## Features

1. **System Usage (`1:Overview` & `2:Processes`)**
   - Live CPU utilization gauge + 60-tick sparkline + physical/logical core counts
   - Load average, uptime, network RX/TX rates, mounted disk usage
   - Full Windows-Task-Manager-style process list with live search (`/`), sorting (`CPU %`, `Memory`, `PID`, `Name`), and `End Task` (`k` -> `SIGTERM` / `SIGKILL`)
2. **Files Sorted Based on Size (`4:Files by Size`)**
   - Fast background directory scanner sorted largest-first by default
   - Relative size bar, % share of scanned total, file extension, modified timestamp, and full path
   - Drill into folders (`Enter`), go up (`Backspace`), enter any custom path (`p`), jump to Home (`~`), toggle hidden files (`h`), or filter (`/`)
3. **Device BIOS & Firmware Stats (`5:BIOS & System`)**
   - **macOS**: Boot ROM / iBoot System Firmware Version, OS Loader Version, Model Name & Identifier, Chip/SoC, Hardware UUID, Serial Number, SIP Status, Activation Lock, Firmware Build Date
   - **Linux**: SMBIOS/DMI (`sysfs /sys/class/dmi/id`), BIOS Vendor/Version/Date, UEFI vs Legacy Boot Mode, Secure Boot status, Board/Chassis info, CPU family/stepping/microcode, VT-x/AMD-V virtualization
4. **Battery Health, Condition, and Generation — Color-Coded (`6:Battery`)**
   - **Color-coded Health %** (`Excellent` LightGreen ≥90%, `Good` Green ≥80%, `Fair` Yellow ≥65%, `Poor/Service Soon` LightRed 50–64%, `Critical` Red <50%)
   - **Color-coded Condition** badge (`Normal`, `Service Recommended`, `Replace Now`, etc.)
   - **Color-coded Battery Generation & Age**: decodes manufacture date (SBS `ManufactureDate` on macOS / `sysfs` on Linux), calculates battery age, classifies generation tier (`Current Gen`, `Recent Gen`, `Aging Gen`, `Legacy Gen`), and shows chemistry, cycle count lifecycle, voltage, amperage, watts, temperature, and AC adapter details
   - Gracefully reports `AC / Desktop` status on desktops without an internal battery (e.g., Mac mini, Linux workstations)
5. **Internal Memory Stats (`3:Memory`)**
   - Physical RAM & Swap gauges + 60-tick utilization sparkline
   - Memory pressure indicator & detailed segment breakdown (`Active`, `Inactive`, `Wired / Kernel Slab`, `Compressed`, `File Cache / Buffers`, `Purgeable`, `Page-ins / Page-outs`)
   - Hardware memory modules (`LPDDR5` / `DDR5` / `DDR4`, capacity, manufacturer, speed)
   - Top memory-consuming processes

## Quick Start

### One-Line Install (macOS & Linux)

```sh
curl -fsSL https://raw.githubusercontent.com/jacob-101/taskman/main/install.sh | sh
```

Then run:

```sh
taskman
```

You can also customize the install directory or pin a version:

```sh
TASKMAN_INSTALL_DIR=/usr/local/bin curl -fsSL https://raw.githubusercontent.com/jacob-101/taskman/main/install.sh | sh
```

### Build & Install from Source

```sh
git clone https://github.com/jacob-101/taskman.git
cd taskman
./install.sh
taskman
```

Or run directly with Cargo:

```bash
cargo run --release
```

### CLI Options

```text
taskman [OPTIONS] [PATH]

  -t, --tab <TAB>        Start on tab: overview, processes, memory, files, bios, battery
  -p, --path <PATH>      Initial directory to scan for Files Sorted by Size
  -i, --interval <MS>    Refresh interval in milliseconds (default: 1000)
  -s, --snapshot         Print a one-shot colorized summary to stdout and exit
  -h, --help             Show help
  -V, --version          Print version
```

### Keybindings

| Key | Action |
| --- | --- |
| `1` – `6` / `Tab` / `←` `→` | Switch tabs |
| `↑` `↓` / `j` `k` / `PgUp` `PgDn` | Navigate table rows |
| `s` | Cycle sort order (Processes or Files) |
| `/` | Live filter (Processes or Files) |
| `k` | End selected process (Processes tab) |
| `p` / `~` / `h` | Custom path / Home / Toggle hidden files (Files tab) |
| `Enter` / `Backspace` | Scan parent of selected file / Go up a directory (Files tab) |
| `x` | Toggle masking of Serial Numbers & Hardware UUID |
| `Space` / `r` | Pause/resume live updates / Force refresh |
| `?` / `q` | Help / Quit |
