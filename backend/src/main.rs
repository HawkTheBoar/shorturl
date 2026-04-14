use axum::{
    extract::{Extension, Json, Path},
    http::{Response, StatusCode},
    response::{IntoResponse, Redirect},
    routing::{get, post},
    Router,
};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::{SqliteConnectOptions, SqlitePoolOptions}, Pool, Sqlite, SqlitePool};
use std::str::FromStr;
use std::{env, net::SocketAddr, sync::Arc};
use tracing::{error, info};

/// Number of bytes to keep from the 64-bit xxHash (6 bytes == 48 bits).
const TRUNCATED_BYTES: usize = 6;
/// Max attempts when collision occurs (original + up to 4 salted retries = 5 total attempts).
const MAX_ATTEMPTS: usize = 5;

#[derive(Clone)]
struct AppState {
    pool: Pool<Sqlite>,
    domain: String,
}

#[derive(Debug, Deserialize)]
struct ShortenRequest {
    url: String,
}

#[derive(Debug, Serialize)]
struct ShortenResponse {
    short_url: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    // Read DB URL and domain from env (provide defaults).
    let database_url =
        env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite:shortener.db".to_string());
    let domain = env::var("DOMAIN").expect("DOMAIN env var is undefined");

    // Create pool (create_if_missing ensures the DB file is created automatically)
    let connect_opts = SqliteConnectOptions::from_str(&database_url)?.create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_opts)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    // Ensure table exists
    let state = Arc::new(AppState { pool, domain });

    let app = Router::new()
        .route("/shorten", post(handle_shorten))
        .route("/:hash", get(handle_get))
        .layer(Extension(state));

    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    info!("listening on http://{}", addr);
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await?;

    Ok(())
}

async fn handle_shorten(
    Extension(state): Extension<Arc<AppState>>,
    Json(payload): Json<ShortenRequest>,
) -> impl IntoResponse {
    // Must have DOMAIN configured (we store it in state on startup, but double-check).
    let domain = &state.domain;
    if domain.is_empty() {
        error!("DOMAIN not configured");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "server misconfigured (missing DOMAIN)".to_string(),
        )
            .into_response();
    }
    // Prepare attempt loop: original url and salted variants for hashing only
    let original_url = payload.url.trim().to_owned();
    if original_url.is_empty() {
        return (StatusCode::BAD_REQUEST, "url cannot be empty".to_string()).into_response();
    }

    let url_rex =
        Regex::new("^(https?:\\/\\/)?(www\\.)?([a-zA-Z0-9-]+)\\.([a-zA-Z]{2,})(\\/[^\\s]*)?$")
            .unwrap();
    if !url_rex.is_match(&original_url) {
        return (StatusCode::BAD_REQUEST, "URL has to be valid".to_string()).into_response();
    }
    let mut attempt = 0usize;
    let mut salt_seed: u64 = rand::random();

    loop {
        // compute hash (xxHash64)
        let to_hash = if attempt == 0 {
            original_url.clone()
        } else {
            // append a salt only used for hashing (not stored)
            format!("{}|salt:{:x}", original_url, salt_seed)
        };

        let h64 = xxhash_rust::xxh64::xxh64(to_hash.as_bytes(), 0);
        // 8 bytes big-endian
        let bytes = h64.to_be_bytes();
        //
        // TODO: Check if ts is right
        // Truncate to TRUNCATED_BYTES from the end or start?
        // we'll take the lower bytes (rightmost). Use last TRUNCATED_BYTES bytes:
        let start = 8 - TRUNCATED_BYTES;
        let truncated = &bytes[start..];

        // Encode truncated bytes using URL-safe base64 without padding
        let encoded = URL_SAFE_NO_PAD.encode(truncated);

        // check for collision
        let exists: Option<(String,)> = match sqlx::query_as("SELECT hash FROM urls WHERE hash = ?")
            .bind(&encoded)
            .fetch_optional(&state.pool)
            .await
        {
            Ok(opt) => opt,
            Err(e) => {
                error!("db select error: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "database error".to_string(),
                )
                    .into_response();
            }
        };

        if exists.is_none() {
            // no collision; insert and return
            let res = sqlx::query("INSERT INTO urls (hash, url) VALUES (?, ?)")
                .bind(&encoded)
                .bind(&original_url)
                .execute(&state.pool)
                .await;

            match res {
                Ok(_) => {
                    let short = format!("{}/{}", domain.trim_end_matches('/'), encoded);
                    let body = ShortenResponse { short_url: short };
                    return (StatusCode::OK, Json(body)).into_response();
                }
                Err(e) => {
                    error!("db insert error: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "database error".to_string(),
                    )
                        .into_response();
                }
            }
        }

        // collision -> attempt next with a new salt
        attempt += 1;
        if attempt >= MAX_ATTEMPTS {
            error!(
                "failed to generate non-colliding hash after {} attempts",
                MAX_ATTEMPTS
            );
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to generate unique short url".to_string(),
            )
                .into_response();
        }
        // change salt (use random u64)
        salt_seed = rand::thread_rng().next_u64();
    }
}

struct ShortenedRecord {
    url: String,
    hash: String,
}
async fn handle_get(
    Extension(state): Extension<Arc<AppState>>,
    Path(hash): Path<String>,
) -> impl IntoResponse {
    info!(hash = %hash, "GET /get/{hash} incoming"); // lookup
    let res: Result<Option<ShortenedRecord>, sqlx::Error> = sqlx::query_as!(
        ShortenedRecord,
        "SELECT url, hash FROM urls WHERE hash = ?",
        hash
    )
    .fetch_optional(&state.pool)
    .await;
    match res {
        Ok(res) => match res {
            Some(url) => Redirect::temporary(&url.url).into_response(),
            None => (StatusCode::NOT_FOUND, "not found".to_string()).into_response(),
        },
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "database error".to_string(),
        )
            .into_response(),
    }
}
