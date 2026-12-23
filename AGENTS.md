# KadoComi Aidoku Source — AGENTS.md

Rust/WASM Aidoku source for KadoComi (comic-walker.com), ported from Keiyoshi's Mihon extension.

## Build

```
. "$HOME/.cargo/env"      # cargo is NOT on PATH by default
cargo build --release
```

- Target `wasm32-unknown-unknown` is set in `.cargo/config.toml` — do not pass `--target`.
- Output: `target/wasm32-unknown-unknown/release/kadocomi.wasm`
- `#![no_std]` in `src/lib.rs`; deps: `aidoku` (git: Aidoku/aidoku-rs, feature `json`), `serde` (derive + alloc).

## Packaging the `.aix`

The `.aix` zip **must** use the `Payload/` directory prefix:

```
Payload/main.wasm
Payload/source.json
Payload/icon.png
```

Package with `7z`:
```
7z a -tzip source.aix Payload/
```

## Local test server

- Binary: `/workspace/static-web-server`, serves `/workspace/aidoku-repo/`.
- Start: `cd /workspace/aidoku-repo && nohup /workspace/static-web-server -p 8080 --host 0.0.0.0 &`
- Stop: `pkill static-web-server`
- Repository URL for Aidoku: `http://172.17.0.2:8080/index.min.json`
  - `172.17.0.2` is the container's Docker bridge IP: reachable from the Aidoku app on your host, **not** from inside this container (use `127.0.0.1` to verify endpoints locally).

## Source metadata

- `res/source.json`: id `ja.kadocomi`, version `2`, `baseURL` (not `url`), `minAppVersion` as string.
- `aidoku-repo/index.min.json`: must match source.json version; `downloadURL` = `sources/ja.kadocomi-v2.aix`.

## Git

- Repo: `/workspace/aidoku-source`, latest commit `eb49d5c`.
- `.gitignore` excludes `/target/` and `/Cargo.lock`.
