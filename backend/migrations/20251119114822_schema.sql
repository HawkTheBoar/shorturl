-- Add migration script here
CREATE TABLE IF NOT EXISTS urls ( 
    hash TEXT PRIMARY KEY NOT NULL,
    url TEXT NOT NULL
)
