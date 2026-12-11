# Mirroring Monitor

Lightweight, self-hosted server telemetry dashboard, remote web PTY terminal, and role-based account manager written in **Rust** (`axum`, `sysinfo`, `portable-pty`, `argon2`).

## Key Features

- **Real-Time Server Telemetry (2s Live Stream):**
  - Global & per-core CPU utilization, clock frequencies, and 1m/5m/15m load averages.
  - Physical RAM & Swap usage breakdown.
  - Mounted filesystems & disk storage capacity/utilization.
  - Live network interface RX/TX throughput rates and cumulative counters.
  - Top active processes filterable by name or PID, plus hardware thermal sensors.
- **Interactive Remote Web Terminal:**
  - Full-duplex PTY shell (`xterm.js` over WebSocket) bound directly to the host shell with terminal resizing support.
- **Two-Tier Account Security:**
  - **Primary Root Admin (`root_admin`):** Can **only** be created, renamed, or password-reset locally via the interactive CLI (`./manage.sh`). Locked against modification or deletion from the web UI.
  - **Secondary Accounts (`admin` / `viewer`):** Can be managed both via `./manage.sh` and inside the dashboard's **Accounts & Access** panel.
- **Zero-Friction Deployment (`./run.sh`):**
  - Automatically checks Rust toolchain availability, compiles the release binary if missing (e.g., fresh `git clone`), prompts for initial Primary Admin setup if unconfigured, and binds to port `2026`.

## Quick Start

1. **Clone the repository:**
   ```bash
   git clone <your-repo-url>
   cd mirroring
   ```

2. **Configure the Primary Root Admin account via interactive CLI:**
   ```bash
   chmod +x manage.sh run.sh
   ./manage.sh
   ```

3. **Run the server (auto-compiles if needed and serves on port `2026`):**
   ```bash
   ./run.sh
   ```

4. **Open in your browser:**
   ```
   http://<server-ip>:2026
   ```

## CLI Account Management (`./manage.sh`)

Run `./manage.sh` without arguments for the interactive menu, or pass subcommands directly:

```bash
./manage.sh set-primary <username> <password>
./manage.sh list-users
./manage.sh create-user <username> <password> <admin|viewer>
./manage.sh update-user <username_or_id> --password <new_password>
./manage.sh delete-user <username_or_id>
```

## Environment Variables

| Variable | Default | Description |
|---|---|---|
| `PORT` | `2026` | HTTP/WebSocket listening port |
| `HOST` | `0.0.0.0` | Bind interface address |
| `MIRRORING_DATA_DIR` | `./data` | Directory storing hashed credentials (`users.json`) |

## License

MIT
