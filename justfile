default:
    @just --list
check: fmt-check test clippy docs ci-check zizmor deny
fmt: fmt-rust fmt-md
fmt-check: fmt-rust-check fmt-md-check
fmt-rust:
    cargo +nightly fmt --all
fmt-rust-check:
    cargo +nightly fmt --all -- --check
fmt-md:
    rumdl fmt .
fmt-md-check:
    rumdl check .
test:
    cargo test --all-targets --all-features --locked
    cargo test --doc --all-features --locked
    cargo test --no-default-features --lib --tests --locked
    cargo test --features syntax-fancy --lib --tests --locked
clippy:
    cargo clippy --all-targets --all-features --locked -- -D warnings
docs:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --locked
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --locked
docs-rs:
    RUSTDOCFLAGS="-D warnings --cfg docsrs" cargo +nightly doc --no-deps --all-features --locked
msrv:
    cargo +1.98.0 test --all-targets --all-features --locked
package:
    cargo package --locked
bench:
    cargo bench --bench viewer --locked
example:
    cargo run --example viewer --locked
ci-check:
    jactionlint
zizmor:
    zizmor --no-progress --strict-collection --persona pedantic .github
deny:
    cargo deny --config .config/deny.toml --all-features --locked check
readme-check:
    cargo rdme --check
media:
    mkdir -p media
    cargo build --example viewer --locked
    python3 scripts/capture.py
# Generate the local visual guide without publishing media.
appearance:
    mkdir -p media
    cargo build --example viewer --locked
    python3 scripts/capture-appearance.py
    pandoc docs/appearance.md --standalone --embed-resources --resource-path=docs:. --css=scripts/appearance.css --lua-filter=scripts/color-swatches.lua --metadata pagetitle="Choosing a diff presentation" --output=media/appearance.html
# Capture site screenshots from the tapes, then check and build the docs site into site/dist.
site: site-media
    python3 scripts/check-site-snippets.py
    cd site && pnpm install --frozen-lockfile && pnpm check && pnpm build
    python3 scripts/site-media.py --check site/dist
site-media:
    python3 scripts/site-media.py
# Serve the docs site with live reload; run `just site-media` first for screenshots.
site-dev:
    cd site && pnpm install --frozen-lockfile && pnpm dev
