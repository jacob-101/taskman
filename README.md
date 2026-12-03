# taskman

**A fast, single-binary Task Manager for your terminal on macOS and Linux.**

[![Release](https://img.shields.io/github/v/release/jacob-101/taskman?style=flat-square)](https://github.com/jacob-101/taskman/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Linux-blue?style=flat-square)](https://github.com/jacob-101/taskman)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

Inspired by **Windows Task Manager** — download once, run `taskman`, and inspect live system usage, largest files, BIOS/firmware stats, color-coded battery health & generation, and internal memory telemetry with zero runtime dependencies.

---

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/jacob-101/taskman/main/install.sh | sh
```

Then run:

```sh
taskman
```

<details>
<summary>Installer options &amp; building from source</summary>

Install into a custom directory (for example `/usr/local/bin`) or pin a release tag:

```sh
curl -fsSL https://raw.githubusercontent.com/jacob-101/taskman/main/install.sh | TASKMAN_INSTALL_DIR=/usr/local/bin sh
curl -fsSL https://raw.githubusercontent.com/jacob-101/taskman/main/install.sh | TASKMAN_VERSION=v0.1.0 sh
```

Or build locally with Rust (`1.84+`):

```sh
git clone https://github.com/jacob-101/taskman.git
cd taskman
./install.sh
```

</details>

---

## What It Shows

| Tab | View | Highlights |
| --- | --- | --- |
| `1` | **Overview** | Live CPU sparkline, memory & battery cards, system uptime/load/network, top processes, and largest files at a glance |
| `2` | **Processes** | Task Manager process table with live filtering (`/`), sorting (`CPU %`, `Memory`, `PID`, `Name`), and `End Task` (`k` → `SIGTERM` / `SIGKILL`) |
| `3` | **Memory** | RAM & Swap gauges, 60-tick history, memory pressure, segment breakdown (`Active`, `Inactive`, `Wired/Kernel`, `Compressed`, `Cache/Buffers`), and DIMM/LPDDR hardware specs |
| `4` | **Files by Size** | Fast background scanner sorted largest-first with relative size bars, % share, extension, modified time, and folder navigation |
| `5` | **BIOS & System** | Boot ROM / UEFI / iBoot version, firmware build date, boot mode, SIP / Secure Boot status, board/CPU details, and toggleable Serial/UUID masking (`x`) |
| `6` | **Battery** | Color-coded **Health %**, **Condition** badge, and **Generation / Age** tier decoded from manufacture date & chemistry, plus cycle count, watts, voltage, current, and temperature |

### Battery Color Scale

- **Health**: `Excellent` (≥90% · Light Green) · `Good` (≥80% · Green) · `Fair` (≥65% · Yellow) · `Poor / Service Soon` (50–64% · Light Red) · `Critical` (<50% · Red)
- **Generation**: `Current Gen` (<1.5 yrs · Light Green) · `Recent Gen` (1.5–3 yrs · Cyan) · `Aging Gen` (3–5 yrs · Yellow) · `Legacy Gen` (5+ yrs · Red)
- Desktops without an internal battery (such as Mac mini or Linux workstations) display a clean **AC / Desktop** status view.

---

## CLI Usage

```text
taskman [OPTIONS] [PATH]

Options:
  -t, --tab <TAB>        Start on tab: overview, processes, memory, files, bios, battery
  -p, --path <PATH>      Directory to scan in Files by Size (default: current directory)
  -i, --interval <MS>    Refresh interval in milliseconds (default: 1000)
  -s, --snapshot         Print a one-shot colorized report to stdout and exit
  -h, --help             Show help
  -V, --version          Print version
```

Examples:

```sh
taskman --tab files --path ~    # Scan your home directory sorted by largest files
taskman --tab battery           # Jump straight to battery health & generation
taskman --snapshot              # Print a quick colorized summary to stdout
```

---

## Keyboard Shortcuts

| Key | Action |
| --- | --- |
| `1` – `6` / `Tab` / `←` `→` | Switch tabs |
| `↑` `↓` / `j` `k` / `PgUp` `PgDn` | Navigate table rows |
| `s` | Cycle sort order (`Processes` or `Files`) |
| `/` | Live filter (`Processes` or `Files`) |
| `k` | End selected process (`Processes` tab) |
| `p` / `~` / `h` | Enter custom path / Jump to `$HOME` / Toggle dotfiles (`Files` tab) |
| `Enter` / `Backspace` | Scan selected file's folder / Go to parent folder (`Files` tab) |
| `x` | Mask or unmask Serial Number & Hardware UUID (`BIOS` / `Battery` tabs) |
| `Space` / `r` | Pause or resume live updates / Force refresh |
| `?` / `q` | Toggle help / Quit |

---

## Platform Data Sources

- **macOS**: `sysinfo`, `vm_stat`, `sysctl`, `system_profiler` (`SPHardwareDataType`, `SPPowerDataType`, `SPMemoryDataType`), `ioreg` (`IOPlatformExpertDevice`, `AppleSmartBattery`), `pmset`, `csrutil`
- **Linux**: `sysinfo`, `/proc/meminfo`, `/proc/cpuinfo`, `/sys/class/dmi/id/*`, `/sys/firmware/efi`, `/sys/class/power_supply/*`, `dmidecode` (optional)

---

## License

[MIT](LICENSE)
