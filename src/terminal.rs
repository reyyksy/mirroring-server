use axum::extract::ws::{Message, WebSocket};
use futures::{SinkExt, StreamExt};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::Deserialize;
use std::{
    io::{Read, Write},
    sync::Arc,
};
use tokio::sync::mpsc;
use tracing::{error, info, warn};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum ClientPtyMsg {
    Input { data: String },
    Resize { cols: u16, rows: u16 },
    Ping,
}

fn detect_default_shell() -> (String, Vec<String>) {
    if let Ok(custom) = std::env::var("MIRRORING_SHELL") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return (trimmed.to_string(), Vec::new());
        }
    }

    #[cfg(target_os = "windows")]
    {
        // Prefer PowerShell 7 (pwsh.exe), then Windows PowerShell (powershell.exe), fallback to cmd.exe
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let pwsh = dir.join("pwsh.exe");
                if pwsh.is_file() {
                    return (
                        pwsh.to_string_lossy().into_owned(),
                        vec!["-NoLogo".to_string()],
                    );
                }
            }
        }
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let win_ps = format!(
            r"{}\System32\WindowsPowerShell\v1.0\powershell.exe",
            sys_root
        );
        if std::path::Path::new(&win_ps).is_file() {
            return (win_ps, vec!["-NoLogo".to_string()]);
        }
        let comspec = std::env::var("ComSpec")
            .unwrap_or_else(|_| format!(r"{}\System32\cmd.exe", sys_root));
        return (comspec, Vec::new());
    }

    #[cfg(not(target_os = "windows"))]
    {
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty() && std::path::Path::new(s).exists())
            .or_else(|| {
                if std::path::Path::new("/bin/bash").exists() {
                    Some("/bin/bash".to_string())
                } else {
                    Some("/bin/sh".to_string())
                }
            })
            .unwrap_or_else(|| "/bin/sh".to_string());
        (shell, Vec::new())
    }
}

pub async fn handle_terminal_ws(socket: WebSocket, username: String) {
    let pty_system = native_pty_system();
    let pair = match pty_system.openpty(PtySize {
        rows: 28,
        cols: 100,
        pixel_width: 0,
        pixel_height: 0,
    }) {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to open PTY for {}: {}", username, e);
            return;
        }
    };

    let (shell, shell_args) = detect_default_shell();

    let mut cmd = CommandBuilder::new(&shell);
    for arg in &shell_args {
        cmd.arg(arg);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    if let Ok(cwd) = std::env::current_dir() {
        cmd.cwd(cwd);
    }

    let mut child = match pair.slave.spawn_command(cmd) {
        Ok(c) => c,
        Err(e) => {
            error!("Failed to spawn shell '{}' for {}: {}", shell, username, e);
            return;
        }
    };
    drop(pair.slave);

    let mut reader = match pair.master.try_clone_reader() {
        Ok(r) => r,
        Err(e) => {
            error!("Failed to clone PTY reader: {}", e);
            let _ = child.kill();
            return;
        }
    };

    let writer = match pair.master.take_writer() {
        Ok(w) => w,
        Err(e) => {
            error!("Failed to acquire PTY writer: {}", e);
            let _ = child.kill();
            return;
        }
    };

    info!(
        "Web terminal session started for user '{}' using '{}'",
        username, shell
    );

    let (tx_out, mut rx_out) = mpsc::unbounded_channel::<Message>();
    let (tx_in, mut rx_in) = mpsc::unbounded_channel::<Vec<u8>>();

    // Blocking thread: read from PTY master -> send to WebSocket channel
    let tx_out_reader = tx_out.clone();
    let reader_handle = tokio::task::spawn_blocking(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx_out_reader
                        .send(Message::Binary(buf[..n].to_vec()))
                        .is_err()
                    {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    // Blocking thread: receive keystrokes -> write to PTY master
    let writer_handle = tokio::task::spawn_blocking(move || {
        let mut writer = writer;
        while let Some(bytes) = rx_in.blocking_recv() {
            if writer.write_all(&bytes).is_err() {
                break;
            }
            let _ = writer.flush();
        }
    });

    let master_arc = Arc::new(std::sync::Mutex::new(pair.master));
    let (mut ws_sender, mut ws_receiver) = socket.split();

    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx_out.recv().await {
            if ws_sender.send(msg).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = ws_receiver.next().await {
        match msg {
            Message::Text(text) => {
                if let Ok(parsed) = serde_json::from_str::<ClientPtyMsg>(&text) {
                    match parsed {
                        ClientPtyMsg::Input { data } => {
                            let _ = tx_in.send(data.into_bytes());
                        }
                        ClientPtyMsg::Resize { cols, rows } => {
                            if cols > 0 && rows > 0 {
                                if let Ok(m) = master_arc.lock() {
                                    let _ = m.resize(PtySize {
                                        rows: rows.min(500),
                                        cols: cols.min(500),
                                        pixel_width: 0,
                                        pixel_height: 0,
                                    });
                                }
                            }
                        }
                        ClientPtyMsg::Ping => {
                            let _ = tx_out.send(Message::Text(r#"{"type":"pong"}"#.to_string()));
                        }
                    }
                } else {
                    let _ = tx_in.send(text.into_bytes());
                }
            }
            Message::Binary(bin) => {
                let _ = tx_in.send(bin);
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    drop(tx_in);
    let _ = child.kill();
    let _ = child.wait();
    send_task.abort();
    reader_handle.abort();
    writer_handle.abort();
    warn!("Web terminal session closed for user '{}'", username);
}
