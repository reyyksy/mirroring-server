use crate::auth::{AuthStore, Role, SessionInfo};
use crate::monitor::SystemMonitor;
use crate::terminal::handle_terminal_ws;
use axum::{
    extract::{
        ws::WebSocketUpgrade,
        Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tower_http::cors::CorsLayer;

const INDEX_HTML: &str = include_str!("../web/index.html");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const APP_JS: &str = include_str!("../web/app.js");

#[derive(Clone)]
pub struct AppState {
    pub auth: Arc<AuthStore>,
    pub monitor: Arc<SystemMonitor>,
}

#[derive(Serialize)]
struct ApiError {
    error: String,
}

fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(ApiError { error: msg.into() })).into_response()
}

fn extract_token(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    if let Some(auth_val) = headers.get(header::AUTHORIZATION) {
        if let Ok(s) = auth_val.to_str() {
            if let Some(stripped) = s.strip_prefix("Bearer ") {
                let t = stripped.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    if let Some(cookie_val) = headers.get(header::COOKIE) {
        if let Ok(s) = cookie_val.to_str() {
            for part in s.split(';') {
                let trimmed = part.trim();
                if let Some(val) = trimmed.strip_prefix("mirroring_token=") {
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    if let Some(qt) = query_token {
        if !qt.trim().is_empty() {
            return Some(qt.trim().to_string());
        }
    }
    None
}

async fn require_session(state: &AppState, headers: &HeaderMap, query_token: Option<&str>) -> Result<SessionInfo, Response> {
    let token = extract_token(headers, query_token)
        .ok_or_else(|| err_resp(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    state
        .auth
        .validate_token(&token)
        .await
        .ok_or_else(|| err_resp(StatusCode::UNAUTHORIZED, "Session expired or invalid"))
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/styles.css", get(serve_css))
        .route("/app.js", get(serve_js))
        .route("/api/health", get(api_health))
        .route("/api/auth/login", post(api_login))
        .route("/api/auth/logout", post(api_logout))
        .route("/api/auth/me", get(api_me))
        .route("/api/metrics", get(api_metrics))
        .route("/api/users", get(api_list_users).post(api_create_user))
        .route("/api/users/:id", put(api_update_user).delete(api_delete_user))
        .route("/ws/terminal", get(ws_terminal))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn serve_index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn serve_css() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], STYLES_CSS)
}

async fn serve_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        APP_JS,
    )
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    initialized: bool,
    user_count: usize,
}

async fn api_health(State(state): State<AppState>) -> impl IntoResponse {
    let initialized = state.auth.has_primary_admin().await;
    let user_count = state.auth.user_count().await;
    Json(HealthResponse {
        status: "ok",
        initialized,
        user_count,
    })
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    token: String,
    username: String,
    role: Role,
    is_primary: bool,
    can_use_terminal: bool,
    can_manage_users: bool,
    expires_at: String,
}

async fn api_login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Response {
    match state
        .auth
        .authenticate(&payload.username, &payload.password)
        .await
    {
        Ok(session) => {
            let cookie = format!(
                "mirroring_token={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=86400",
                session.token
            );
            let body = LoginResponse {
                token: session.token,
                username: session.username,
                can_use_terminal: session.role.can_use_terminal(),
                can_manage_users: session.role.can_manage_users(),
                role: session.role,
                is_primary: session.is_primary,
                expires_at: session.expires_at.to_rfc3339(),
            };
            ([(header::SET_COOKIE, cookie)], Json(body)).into_response()
        }
        Err(e) => err_resp(StatusCode::UNAUTHORIZED, e.to_string()),
    }
}

async fn api_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = extract_token(&headers, None) {
        state.auth.logout(&token).await;
    }
    let clear_cookie = "mirroring_token=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0";
    (
        [(header::SET_COOKIE, clear_cookie)],
        Json(serde_json::json!({ "ok": true })),
    )
        .into_response()
}

#[derive(Serialize)]
struct MeResponse {
    user_id: String,
    username: String,
    role: Role,
    is_primary: bool,
    can_use_terminal: bool,
    can_manage_users: bool,
    expires_at: String,
}

async fn api_me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let session = match require_session(&state, &headers, None).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    Json(MeResponse {
        user_id: session.user_id,
        username: session.username,
        can_use_terminal: session.role.can_use_terminal(),
        can_manage_users: session.role.can_manage_users(),
        role: session.role,
        is_primary: session.is_primary,
        expires_at: session.expires_at.to_rfc3339(),
    })
    .into_response()
}

async fn api_metrics(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = require_session(&state, &headers, None).await {
        return r;
    }
    let snapshot = tokio::task::spawn_blocking(move || state.monitor.collect())
        .await
        .expect("Failed to join monitor task");
    Json(snapshot).into_response()
}

async fn api_list_users(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let session = match require_session(&state, &headers, None).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if !session.role.can_manage_users() {
        return err_resp(StatusCode::FORBIDDEN, "Insufficient permissions to view accounts");
    }
    let users = state.auth.list_public_users().await;
    Json(serde_json::json!({ "users": users })).into_response()
}

#[derive(Deserialize)]
struct CreateUserRequest {
    username: String,
    password: String,
    role: String,
}

async fn api_create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateUserRequest>,
) -> Response {
    let session = match require_session(&state, &headers, None).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if !session.role.can_manage_users() {
        return err_resp(StatusCode::FORBIDDEN, "Insufficient permissions to create accounts");
    }

    let role = match Role::from_str_input(&payload.role) {
        Ok(r) => r,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    };

    match state
        .auth
        .create_secondary_user(&payload.username, &payload.password, role)
        .await
    {
        Ok(user) => (StatusCode::CREATED, Json(user)).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct UpdateUserRequest {
    username: Option<String>,
    password: Option<String>,
    role: Option<String>,
}

async fn api_update_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(payload): Json<UpdateUserRequest>,
) -> Response {
    let session = match require_session(&state, &headers, None).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if !session.role.can_manage_users() {
        return err_resp(StatusCode::FORBIDDEN, "Insufficient permissions to update accounts");
    }

    let parsed_role = match payload.role {
        Some(ref r_str) => match Role::from_str_input(r_str) {
            Ok(r) => Some(r),
            Err(e) => return err_resp(StatusCode::BAD_REQUEST, e.to_string()),
        },
        None => None,
    };

    // Strict security rule: Web UI NEVER passes allow_primary_from_cli = true
    match state
        .auth
        .update_secondary_user(&id, payload.username, payload.password, parsed_role, false)
        .await
    {
        Ok(user) => Json(user).into_response(),
        Err(e) => err_resp(StatusCode::FORBIDDEN, e.to_string()),
    }
}

async fn api_delete_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let session = match require_session(&state, &headers, None).await {
        Ok(s) => s,
        Err(r) => return r,
    };
    if !session.role.can_manage_users() {
        return err_resp(StatusCode::FORBIDDEN, "Insufficient permissions to delete accounts");
    }

    match state.auth.delete_secondary_user(&id).await {
        Ok(()) => Json(serde_json::json!({ "ok": true })).into_response(),
        Err(e) => err_resp(StatusCode::FORBIDDEN, e.to_string()),
    }
}

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

async fn ws_terminal(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let session = match require_session(&state, &headers, query.token.as_deref()).await {
        Ok(s) => s,
        Err(r) => return r,
    };

    if !session.role.can_use_terminal() {
        return err_resp(
            StatusCode::FORBIDDEN,
            "Viewer role does not have interactive terminal permissions",
        );
    }

    let uname = session.username;
    ws.on_upgrade(move |socket| handle_terminal_ws(socket, uname))
}
