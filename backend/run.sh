#!/bin/bash
export DATABASE_URL=sqlite:shortener.db
export DOMAIN=http://localhost:3000
cargo r
