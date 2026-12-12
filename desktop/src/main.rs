mod auth;
mod monitor;
mod routes;
mod terminal;

use anyhow::{anyhow, Result};
use auth::{AuthStore, Role};
use monitor::SystemMonitor;
use routes::{build_router, AppState};
use std::{env, net::SocketAddr, path::PathBuf, sync::Arc};
use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    let data_dir = env::var("MIRRORING_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./data"));

    let auth = AuthStore::load_or_init(&data_dir)?;

    if args.len() > 1 {
        return handle_cli(&args[1..], auth).await;
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    if !auth.has_primary_admin().await {
        eprintln!("================================================================");
        eprintln!(" [ERROR] Primary Admin account is not configured yet!");
        eprintln!(" Run ./manage.sh first to set up your primary admin credentials.");
        eprintln!("================================================================");
        std::process::exit(1);
    }

    let port: u16 = env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(2026);
    let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let addr: SocketAddr = format!("{}:{}", host, port).parse()?;

    let monitor = Arc::new(SystemMonitor::new());
    let state = AppState { auth, monitor };
    let app = build_router(state);

    let listener = TcpListener::bind(addr).await?;
    info!("Mirroring Monitor listening on http://{}", addr);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn handle_cli(args: &[String], auth: Arc<AuthStore>) -> Result<()> {
    match args[0].as_str() {
        "check-init" => {
            if auth.has_primary_admin().await {
                println!("INITIALIZED");
                std::process::exit(0);
            } else {
                println!("UNINITIALIZED");
                std::process::exit(2);
            }
        }
        "set-primary" => {
            if args.len() < 3 {
                return Err(anyhow!("Usage: mirroring-monitor set-primary <username> <password>"));
            }
            let user = auth.cli_set_primary_admin(&args[1], &args[2]).await?;
            println!(
                "OK: Primary Root Admin configured -> username='{}' (id={})",
                user.username, user.id
            );
            Ok(())
        }
        "create-user" => {
            if args.len() < 4 {
                return Err(anyhow!(
                    "Usage: mirroring-monitor create-user <username> <password> <admin|viewer>"
                ));
            }
            let role = Role::from_str_input(&args[3])?;
            let user = auth
                .create_secondary_user(&args[1], &args[2], role)
                .await?;
            println!(
                "OK: Created account '{}' with role '{}' (id={})",
                user.username,
                user.role.as_str(),
                user.id
            );
            Ok(())
        }
        "update-user" => {
            if args.len() < 3 {
                return Err(anyhow!(
                    "Usage: mirroring-monitor update-user <username_or_id> [--username <new>] [--password <new>] [--role <admin|viewer>]"
                ));
            }
            let target = &args[1];
            let mut new_user = None;
            let mut new_pass = None;
            let mut new_role = None;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--username" if i + 1 < args.len() => {
                        new_user = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--password" if i + 1 < args.len() => {
                        new_pass = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--role" if i + 1 < args.len() => {
                        new_role = Some(Role::from_str_input(&args[i + 1])?);
                        i += 2;
                    }
                    other => {
                        return Err(anyhow!("Unknown or incomplete flag '{}'", other));
                    }
                }
            }

            let updated = auth
                .update_secondary_user(target, new_user, new_pass, new_role, true)
                .await?;
            println!(
                "OK: Updated account '{}' (role={}, primary={})",
                updated.username,
                updated.role.as_str(),
                updated.is_primary
            );
            Ok(())
        }
        "delete-user" => {
            if args.len() < 2 {
                return Err(anyhow!("Usage: mirroring-monitor delete-user <username_or_id>"));
            }
            auth.delete_secondary_user(&args[1]).await?;
            println!("OK: Deleted account '{}'", args[1]);
            Ok(())
        }
        "list-users" => {
            let users = auth.list_public_users().await;
            if users.is_empty() {
                println!("No users configured yet.");
            } else {
                println!(
                    "{:<36}  {:<18}  {:<12}  {:<8}",
                    "ID", "USERNAME", "ROLE", "PRIMARY"
                );
                println!("{}", "-".repeat(80));
                for u in users {
                    println!(
                        "{:<36}  {:<18}  {:<12}  {:<8}",
                        u.id,
                        u.username,
                        u.role.as_str(),
                        if u.is_primary { "YES" } else { "NO" }
                    );
                }
            }
            Ok(())
        }
        unknown => Err(anyhow!("Unknown CLI command: {}", unknown)),
    }
}
