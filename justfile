# WShort developer tasks
default:
    @just --list

test:
    cargo test --workspace

lint:
    cargo fmt --check
    cargo clippy --workspace --all-targets -- -D warnings

run:
    cargo run -p wshort-app

doc:
    cargo doc --workspace --no-deps --open
