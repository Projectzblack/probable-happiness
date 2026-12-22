# KadoComi Aidoku Source

An [Aidoku](https://aidoku.app/) source for [KadoComi (カドコミ)](https://comic-walker.com), the
official manga portal operated by Kadokawa (formerly ComicWalker).

This is a Rust/WASM source built with [aidoku-rs](https://github.com/Aidoku/aidoku-rs).

## Features

- **Popular** listing (`/api/ranking`)
- **Latest** listing (`/api/series/new`)
- **Search** with keywords, plus a **Sort** filter (人気順 / 更新順)
- Manga details: title, cover, description, authors, artists, genres, status
- Chapters with numbers, titles, upload dates, and lock status
- Page images with Comic-Walker XOR DRM decryption
- Right-to-left manga viewer
- Deep links to manga/chapter pages

## Project structure

```
.
├── Cargo.toml            # Rust package manifest (depends on aidoku-rs)
├── .cargo/
│   └── config.toml       # wasm32-unknown-unknown build target
├── src/
│   └── lib.rs            # Source implementation
├── res/
│   ├── source.json       # Source metadata (id, name, version, languages)
│   └── icon.png          # Source icon
└── README.md
```

## Building

Aidoku sources compile to WebAssembly. You need the Rust toolchain with the
`wasm32-unknown-unknown` target installed.

```bash
# Add the WASM target (one time)
rustup target add wasm32-unknown-unknown

# Build the source
cargo build --release
```

The resulting `.wasm` file (in `target/wasm32-unknown-unknown/release/`) is the
source module that Aidoku loads.

To package for the Aidoku Community Sources repository, bundle `lib.rs` output,
`res/source.json` and `res/icon.png` into an `.aix` archive and add an entry to
the repository's `index.min.json`.

## API reference

This source mirrors Keiyoshi's [Kadocomi Mihon extension](https://github.com/keiyoushi/extensions-source/tree/main/src/ja/kadocomi)
and calls the Comic-Walker API at `https://comic-walker.com/api`:

| Endpoint | Purpose |
|---|---|
| `GET /ranking` | Popular manga listing |
| `GET /series/new` | Latest manga listing |
| `GET /search/keywords` | Keyword search (with `sortBy`) |
| `GET /contents/details/work` | Manga details + latest chapters |
| `GET /contents/viewer` | Chapter page images |

## Image decryption

KadoComi serves page images encrypted with a single-byte XOR cipher. The key is
derived from the first 16 hex characters of each image's `drmHash` (the first
8 bytes), applied cyclically to the encrypted image data. This is the same
algorithm used by the official Comic-Walker client (`_generateKey` / `_xor`).

The source fetches each image's raw bytes, decrypts them, and hands the
decrypted image to Aidoku for display.

## Notes

- Chapter `date_uploaded` is parsed from the API's `updateDate` field. If the
  format is unexpected, the date will be `None`.
- Locked/unavailable chapters are marked `locked` and prefixed with `🔒 `.
- There is no per-source setting to hide locked chapters in this version; the
  `hide_locked` preference from the Mihon extension can be added later via
  `DynamicSettings`.

## License

This source is provided as-is for educational and personal use. KadoComi and
its contents are owned by Kadokawa. Respect the site's terms of service.
