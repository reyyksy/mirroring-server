# Mirroring Monitor

Lightweight, self-hosted server telemetry dashboard, remote web PTY terminal, and role-based account manager written in **Rust** (`axum`, `sysinfo`, `portable-pty`, `argon2`).

Supports **Linux**, **macOS**, **Windows**, and **Android (Termux Native)** inside a single monorepo layout.

---

## Repository Structure

```text
mirroring-server/
├── desktop/        # Edition for Linux, macOS, and Windows servers/desktops
│   ├── src/
│   ├── web/
│   ├── Cargo.toml
│   ├── Cargo.lock
│   ├── manage.sh   # Interactive & CLI account manager (Linux/macOS)
│   ├── run.sh      # Pre-flight check, auto-build & server launcher (Linux/macOS)
│   ├── manage.bat  # Account manager (Windows)
│   └── run.bat     # Server launcher (Windows)
├── termux/         # Edition patched for native Android / Termux (portable-pty 0.9, noexec guard)
│   ├── src/
│   ├── web/
│   ├── Cargo.toml
│   ├── Cargo.lock
│   ├── manage.sh   # Termux-aware CLI account manager
│   └── run.sh      # Termux-aware pre-flight & launcher
└── README.md
```

---

## Key Features

- **Real-Time Server Telemetry (2s Live Stream):**
  - Global & per-core CPU utilization, clock frequencies, and 1m / 5m / 15m load averages.
  - Physical RAM & Swap usage breakdown.
  - Mounted filesystems & disk storage capacity/utilization.
  - Live network interface RX/TX throughput rates and cumulative counters.
  - Top active processes filterable by name or PID, plus hardware thermal sensors.
- **Interactive Remote Web Terminal (Cross-Platform PTY):**
  - Full-duplex PTY shell (`xterm.js` over WebSocket) automatically spawning `/bin/bash` (or `$SHELL`) on Linux/macOS, `$PREFIX/bin/bash` on Termux, and **PowerShell** (`pwsh.exe` / `powershell.exe`) on Windows.
  - Includes **Fullscreen Mode** and a built-in **virtual terminal keyboard** on mobile (`ESC`, `TAB`, `CTRL`, `ALT`, `^C`, `^D`, `^Z`, `^L`, arrow keys, QWERTY, symbols, and Enter).
- **Two-Tier Account Security:**
  - **Primary Root Admin (`root_admin`):** Can **only** be created, renamed, or password-reset locally via the CLI (`./manage.sh` or `manage.bat`). Protected against modification or deletion from the Web UI.
  - **Secondary Accounts (`admin` / `viewer`):** Can be managed both via CLI and inside the dashboard's **Accounts & Access** panel.
- **Zero-Friction Deployment:**
  - Automatically verifies the Rust toolchain, compiles the release binary when missing or modified, prompts for initial Primary Root Admin setup if unconfigured, checks port availability, and binds to port `2026`.

---

## Quick Start

### 1. Android (Termux Native)

> **Important:** Always clone and run inside Termux's internal storage directory (`~`). Android mounts `/sdcard` and `/storage` as `noexec`, which blocks executing shell scripts and compiled Rust binaries.

1. **Install dependencies in Termux:**
   ```bash
   pkg update && pkg upgrade -y
   pkg install -y git rust clang pkg-config openssl-tool
   ```

2. **Clone the repository into Termux home and enter the `termux/` folder:**
   ```bash
   cd ~
   git clone https://github.com/reyyksy/mirroring-server.git
   cd mirroring-server/termux
   ```

3. **Configure the Primary Root Admin account via CLI:**
   ```bash
   chmod +x manage.sh run.sh
   ./manage.sh
   ```

4. **Start the server (auto-compiles in release mode and binds to port `2026`):**
   ```bash
   ./run.sh
   ```

5. **Open the dashboard in your browser:**
   ```text
   http://localhost:2026
   ```

*(Optional)* To keep the server running in the background on Termux:
```bash
pkg install -y tmux
tmux new -s mirroring './run.sh'
# Press Ctrl+B then D to detach safely
```

---

### 2. Desktop / Server — Linux & macOS

1. **Install Rust (if not installed):**
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. **Clone the repository and enter the `desktop/` folder:**
   ```bash
   git clone https://github.com/reyyksy/mirroring-server.git
   cd mirroring-server/desktop
   ```

3. **Configure the Primary Root Admin account via interactive CLI:**
   ```bash
   chmod +x manage.sh run.sh
   ./manage.sh
   ```

4. **Run the server:**
   ```bash
   ./run.sh
   ```

5. **Open in your browser:**
   ```text
   http://<server-ip>:2026
   ```

---

### 3. Desktop / Server — Windows (PowerShell / CMD)

1. **Prerequisites (Rust Linker Setup):**
   Rust on Windows requires a linker to compile `.exe` binaries. If you encounter `error: linker 'link.exe' not found`, install the lightweight **GNU toolchain** (no Visual Studio required):
   ```powershell
   rustup toolchain install stable-x86_64-pc-windows-gnu
   rustup default stable-x86_64-pc-windows-gnu
   winget install BrechtSanders.WinLibs.POSIX.UCRT
   ```
   *(Reopen PowerShell after installing so `gcc.exe` is loaded into `PATH`.)*

2. **Clone the repository and enter `desktop\`:**
   ```powershell
   git clone https://github.com/reyyksy/mirroring-server.git
   cd mirroring-server\desktop
   ```

3. **Configure the Primary Root Admin account:**
   ```bat
   manage.bat
   ```

4. **Run the server:**
   ```bat
   run.bat
   ```

5. **Open in your browser:**
   ```text
   http://<server-ip>:2026
   ```

---

## CLI Account Management (`manage.sh` / `manage.bat`)

Run `./manage.sh` (or `manage.bat` on Windows) without arguments for the interactive menu, or pass subcommands directly from inside either `termux/` or `desktop/`:

```bash
# Linux / macOS / Termux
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

---

## Environment Variables

| Variable | Default | Description |
|---|---|---|
| `PORT` | `2026` | HTTP/WebSocket listening port |
| `HOST` | `0.0.0.0` | Bind interface address |
| `MIRRORING_DATA_DIR` | `./data` | Directory storing hashed credentials (`users.json`) |
| `MIRRORING_SHELL` | Auto (`$SHELL` / `bash` on Unix/Termux, `pwsh`/`powershell` on Windows) | Override the shell binary spawned by the web terminal |

---

## License

MIT
