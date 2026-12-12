# Mirroring Monitor

Lightweight, self-hosted server telemetry dashboard, remote web PTY terminal, and role-based account manager written in **Rust** (`axum`, `sysinfo`, `portable-pty`, `argon2`). Supports both **Linux / macOS** and **Windows** hosts.

## Key Features

- **Real-Time Server Telemetry (2s Live Stream):**
  - Global & per-core CPU utilization, clock frequencies, and 1m/5m/15m load averages.
  - Physical RAM & Swap usage breakdown.
  - Mounted filesystems & disk storage capacity/utilization.
  - Live network interface RX/TX throughput rates and cumulative counters.
  - Top active processes filterable by name or PID, plus hardware thermal sensors.
- **Interactive Remote Web Terminal (Cross-Platform PTY):**
  - Full-duplex PTY shell (`xterm.js` over WebSocket) that automatically selects `/bin/bash` (or `$SHELL`) on Linux/macOS and **PowerShell** (`pwsh.exe` / `powershell.exe`) on Windows.
  - Includes **Fullscreen Mode** and a built-in **Claude-styled virtual terminal keyboard** on mobile (`ESC`, `TAB`, `CTRL`, `ALT`, `^C`, `^D`, `^Z`, `^L`, arrows, QWERTY, symbols, and Enter) so mobile users do not rely on their OS keyboard.
- **Two-Tier Account Security:**
  - **Primary Root Admin (`root_admin`):** Can **only** be created, renamed, or password-reset locally via the interactive CLI (`./manage.sh` on Linux/macOS or `manage.bat` on Windows). Locked against modification or deletion from the web UI.
  - **Secondary Accounts (`admin` / `viewer`):** Can be managed both via CLI (`manage.sh` / `manage.bat`) and inside the dashboard's **Accounts & Access** panel.
- **Zero-Friction Deployment (`./run.sh` & `run.bat`):**
  - Automatically checks Rust toolchain availability, compiles the release binary if missing or when source files change, prompts for initial Primary Admin setup if unconfigured, verifies port availability, and binds to port `2026`.

## Quick Start

### Linux / macOS

1. **Configure the Primary Root Admin account via interactive CLI:**
   ```bash
   chmod +x manage.sh run.sh
   ./manage.sh
   ```

2. **Run the server (auto-compiles if needed and serves on port `2026`):**
   ```bash
   ./run.sh
   ```

### Windows (PowerShell / Command Prompt)

1. **Prerequisites (Rust Linker Setup):**
   Rust on Windows needs a linker to compile `.exe` binaries. If you encounter `error: linker 'link.exe' not found`, switch to the lightweight **GNU toolchain** (no Visual Studio required):
   ```powershell
   rustup toolchain install stable-x86_64-pc-windows-gnu
   rustup default stable-x86_64-pc-windows-gnu
   winget install BrechtSanders.WinLibs.POSIX.UCRT
   ```
   *(Reopen PowerShell after installing so `gcc.exe` is loaded into `PATH`. Alternatively, you can install Visual Studio C++ Build Tools for the default `msvc` target).*

2. **Configure the Primary Root Admin account via interactive CLI:**
   ```bat
   manage.bat
   ```

3. **Run the server (auto-compiles `mirroring-monitor.exe` if needed and serves on port `2026`):**
   ```bat
   run.bat
   ```

4. **Open in your browser:**
   ```
   http://<server-ip>:2026
   ```

## CLI Account Management (`./manage.sh` or `manage.bat`)

Run without arguments for the interactive menu, or pass subcommands directly:

```bash
# Linux / macOS
./manage.sh set-primary <username> <password>
./manage.sh list-users
./manage.sh create-user <username> <password> <admin|viewer>
./manage.sh update-user <username_or_id> --password <new_password>
./manage.sh delete-user <username_or_id>

# Windows
manage.bat set-primary <username> <password>
manage.bat list-users
manage.bat create-user <username> <password> <admin|viewer>
manage.bat update-user <username_or_id> --password <new_password>
manage.bat delete-user <username_or_id>
```

## Environment Variables

| Variable | Default | Description |
|---|---|---|
| `PORT` | `2026` | HTTP/WebSocket listening port |
| `HOST` | `0.0.0.0` | Bind interface address |
| `MIRRORING_DATA_DIR` | `./data` | Directory storing hashed credentials (`users.json`) |
| `MIRRORING_SHELL` | Auto (`bash` on Linux, `pwsh`/`powershell` on Windows) | Override the shell binary spawned by the web terminal |

## License

MIT
