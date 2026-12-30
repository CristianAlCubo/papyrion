//! Password hashing (Argon2id), opaque Bearer token handling, and the Axum
//! `AuthUser` extractor.

use std::sync::Arc;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::header;
use axum::http::request::Parts;
use chrono::{Duration, Utc};
use papyrion_core::DomainError;
use rand::RngCore;
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};

use crate::db;
use crate::routes::AppError;
use crate::state::ServerState;

/// Lifetime of issued Bearer tokens.
pub const TOKEN_TTL_DAYS: i64 = 30;

/// Hashes a password with Argon2id, returning a PHC string.
pub fn hash_password(password: &str) -> Result<String, DomainError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| DomainError::Internal(format!("password hash failed: {err}")))
}

/// Verifies a password against an Argon2id PHC string.
pub fn verify_password(password: &str, password_hash: &str) -> Result<bool, DomainError> {
    let parsed = PasswordHash::new(password_hash)
        .map_err(|err| DomainError::Internal(format!("invalid stored password hash: {err}")))?;
    match Argon2::default().verify_password(password.as_bytes(), &parsed) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(err) => Err(DomainError::Internal(format!(
            "password verification failed: {err}"
        ))),
    }
}

/// Generates a 256-bit opaque token as lowercase hex (64 chars).
pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// SHA-256 hex digest of a token; only this digest is persisted.
pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
}

/// Constant-time byte comparison helper for token/hash comparisons.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Computes a token expiration timestamp `TOKEN_TTL_DAYS` from now.
pub fn token_expiry() -> chrono::DateTime<Utc> {
    Utc::now() + Duration::days(TOKEN_TTL_DAYS)
}

/// Authenticated user extracted from `Authorization: Bearer <token>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthUser {
    pub id: String,
    pub username: String,
    /// Row id of the current token, used by logout revocation.
    pub token_id: String,
}

impl FromRequestParts<Arc<ServerState>> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<ServerState>,
    ) -> Result<Self, Self::Rejection> {
        let header_value = parts
            .headers
            .get(header::AUTHORIZATION)
            .ok_or_else(|| AppError::unauthorized("missing Authorization header"))?;
        let header_str = header_value
            .to_str()
            .map_err(|_| AppError::unauthorized("invalid Authorization header encoding"))?;
        let token = header_str
            .split_once(' ')
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, rest)| rest.trim())
            .filter(|token| !token.is_empty())
            .ok_or_else(|| AppError::unauthorized("expected 'Authorization: Bearer <token>'"))?;

        let token_sha256 = hash_token(token);
        let row: Option<(String, String, Option<String>, String, String)> = {
            let conn = state
                .db
                .lock()
                .map_err(|_| AppError::internal("database mutex poisoned"))?;
            conn.query_row(
                "SELECT t.id, t.expires_at, t.revoked_at, u.id, u.username \
                 FROM auth_tokens t JOIN users u ON u.id = t.user_id \
                 WHERE t.token_sha256 = ?1",
                rusqlite::params![token_sha256],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(|err| AppError::internal(format!("token lookup failed: {err}")))?
        };

        let Some((token_id, expires_at, revoked_at, user_id, username)) = row else {
            return Err(AppError::unauthorized("invalid or unknown token"));
        };
        if revoked_at.is_some() {
            return Err(AppError::unauthorized("token has been revoked"));
        }
        let expires_at = db::parse_timestamp(&expires_at)
            .ok_or_else(|| AppError::internal("stored token expiry is malformed"))?;
        if expires_at <= Utc::now() {
            return Err(AppError::unauthorized("token has expired"));
        }

        Ok(AuthUser {
            id: user_id,
            username,
            token_id,
        })
    }
}
