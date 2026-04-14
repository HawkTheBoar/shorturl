use axum::{
    extract::{ConnectInfo, Extension, Json, Path},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect},
    routing::{get, post},
    Router,
};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::{SqliteConnectOptions, SqlitePoolOptions}, Pool, Sqlite};
use std::str::FromStr;
use std::{
    env,
    net::SocketAddr,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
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

#[derive(Debug, Serialize)]
struct AccessByDate {
    date: String,
    count: i64,
}

#[derive(Debug, Serialize)]
struct AccessByIp {
    ip: String,
    count: i64,
}

#[derive(Debug, Serialize)]
struct StatsResponse {
    url: String,
    created_at: i64,
    total_accesses: i64,
    accesses_by_date: Vec<AccessByDate>,
    accesses_by_ip: Vec<AccessByIp>,
}

#[derive(sqlx::FromRow)]
struct DbUrlStats {
    url: String,
    created_at: i64,
}

#[derive(sqlx::FromRow)]
struct DbDateCount {
    date: Option<String>,
    count: i64,
}

#[derive(sqlx::FromRow)]
struct DbIpCount {
    ip: String,
    count: i64,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let database_url =
        env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite:shortener.db".to_string());
    let domain = env::var("DOMAIN").expect("DOMAIN env var is undefined");

    let connect_opts = SqliteConnectOptions::from_str(&database_url)?.create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_opts)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    let state = Arc::new(AppState { pool, domain });

    let app = Router::new()
        .route("/shorten", post(handle_shorten))
        .route("/:hash/stats", get(handle_stats))
        .route("/:hash", get(handle_get))
        .layer(Extension(state));

    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    info!("listening on http://{}", addr);
    axum::Server::bind(&addr)
        .serve(app.into_make_service_with_connect_info::<SocketAddr>())
        .await?;

    Ok(())
}

async fn handle_shorten(
    Extension(state): Extension<Arc<AppState>>,
    Json(payload): Json<ShortenRequest>,
) -> impl IntoResponse {
    let domain = &state.domain;
    if domain.is_empty() {
        error!("DOMAIN not configured");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "server misconfigured (missing DOMAIN)".to_string(),
        )
            .into_response();
    }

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
    let created_at = now_unix();

    loop {
        let to_hash = if attempt == 0 {
            original_url.clone()
        } else {
            format!("{}|salt:{:x}", original_url, salt_seed)
        };

        let h64 = xxhash_rust::xxh64::xxh64(to_hash.as_bytes(), 0);
        let bytes = h64.to_be_bytes();
        let start = 8 - TRUNCATED_BYTES;
        let truncated = &bytes[start..];
        let encoded = URL_SAFE_NO_PAD.encode(truncated);

        let exists: Option<(String,)> =
            match sqlx::query_as("SELECT hash FROM urls WHERE hash = ?")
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
            let res =
                sqlx::query("INSERT INTO urls (hash, url, created_at) VALUES (?, ?, ?)")
                    .bind(&encoded)
                    .bind(&original_url)
                    .bind(created_at)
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
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    info!(hash = %hash, "GET /{hash} incoming");

    let res: Result<Option<ShortenedRecord>, sqlx::Error> = sqlx::query_as!(
        ShortenedRecord,
        "SELECT url, hash FROM urls WHERE hash = ?",
        hash
    )
    .fetch_optional(&state.pool)
    .await;

    match res {
        Ok(Some(record)) => {
            let ip = headers
                .get("x-forwarded-for")
                .or_else(|| headers.get("x-real-ip"))
                .and_then(|v| v.to_str().ok())
                .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
                .unwrap_or_else(|| addr.ip().to_string());

            let accessed_at = now_unix();
            let _ = sqlx::query(
                "INSERT INTO access_logs (hash, ip, accessed_at) VALUES (?, ?, ?)",
            )
            .bind(&hash)
            .bind(&ip)
            .bind(accessed_at)
            .execute(&state.pool)
            .await;

            Redirect::temporary(&record.url).into_response()
        }
        Ok(None) => (StatusCode::NOT_FOUND, "not found".to_string()).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "database error".to_string(),
        )
            .into_response(),
    }
}

async fn handle_stats(
    Extension(state): Extension<Arc<AppState>>,
    Path(hash): Path<String>,
) -> impl IntoResponse {
    let record = sqlx::query_as::<_, DbUrlStats>(
        "SELECT url, created_at FROM urls WHERE hash = ?",
    )
    .bind(&hash)
    .fetch_optional(&state.pool)
    .await;

    let record = match record {
        Ok(Some(r)) => r,
        Ok(None) => return (StatusCode::NOT_FOUND, "not found".to_string()).into_response(),
        Err(e) => {
            error!("db error: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "database error".to_string(),
            )
                .into_response();
        }
    };

    let total: (i64,) = match sqlx::query_as(
        "SELECT COUNT(*) FROM access_logs WHERE hash = ?",
    )
    .bind(&hash)
    .fetch_one(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            error!("db error: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "database error".to_string(),
            )
                .into_response();
        }
    };

    let by_date: Vec<DbDateCount> = match sqlx::query_as::<_, DbDateCount>(
        "SELECT date(accessed_at, 'unixepoch') as date, COUNT(*) as count \
         FROM access_logs WHERE hash = ? GROUP BY date ORDER BY date",
    )
    .bind(&hash)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            error!("db error: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "database error".to_string(),
            )
                .into_response();
        }
    };

    let by_ip: Vec<DbIpCount> = match sqlx::query_as::<_, DbIpCount>(
        "SELECT ip, COUNT(*) as count FROM access_logs WHERE hash = ? \
         GROUP BY ip ORDER BY count DESC",
    )
    .bind(&hash)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            error!("db error: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "database error".to_string(),
            )
                .into_response();
        }
    };

    let response = StatsResponse {
        url: record.url,
        created_at: record.created_at,
        total_accesses: total.0,
        accesses_by_date: by_date
            .into_iter()
            .map(|r| AccessByDate {
                date: r.date.unwrap_or_default(),
                count: r.count,
            })
            .collect(),
        accesses_by_ip: by_ip
            .into_iter()
            .map(|r| AccessByIp { ip: r.ip, count: r.count })
            .collect(),
    };

    (StatusCode::OK, Json(response)).into_response()
}
