# Dependencies

Every direct dependency that ships in the app has a line here. Licenses are permissive, or weak copyleft by file. `pnpm run check:licenses` and `pnpm run check:audit` check the complete list, with the indirect ones.

## Rust

| Package                 | Why                                                                                                                                                                                                                                                    | License                              |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------ |
| `duckdb`                | The engine. It uses the disk when memory is short, and it needs no server. The default features are off, because they include a downloader.                                                                                                            | MIT                                  |
| `tauri`, `tauri-build`  | The window, and the typed bridge between the interface and Rust                                                                                                                                                                                        | Apache 2.0 or MIT                    |
| `tauri-plugin-dialog`   | The window of the system to choose files                                                                                                                                                                                                               | Apache 2.0 or MIT                    |
| `thiserror`             | Typed errors without repeated code                                                                                                                                                                                                                     | MIT or Apache 2.0                    |
| `tokio`                 | `sqlx` needs it to wait for the database. Only the parts for the network and the time are on. The command `datasmith` also turns on the part for signals, to stop a run cleanly. On Linux that part brings `signal-hook-registry` (MIT or Apache 2.0). | MIT                                  |
| `toml`                  | Reads `settings.toml` of a pipeline folder, which a person edits by hand. Only the reader is on.                                                                                                                                                       | MIT or Apache 2.0                    |
| `calamine`              | Reads Excel files (XLSX, XLSB and XLS)                                                                                                                                                                                                                 | MIT                                  |
| `chardetng`             | Guesses the encoding of a text file. Browsers use it.                                                                                                                                                                                                  | Apache 2.0 or MIT                    |
| `encoding_rs`           | Decodes text files. Browsers use it.                                                                                                                                                                                                                   | (Apache 2.0 or MIT) and BSD 3-Clause |
| `getrandom`             | Random numbers of the system, for ids and keys                                                                                                                                                                                                         | MIT or Apache 2.0                    |
| `hmac`                  | Tokens of protected copies: a hash that nobody can repeat without the key                                                                                                                                                                              | MIT or Apache 2.0                    |
| `jiff`                  | Dates and times, with time zones                                                                                                                                                                                                                       | MIT or Unlicense                     |
| `rust_xlsxwriter`       | Writes Excel workbooks. It keeps only a few rows in memory.                                                                                                                                                                                            | MIT or Apache 2.0                    |
| `serde`, `serde_json`   | Typed reading and writing of the recipe and of the messages between Rust and the interface                                                                                                                                                             | MIT or Apache 2.0                    |
| `rustls`                | Encrypts the connection with a database server, inside `sqlx`. The app names it only to read why a certificate was refused.                                                                                                                            | Apache 2.0, ISC or MIT               |
| `sha2`                  | Hashes: the content of a file, the names of saved partial results, and the tokens of `hmac`                                                                                                                                                            | MIT or Apache 2.0                    |
| `sqlx`                  | Reads and writes databases of SQLite and Postgres. Its own SQLite is inside the app, so the computer needs none.                                                                                                                                       | MIT or Apache 2.0                    |
| `tempfile`              | Writes a file completely before it gets its name                                                                                                                                                                                                       | MIT or Apache 2.0                    |
| `unicode-normalization` | Compares texts with and without accents                                                                                                                                                                                                                | MIT or Apache 2.0                    |
| `axum`                  | The local API of the command `datasmith`: it reads HTTP requests. Only HTTP/1, JSON and the `tokio` part are on, so it has no TLS, no HTTP/2 and no compression. Version 0.8.9, MIT, from the `tokio` project.                                         |
| `subtle`                | Compares the hash of a token of the local API in constant time, so that the time of an answer says nothing about a token. Version 2.6.1, BSD 3-Clause, from the `dalek` project.                                                                       |
| `zeroize`               | Removes a key from the memory after its use                                                                                                                                                                                                            | Apache 2.0 or MIT                    |
| `zip`                   | Reads the parts of XLSX and ODS files that `calamine` does not show, such as hidden rows and the text of a cell                                                                                                                                        | MIT                                  |

## Accepted notices

`cargo audit` fails for every notice except these. A notice can only be here when the dependency is indirect and unmaintained, it has no known vulnerability, and no newer version of its parent avoids it. Look at the list again when the parent changes.

| Notice              | Package  | Why it stays                                                                       |
| ------------------- | -------- | ---------------------------------------------------------------------------------- |
| `RUSTSEC-2026-0543` | `chrono` | `duckdb` needs `arrow`, and `arrow` needs `chrono`. It has no known vulnerability. |

## Interface

| Package                                                           | Why                                         | License           |
| ----------------------------------------------------------------- | ------------------------------------------- | ----------------- |
| `svelte`                                                          | The interface                               | MIT               |
| `tailwindcss`                                                     | Styles from the tokens                      | MIT               |
| `@tauri-apps/api`                                                 | Calls the commands in Rust                  | Apache 2.0 or MIT |
| `@floating-ui/dom`                                                | Places menus and tooltips inside the window | MIT               |
| `@lucide/svelte`                                                  | Icons for actions without room for a word   | ISC               |
| `@fontsource-variable/ibm-plex-sans`, `@fontsource/ibm-plex-mono` | The two fonts, included in the app          | OFL 1.1           |

## Development only

| Package                                                                                          | Why                                                                                                        |
| ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------- |
| `vite`, `@sveltejs/vite-plugin-svelte`, `@tailwindcss/vite`, `@tauri-apps/cli`                   | Build                                                                                                      |
| `typescript`, `svelte-check`, `eslint`, `typescript-eslint`, `prettier` and their Svelte plugins | Types, rules and format                                                                                    |
| `vitest`, `@playwright/test`, `@axe-core/playwright`                                             | Tests and pictures of the interface                                                                        |
| `cargo-deny`, `cargo-audit`                                                                      | Licenses and known problems                                                                                |
| `ts-rs`                                                                                          | Writes the TypeScript types of the commands from the Rust types                                            |
| `axum`, `tokio`                                                                                  | Also the example `bridge`, which gives the commands of the app to a browser for the tests of the interface |
| The official `postgres` image, with `podman` or `docker`                                         | A database server for the tests, only on this computer. The version is fixed by its digest.                |
