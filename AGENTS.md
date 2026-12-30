# Datasmith

Datasmith is a desktop app that turns messy files into a sound database, makes protected copies that can be shared, and repeats the work when new files arrive. It is for people who know their data but not data engineering. It is free, open source (Apache 2.0) and local.

The first prototype is in development. This file holds its direction.

## How to read this file

Every product and architecture statement, here and in `docs/`, has one of these labels:

- **Decided:** the maintainer chose it. Do not change it without asking.
- **Proposed:** the current recommendation. The maintainer can still reject it, so confirm it before you build something that is hard to undo.
- **Open:** no choice exists. Ask before you assume one.

Update the label when a decision changes. Keep this file short: it holds durable context, not detailed designs.

## Purpose

Most organizations have the same two problems. Their data lives in files that somebody repairs by hand each month, and they cannot share it because it has information about people. The tools that solve this expect an engineer.

A person who only knows spreadsheets must be able to finish the complete path. A developer must respect the database that comes out.

## Product

**Decided:**

- Clean, transform and intelligently anonymize raw data into databases that are ready for production, for developers and end users.
- The result can run without the app, as a script or an API, for people with little or no knowledge of data engineering.
- Desktop only. No phones, and no sync between devices.
- The first systems are Linux and Windows.
- It is not another canvas of nodes for data engineers. Good free ones exist. The person always sees their own table and a list of steps.
- The app proposes tables, types, keys and relations, each with a plain sentence, its evidence and its exceptions. The person decides.
- Every source row is counted until the end: saved, joined, removed by a step, or set aside. The count always balances.
- Asking is better than being wrong. A wrong value without a warning is the worst failure.
- When a new file has another shape, the app or the runner says what changed and asks only about that. The destination does not change until everything passed.
- The first destinations are SQLite and Postgres.
- AI is optional and never decides. Without it, nothing is missing from the path.

## Architecture

**Decided:**

- Tauri v2, Svelte 5 and Rust.
- Rules of the domain live in Rust crates that do not depend on Tauri. The interface shows their state and sends typed commands.
- DuckDB is the engine, inside the process and in one crate, so that the other crates and their tests do not compile it. It never downloads an extension. Excel, SQLite and Postgres use Rust crates.
- A project is a recipe: a versioned file of typed steps that becomes SQL. It never contains SQL, scripts, keys or passwords, so a recipe of another person is safe to open.
- The app and the command `datasmith` use the same crates. Never write a second implementation of a step, for example as exported Python.
- The API is local, needs a token, and only reads data.

**Proposed:** these parts of the prototype go further than a decision above, and the maintainer has not confirmed them.

- The API has a second kind of token that can give new files and start a run. The run goes the same path as every run. A token for reading only reads data.
- The crates that run a project (`ds-run`, `ds-cli`, `ds-app` and `ds-lab`) depend on the engine crate, so they compile DuckDB. Only the engine crate names it.
- DuckDB writes Parquet files, so the engine crate builds that SQL and not the output crate.
- The app also saves Excel, CSV and Parquet files.
- Passwords and keys are files that only the user can open, not entries of the system keyring.
- The help from a language model can start a command line program of the person (Claude Code, Codex, Antigravity or another agent that speaks ACP), with the account that the person has there. The app has no key then.

**Open:** signing and distribution of the packages, and automatic updates.

## Protection of personal data

**Decided.** These rules are easy to break with good intentions.

- Never call a result "anonymous" or "compliant". Say what risk remains, for whom, and what a file alone cannot show.
- Measure risk for each person, not for each row.
- Replace a whole identifier with a keyed token (HMAC). Never use a plain hash, because phones and national identifiers can be tried one by one, and never change only a part of the value.
- Never move all dates by the same offset. Use a different secret offset for each person.
- A new or unconfirmed column never enters a protected copy.
- Remove free text by default. Detection of names in text is never complete, so do not promise it.
- Values never appear in logs, errors, recipes or notifications. Errors of databases can contain them, so translate them. Tests plant values and search for them.

## Engineering rules

- Coding agents write the code, so aim high. Do not choose a weaker solution only because the better one is a lot of work. The real limits are quality, memory, maintenance and the maintainer's time.
- Own what makes the product different: the guesses, the proposed database, the steps, protection and its measurement. Reuse mature libraries for the rest.
- **No real data in the repository**, also not in screenshots, tests or CI. Fixtures are generated by code from a seed.
- Treat files, recipes, headers and requests to the API as hostile. Validate them at the boundary, with limits. Only the engine crate builds SQL for DuckDB. Only the output crate and the Postgres crate build SQL for a destination, and only the import crate and the Postgres crate build SQL that reads a source. All of them quote names and send values as parameters.
- Do not build implicit state machines. A process with states, such as a run, has one state type and one owner of its transitions.
- Money and other exact numbers are decimals, never binary floats. Identifiers are text, also when they only have digits.
- The core works offline and without an account. There is no telemetry, and nothing depends on a server of the project.
- Web code is plain Svelte 5 with runes, TypeScript and `pnpm`. Do not use SvelteKit. Rust uses edition 2024.
- Interface texts live in typed catalogs, in English and Spanish. Colors come from semantic tokens. Write for a person who does not know technical words.
- Every waiting state can show its error and a way to try again, in the same place.
- Tests sit next to the code and describe behavior.
- Before you add a dependency, check its license, maintenance and advisories. Ask before you add one that ships in the app. Do not copy code from GPL or AGPL projects.
- Comments describe the current code, not its history. There are no compatibility layers until there are users.

## Working rules

- The maintainer's first language is not English. Ask when a request is unclear or has more than one relevant meaning.
- Challenge a technical choice when you see a better option, and explain why. Check current sources, because libraries and laws change.
- Work in short-lived topic branches from `dev`, with neutral names such as `feat/prototype`. Open pull requests into `dev`. Do not push directly to `dev` or `main`, and merge only when the maintainer asks.
- Sign commits. If signing fails, stop and report it.
- Write documentation in simplified technical English: short sentences, active voice and one idea per sentence.
- Use sentence case. Do not hard-wrap paragraphs. Do not use em dashes or double dashes in prose.
- `goal/` holds local planning notes and is ignored by Git. Never commit it or link to it from tracked files.

## Commands

- `pnpm install`, then `pnpm run setup` one time for the commit hook.
- `pnpm run validate` runs every check. `--skip name,name` leaves out steps.
- `pnpm run scenario` goes the complete path of a small company, to SQLite and Postgres without a network, and measures all messy files. It takes several minutes. `--packaged` does it with the programs of the package, in release mode.
- `pnpm run format` writes the format. `pnpm run check:windows` checks the Rust code for Windows from Linux.
- `pnpm run app` starts the app for development.
- `pnpm run package` makes the `.deb` or the Windows installer, with the command `datasmith` and the licenses inside. It builds in release mode, which compiles DuckDB again.
- `docs/` describes the code as it is: architecture, recipe format, protection, pipelines, help from a language model, interface and dependencies.
- The first build compiles DuckDB, which is slow. Keep its result: do not run `cargo clean` without `-p`.
