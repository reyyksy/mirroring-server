#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

BIN_PATH="$SCRIPT_DIR/target/release/mirroring-monitor"
export MIRRORING_DATA_DIR="${MIRRORING_DATA_DIR:-$SCRIPT_DIR/data}"

# Colors
GREEN='\033[0;32m'
CYAN='\033[0;36m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
BOLD='\033[1m'
NC='\033[0m'

is_termux() {
    [ -n "${TERMUX_VERSION:-}" ] || [[ "${PREFIX:-}" == *"com.termux"* ]]
}

check_exec_mount() {
    if is_termux && [[ "$SCRIPT_DIR" == /sdcard* || "$SCRIPT_DIR" == /storage/* ]]; then
        echo -e "${RED}[ERROR] Cannot execute binaries inside /sdcard or /storage on Android (mounted as noexec).${NC}"
        echo -e "Move this project to Termux home directory first: ${BOLD}mv \"$SCRIPT_DIR\" ~/mirroring-server${NC}"
        exit 1
    fi
}

ensure_toolchain() {
    if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
        echo -e "${RED}[ERROR] Rust toolchain (rustc/cargo) is not installed.${NC}"
        if is_termux; then
            echo "Install on Termux via: pkg update && pkg install -y rust clang pkg-config openssl-tool"
        else
            echo "Install via: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
        fi
        exit 1
    fi
}

ensure_compiled() {
    check_exec_mount
    ensure_toolchain
    if [ ! -x "$BIN_PATH" ] || [ -n "$(find "$SCRIPT_DIR/src" "$SCRIPT_DIR/web" "$SCRIPT_DIR/Cargo.toml" -newer "$BIN_PATH" 2>/dev/null)" ]; then
        echo -e "${CYAN}[BUILD] Compiling Mirroring Monitor (release mode)...${NC}"
        cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
        echo -e "${GREEN}[BUILD] Binary ready at $BIN_PATH${NC}"
    fi
}

prompt_password() {
    local prompt_label="$1"
    local p1=""
    local p2=""
    while true; do
        read -r -s -p "$prompt_label: " p1 >&2
        echo "" >&2
        if [ "${#p1}" -lt 4 ]; then
            echo -e "${YELLOW}[WARN] Password must be at least 4 characters.${NC}" >&2
            continue
        fi
        read -r -s -p "Confirm password: " p2 >&2
        echo "" >&2
        if [ "$p1" != "$p2" ]; then
            echo -e "${YELLOW}[WARN] Passwords do not match. Try again.${NC}" >&2
            continue
        fi
        printf '%s' "$p1"
        return 0
    done
}

# Non-interactive subcommand passthrough if arguments are passed
if [ $# -gt 0 ]; then
    ensure_compiled
    exec "$BIN_PATH" "$@"
fi

ensure_compiled

while true; do
    echo ""
    echo -e "${BOLD}${CYAN}=====================================================${NC}"
    echo -e "${BOLD}   MIRRORING MONITOR — ACCOUNT & ACCESS CLI MANAGER  ${NC}"
    echo -e "${BOLD}${CYAN}=====================================================${NC}"
    echo -e " Data Dir : ${YELLOW}$MIRRORING_DATA_DIR${NC}"
    if "$BIN_PATH" check-init >/dev/null 2>&1; then
        echo -e " Primary  : ${GREEN}CONFIGURED (Ready)${NC}"
    else
        echo -e " Primary  : ${RED}NOT CONFIGURED (Setup Required)${NC}"
    fi
    echo "-----------------------------------------------------"
    echo "  1) Set / Reset Primary Root Admin (CLI Exclusive)"
    echo "  2) List All Dashboard Accounts"
    echo "  3) Create Secondary Account (admin / viewer)"
    echo "  4) Update Secondary Account (username / password / role)"
    echo "  5) Delete Secondary Account"
    echo "  0) Exit"
    echo "-----------------------------------------------------"
    read -r -p "Select option [0-5]: " choice

    case "$choice" in
        1)
            echo ""
            echo -e "${CYAN}--- Configure Primary Root Admin ---${NC}"
            read -r -p "Primary Admin Username (e.g. admin): " p_user
            p_pass="$(prompt_password "Primary Admin Password")"
            "$BIN_PATH" set-primary "$p_user" "$p_pass"
            ;;
        2)
            echo ""
            "$BIN_PATH" list-users
            ;;
        3)
            echo ""
            echo -e "${CYAN}--- Create Secondary Account ---${NC}"
            read -r -p "Username: " s_user
            s_pass="$(prompt_password "Password")"
            read -r -p "Role [admin/viewer] (default: admin): " s_role
            s_role="${s_role:-admin}"
            "$BIN_PATH" create-user "$s_user" "$s_pass" "$s_role"
            ;;
        4)
            echo ""
            "$BIN_PATH" list-users
            echo ""
            read -r -p "Target Username or ID to update: " t_id
            read -r -p "New Username (leave empty to keep): " n_user
            read -r -p "Change Password? [y/N]: " chg_pw
            cmd=("$BIN_PATH" "update-user" "$t_id")
            if [ -n "$n_user" ]; then
                cmd+=("--username" "$n_user")
            fi
            if [[ "$chg_pw" =~ ^[Yy]$ ]]; then
                n_pass="$(prompt_password "New Password")"
                cmd+=("--password" "$n_pass")
            fi
            read -r -p "New Role [admin/viewer] (leave empty to keep): " n_role
            if [ -n "$n_role" ]; then
                cmd+=("--role" "$n_role")
            fi
            "${cmd[@]}"
            ;;
        5)
            echo ""
            "$BIN_PATH" list-users
            echo ""
            read -r -p "Target Username or ID to delete: " d_id
            read -r -p "Confirm delete '$d_id'? [y/N]: " confirm_del
            if [[ "$confirm_del" =~ ^[Yy]$ ]]; then
                "$BIN_PATH" delete-user "$d_id"
            else
                echo "Cancelled."
            fi
            ;;
        0)
            echo "Bye."
            exit 0
            ;;
        *)
            echo -e "${YELLOW}Invalid option. Choose 0-5.${NC}"
            ;;
    esac
done
