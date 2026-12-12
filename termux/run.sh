#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

BIN_PATH="$SCRIPT_DIR/target/release/mirroring-monitor"
export MIRRORING_DATA_DIR="${MIRRORING_DATA_DIR:-$SCRIPT_DIR/data}"
export HOST="${HOST:-0.0.0.0}"
export PORT="${PORT:-2026}"

GREEN='\033[0;32m'
CYAN='\033[0;36m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
BOLD='\033[1m'
NC='\033[0m'

is_termux() {
    [ -n "${TERMUX_VERSION:-}" ] || [[ "${PREFIX:-}" == *"com.termux"* ]]
}

echo -e "${BOLD}${CYAN}[MIRRORING] Pre-flight system check...${NC}"

# 0. Termux noexec filesystem check
if is_termux && [[ "$SCRIPT_DIR" == /sdcard* || "$SCRIPT_DIR" == /storage/* ]]; then
    echo -e "${RED}[ERROR] Cannot execute binaries inside /sdcard or /storage on Android (mounted as noexec).${NC}"
    echo -e "Move this project to Termux home directory first: ${BOLD}mv \"$SCRIPT_DIR\" ~/mirroring-server${NC}"
    exit 1
fi

# 1. Verify Rust toolchain
if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
    echo -e "${RED}[ERROR] Rust toolchain (rustc / cargo) is not installed.${NC}"
    if is_termux; then
        echo "Please install Rust on Termux first: pkg update && pkg install -y rust clang pkg-config openssl-tool"
    else
        echo "Please install Rust first: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    fi
    exit 1
fi

# 2. Check if binary exists or source files are newer (fresh clone auto-compile)
NEED_COMPILE=0
if [ ! -x "$BIN_PATH" ]; then
    echo -e "${YELLOW}[CHECK] Release binary not found (fresh clone detected).${NC}"
    NEED_COMPILE=1
elif [ -n "$(find "$SCRIPT_DIR/src" "$SCRIPT_DIR/web" "$SCRIPT_DIR/Cargo.toml" -newer "$BIN_PATH" 2>/dev/null)" ]; then
    echo -e "${YELLOW}[CHECK] Source changes detected since last build.${NC}"
    NEED_COMPILE=1
fi

if [ "$NEED_COMPILE" -eq 1 ]; then
    echo -e "${CYAN}[BUILD] Compiling Rust binary in release mode...${NC}"
    cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
    echo -e "${GREEN}[BUILD] Compilation succeeded.${NC}"
else
    echo -e "${GREEN}[CHECK] Release binary is up-to-date.${NC}"
fi

# 3. Verify primary admin account is initialized
if ! "$BIN_PATH" check-init >/dev/null 2>&1; then
    echo ""
    echo -e "${YELLOW}[SETUP] Primary Admin account is not configured yet.${NC}"
    echo -e "        Launching interactive setup via ${BOLD}./manage.sh${NC}..."
    echo ""
    read -r -p "Primary Admin Username (e.g. admin): " init_user
    while true; do
        read -r -s -p "Primary Admin Password (min 4 chars): " init_pass
        echo ""
        if [ "${#init_pass}" -lt 4 ]; then
            echo -e "${YELLOW}[WARN] Password must be at least 4 characters.${NC}"
            continue
        fi
        read -r -s -p "Confirm Password: " init_pass2
        echo ""
        if [ "$init_pass" != "$init_pass2" ]; then
            echo -e "${YELLOW}[WARN] Passwords do not match. Try again.${NC}"
            continue
        fi
        break
    done
    "$BIN_PATH" set-primary "$init_user" "$init_pass"
fi

# 4. Check if target port is free
if command -v ss >/dev/null 2>&1; then
    if ss -tuln 2>/dev/null | grep -qE ":${PORT}\b"; then
        echo -e "${RED}[ERROR] Port ${PORT} is already in use.${NC}"
        echo "Stop the existing process or run with another port: PORT=2027 ./run.sh"
        exit 1
    fi
fi

echo -e "${GREEN}[READY] Starting Mirroring Monitor on http://${HOST}:${PORT}${NC}"
exec "$BIN_PATH"
