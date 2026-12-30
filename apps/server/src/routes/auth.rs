//! Authentication endpoints: register, login, logout.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Json, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::Utc;
use papyrion_api::{LoginRequest, LoginResponse, RegisterRequest, UserProfile};
use papyrion_core::{new_id, DomainError};
use rusqlite::{params, OptionalExtension};

use crate::auth::{
    generate_token, hash_password, hash_token, token_expiry, verify_password, AuthUser,
};
use crate::db;
use crate::routes::{json_body, lock_db, AppError};
use crate::state::ServerState;

fn validate_username(raw: &str) -> Result<String, AppError> {
    let username = raw.trim();
    if username.is_empty() {
        return Err(AppError::validation("username must not be empty"));
    }
    if username.chars().count() > 64 {
        return Err(AppError::validation(
            "username must be at most 64 characters",
        ));
    }
    if username.chars().any(|c| c.is_control()) {
        return Err(AppError::validation(
            "username must not contain control characters",
        ));
    }
    Ok(username.to_string())
}

fn validate_password(raw: &str) -> Result<(), AppError> {
    if raw.is_empty() {
        return Err(AppError::validation("password must not be empty"));
    }
    if raw.len() > 1024 {
        return Err(AppError::validation("password is too long"));
    }
    Ok(())
}

fn map_insert_user_error(err: rusqlite::Error, username: &str) -> AppError {
    let message = err.to_string();
    if message.contains("UNIQUE") {
        AppError::from(DomainError::AlreadyExists(format!(
            "username already exists: {username}"
        )))
    } else {
        AppError::from(err)
    }
}

/// `POST /api/v1/auth/register`
pub async fn register(
    State(state): State<Arc<ServerState>>,
    payload: Result<Json<RegisterRequest>, JsonRejection>,
) -> Result<impl IntoResponse, AppError> {
    if !state.allow_registration {
        return Err(AppError::forbidden("user registration is disabled"));
    }
    let req = json_body(payload)?;
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let password_hash = hash_password(&req.password)?;

    let user_id = new_id();
    let created_at = Utc::now();
    let created_at_str = db::format_timestamp(created_at);

    {
        let conn = lock_db(&state)?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM users WHERE username = ?1",
                params![username],
                |row| row.get(0),
            )
            .optional()?;
        if existing.is_some() {
            return Err(AppError::from(DomainError::AlreadyExists(format!(
                "username already exists: {username}"
            ))));
        }
        conn.execute(
            "INSERT INTO users (id, username, password_hash, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![user_id, username, password_hash, created_at_str],
        )
        .map_err(|err| map_insert_user_error(err, &username))?;
    }

    Ok((
        StatusCode::CREATED,
        Json(UserProfile {
            id: user_id,
            username,
            created_at,
        }),
    ))
}

/// `POST /api/v1/auth/login`
pub async fn login(
    State(state): State<Arc<ServerState>>,
    payload: Result<Json<LoginRequest>, JsonRejection>,
) -> Result<Json<LoginResponse>, AppError> {
    let req = json_body(payload)?;
    let username = req.username.trim().to_string();
    if username.is_empty() || req.password.is_empty() {
        return Err(AppError::unauthorized("invalid username or password"));
    }

    let row: Option<(String, String, String, String)> = {
        let conn = lock_db(&state)?;
        conn.query_row(
            "SELECT id, username, password_hash, created_at FROM users WHERE username = ?1",
            params![username],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?
    };
    let Some((user_id, stored_username, password_hash, created_at_raw)) = row else {
        return Err(AppError::unauthorized("invalid username or password"));
    };

    let valid = verify_password(&req.password, &password_hash)?;
    if !valid {
        return Err(AppError::unauthorized("invalid username or password"));
    }

    let token = generate_token();
    let token_sha256 = hash_token(&token);
    let token_id = new_id();
    let now = Utc::now();
    let expires_at = token_expiry();
    let now_str = db::format_timestamp(now);
    let expires_at_str = db::format_timestamp(expires_at);

    {
        let conn = lock_db(&state)?;
        conn.execute(
            "INSERT INTO auth_tokens (id, user_id, token_sha256, label, expires_at, revoked_at, created_at) \
             VALUES (?1, ?2, ?3, NULL, ?4, NULL, ?5)",
            params![token_id, user_id, token_sha256, expires_at_str, now_str],
        )?;
    }

    let created_at = db::parse_timestamp(&created_at_raw)
        .ok_or_else(|| AppError::internal("malformed user timestamp"))?;

    Ok(Json(LoginResponse {
        token,
        user: UserProfile {
            id: user_id,
            username: stored_username,
            created_at,
        },
        expires_at,
    }))
}

/// `POST /api/v1/auth/logout` — revokes the current Bearer token.
pub async fn logout(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
) -> Result<StatusCode, AppError> {
    let now_str = db::now_string();
    {
        let conn = lock_db(&state)?;
        conn.execute(
            "UPDATE auth_tokens SET revoked_at = ?1 WHERE id = ?2",
            params![now_str, user.token_id],
        )?;
    }
    Ok(StatusCode::NO_CONTENT)
}
