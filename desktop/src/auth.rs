use anyhow::{anyhow, Context, Result};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    RootAdmin,
    Admin,
    Viewer,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::RootAdmin => "root_admin",
            Role::Admin => "admin",
            Role::Viewer => "viewer",
        }
    }

    pub fn from_str_input(s: &str) -> Result<Self> {
        match s.trim().to_lowercase().as_str() {
            "root_admin" | "root" | "primary" => Ok(Role::RootAdmin),
            "admin" => Ok(Role::Admin),
            "viewer" | "user" | "operator" => Ok(Role::Viewer),
            _ => Err(anyhow!("Invalid role '{}'. Use: admin or viewer", s)),
        }
    }

    pub fn can_use_terminal(&self) -> bool {
        matches!(self, Role::RootAdmin | Role::Admin)
    }

    pub fn can_manage_users(&self) -> bool {
        matches!(self, Role::RootAdmin | Role::Admin)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRecord {
    pub id: String,
    pub username: String,
    pub password_hash: String,
    pub role: Role,
    pub is_primary: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicUser {
    pub id: String,
    pub username: String,
    pub role: Role,
    pub is_primary: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&UserRecord> for PublicUser {
    fn from(u: &UserRecord) -> Self {
        Self {
            id: u.id.clone(),
            username: u.username.clone(),
            role: u.role.clone(),
            is_primary: u.is_primary,
            created_at: u.created_at,
            updated_at: u.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UserDatabase {
    pub users: Vec<UserRecord>,
}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub token: String,
    pub user_id: String,
    pub username: String,
    pub role: Role,
    pub is_primary: bool,
    pub expires_at: DateTime<Utc>,
}

pub struct AuthStore {
    db_path: PathBuf,
    db: RwLock<UserDatabase>,
    sessions: RwLock<HashMap<String, SessionInfo>>,
}

impl AuthStore {
    pub fn load_or_init(data_dir: impl AsRef<Path>) -> Result<Arc<Self>> {
        let dir = data_dir.as_ref();
        fs::create_dir_all(dir)
            .with_context(|| format!("Failed to create data directory {:?}", dir))?;

        let db_path = dir.join("users.json");
        let db = if db_path.exists() {
            let raw = fs::read_to_string(&db_path)
                .with_context(|| format!("Failed to read {:?}", db_path))?;
            serde_json::from_str::<UserDatabase>(&raw)
                .with_context(|| format!("Failed to parse {:?}", db_path))?
        } else {
            let empty = UserDatabase { users: Vec::new() };
            save_db_atomic(&db_path, &empty)?;
            empty
        };

        Ok(Arc::new(Self {
            db_path,
            db: RwLock::new(db),
            sessions: RwLock::new(HashMap::new()),
        }))
    }

    pub fn hash_password(password: &str) -> Result<String> {
        if password.len() < 4 {
            return Err(anyhow!("Password must be at least 4 characters long"));
        }
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();
        let hash = argon2
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| anyhow!("Password hashing error: {}", e))?
            .to_string();
        Ok(hash)
    }

    pub fn verify_password(password: &str, hash: &str) -> bool {
        let Ok(parsed) = PasswordHash::new(hash) else {
            return false;
        };
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    }

    pub async fn has_primary_admin(&self) -> bool {
        let db = self.db.read().await;
        db.users.iter().any(|u| u.is_primary)
    }

    pub async fn user_count(&self) -> usize {
        self.db.read().await.users.len()
    }

    pub async fn list_public_users(&self) -> Vec<PublicUser> {
        let db = self.db.read().await;
        db.users.iter().map(PublicUser::from).collect()
    }

    pub async fn authenticate(&self, username: &str, password: &str) -> Result<SessionInfo> {
        let uname = username.trim();
        let db = self.db.read().await;
        let user = db
            .users
            .iter()
            .find(|u| u.username.eq_ignore_ascii_case(uname))
            .ok_or_else(|| anyhow!("Invalid username or password"))?;

        if !Self::verify_password(password, &user.password_hash) {
            return Err(anyhow!("Invalid username or password"));
        }

        let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let session = SessionInfo {
            token: token.clone(),
            user_id: user.id.clone(),
            username: user.username.clone(),
            role: user.role.clone(),
            is_primary: user.is_primary,
            expires_at: Utc::now() + Duration::hours(24),
        };

        drop(db);
        let mut sessions = self.sessions.write().await;
        sessions.retain(|_, s| s.expires_at > Utc::now());
        sessions.insert(token, session.clone());
        Ok(session)
    }

    pub async fn validate_token(&self, token: &str) -> Option<SessionInfo> {
        let mut sessions = self.sessions.write().await;
        if let Some(s) = sessions.get(token) {
            if s.expires_at > Utc::now() {
                return Some(s.clone());
            }
        }
        sessions.remove(token);
        None
    }

    pub async fn logout(&self, token: &str) {
        self.sessions.write().await.remove(token);
    }

    pub async fn invalidate_user_sessions(&self, user_id: &str) {
        self.sessions
            .write()
            .await
            .retain(|_, s| s.user_id != user_id);
    }

    /// CLI-only: Create or update the primary root_admin account.
    pub async fn cli_set_primary_admin(&self, username: &str, password: &str) -> Result<PublicUser> {
        let uname = validate_username(username)?;
        let hash = Self::hash_password(password)?;
        let now = Utc::now();

        let mut db = self.db.write().await;
        if let Some(existing_other) = db
            .users
            .iter()
            .find(|u| !u.is_primary && u.username.eq_ignore_ascii_case(&uname))
        {
            return Err(anyhow!(
                "Username '{}' is already used by secondary account '{}'",
                uname,
                existing_other.id
            ));
        }

        let result = if let Some(primary) = db.users.iter_mut().find(|u| u.is_primary) {
            primary.username = uname;
            primary.password_hash = hash;
            primary.role = Role::RootAdmin;
            primary.updated_at = now;
            PublicUser::from(&*primary)
        } else {
            let record = UserRecord {
                id: Uuid::new_v4().to_string(),
                username: uname,
                password_hash: hash,
                role: Role::RootAdmin,
                is_primary: true,
                created_at: now,
                updated_at: now,
            };
            let pub_u = PublicUser::from(&record);
            db.users.insert(0, record);
            pub_u
        };

        save_db_atomic(&self.db_path, &db)?;
        Ok(result)
    }

    /// Create a secondary user (via Web UI or CLI). Cannot create primary root_admin.
    pub async fn create_secondary_user(
        &self,
        username: &str,
        password: &str,
        role: Role,
    ) -> Result<PublicUser> {
        if role == Role::RootAdmin {
            return Err(anyhow!(
                "Primary Root Admin can only be configured via ./manage.sh"
            ));
        }
        let uname = validate_username(username)?;
        let hash = Self::hash_password(password)?;
        let now = Utc::now();

        let mut db = self.db.write().await;
        if db
            .users
            .iter()
            .any(|u| u.username.eq_ignore_ascii_case(&uname))
        {
            return Err(anyhow!("Username '{}' already exists", uname));
        }

        let record = UserRecord {
            id: Uuid::new_v4().to_string(),
            username: uname,
            password_hash: hash,
            role,
            is_primary: false,
            created_at: now,
            updated_at: now,
        };
        let pub_u = PublicUser::from(&record);
        db.users.push(record);
        save_db_atomic(&self.db_path, &db)?;
        Ok(pub_u)
    }

    /// Update secondary user via Web UI or CLI. Primary admin is strictly locked out here.
    pub async fn update_secondary_user(
        &self,
        user_id: &str,
        new_username: Option<String>,
        new_password: Option<String>,
        new_role: Option<Role>,
        allow_primary_from_cli: bool,
    ) -> Result<PublicUser> {
        let mut db = self.db.write().await;

        let target_idx = db
            .users
            .iter()
            .position(|u| u.id == user_id || u.username.eq_ignore_ascii_case(user_id))
            .ok_or_else(|| anyhow!("User '{}' not found", user_id))?;

        if db.users[target_idx].is_primary && !allow_primary_from_cli {
            return Err(anyhow!(
                "Primary admin account is protected and can only be modified via ./manage.sh"
            ));
        }

        if let Some(ref uname_raw) = new_username {
            let uname = validate_username(uname_raw)?;
            if db
                .users
                .iter()
                .enumerate()
                .any(|(i, u)| i != target_idx && u.username.eq_ignore_ascii_case(&uname))
            {
                return Err(anyhow!("Username '{}' is already taken", uname));
            }
            db.users[target_idx].username = uname;
        }

        if let Some(ref pwd) = new_password {
            if !pwd.is_empty() {
                db.users[target_idx].password_hash = Self::hash_password(pwd)?;
            }
        }

        if let Some(role) = new_role {
            if !db.users[target_idx].is_primary && role == Role::RootAdmin {
                return Err(anyhow!(
                    "Cannot promote secondary user to Primary Root Admin via Web UI"
                ));
            }
            if !db.users[target_idx].is_primary {
                db.users[target_idx].role = role;
            }
        }

        db.users[target_idx].updated_at = Utc::now();
        let target_id = db.users[target_idx].id.clone();
        let pub_u = PublicUser::from(&db.users[target_idx]);
        save_db_atomic(&self.db_path, &db)?;
        drop(db);

        if new_password.is_some() {
            self.invalidate_user_sessions(&target_id).await;
        }

        Ok(pub_u)
    }

    pub async fn delete_secondary_user(&self, user_id: &str) -> Result<()> {
        let mut db = self.db.write().await;
        let target_idx = db
            .users
            .iter()
            .position(|u| u.id == user_id || u.username.eq_ignore_ascii_case(user_id))
            .ok_or_else(|| anyhow!("User '{}' not found", user_id))?;

        if db.users[target_idx].is_primary {
            return Err(anyhow!(
                "Primary admin account cannot be deleted. Manage it via ./manage.sh"
            ));
        }

        let removed = db.users.remove(target_idx);
        save_db_atomic(&self.db_path, &db)?;
        drop(db);

        self.invalidate_user_sessions(&removed.id).await;
        Ok(())
    }
}

fn validate_username(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 3 || trimmed.len() > 32 {
        return Err(anyhow!("Username must be between 3 and 32 characters"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    {
        return Err(anyhow!(
            "Username may only contain letters, numbers, '_', '-', or '.'"
        ));
    }
    Ok(trimmed.to_string())
}

fn save_db_atomic(path: &Path, db: &UserDatabase) -> Result<()> {
    let tmp_path = path.with_extension("json.tmp");
    let serialized = serde_json::to_string_pretty(db)?;
    fs::write(&tmp_path, serialized)
        .with_context(|| format!("Failed to write temp db {:?}", tmp_path))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    }

    fs::rename(&tmp_path, path)
        .with_context(|| format!("Failed to commit db {:?}", path))?;
    Ok(())
}
