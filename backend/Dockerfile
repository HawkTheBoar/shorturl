FROM rust:1.86 AS builder
WORKDIR /app

RUN apt-get update && apt-get install -y sqlite3 && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations

# Create a minimal database for sqlx compile-time type checking
RUN sqlite3 shortener.db "\
CREATE TABLE IF NOT EXISTS urls (hash TEXT PRIMARY KEY NOT NULL, url TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT 0);\
CREATE TABLE IF NOT EXISTS access_logs (id INTEGER PRIMARY KEY AUTOINCREMENT, hash TEXT NOT NULL, ip TEXT NOT NULL, accessed_at INTEGER NOT NULL DEFAULT 0);"
ENV DATABASE_URL=sqlite:shortener.db

RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
RUN mkdir -p /data
WORKDIR /app
COPY --from=builder /app/target/release/backend /app/backend
EXPOSE 3000
CMD ["/app/backend"]
