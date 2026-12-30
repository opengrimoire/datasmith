# Architecture

This page describes the code as it is now, for a developer who is new to the repository. [AGENTS.md](../AGENTS.md) holds the direction, the decisions and the engineering rules. When this page and the code differ, the code is right and this page needs a correction.

## Overview

Datasmith has two programs. The desktop app, `datasmith-app`, has a window. The command `datasmith` runs a project without a window. Both use the same Rust crates to read, change and save data.

```
apps/desktop/src          Svelte 5 interface
        |  call(name, input)
apps/desktop/src-tauri    window, system dialogs, bridge
        |
crates/ds-app             commands, open project, worker thread
        |
        |        crates/ds-cli    the command `datasmith`
        |          |
crates/ds-run             the work: read, prepare, compare, save
        |
ds-import  ds-model  ds-engine  ds-protect  ds-output  ds-postgres  ds-project
        |
crates/ds-recipe          the decisions of a project, as types
```

**Decided:** the rules of the domain live in crates that do not depend on Tauri. Only `apps/desktop/src-tauri` depends on it.

## Crates

Each crate says what it owns at the top of its `lib.rs`. The last column has only the crates of this workspace, without the ones that only tests need.

| Crate         | What it owns                                                                                  | Depends on                                                           |
| ------------- | --------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| `ds-recipe`   | The typed decisions of a project, their check, and the rules that turn text into values.      | None                                                                 |
| `ds-import`   | Reading of text files, spreadsheets, JSON and SQLite databases, with limits.                  | `ds-recipe`                                                          |
| `ds-model`    | Proposals for types, tables, keys and relations, with their evidence.                         | `ds-recipe`                                                          |
| `ds-engine`   | DuckDB: the working data, the steps, the counts of rows and the measurement of risk.          | `ds-recipe`                                                          |
| `ds-protect`  | Guesses about personal data, keys, tokens and the methods that change a value.                | `ds-model`, `ds-recipe`                                              |
| `ds-output`   | SQLite databases, Excel and CSV files, the dictionary, and the report of a copy.              | `ds-recipe`                                                          |
| `ds-postgres` | Connections to Postgres, as a source and as a destination.                                    | `ds-output`, `ds-recipe`                                             |
| `ds-project`  | Projects on the disk, undo, passwords, keys, records of runs, pipeline folders and schedules. | `ds-protect`, `ds-recipe`                                            |
| `ds-run`      | The path from the files to the saved tables and the protected copies.                         | All of the above                                                     |
| `ds-ask`      | One request to a language model, at an address or through a program that the person chose.    | None                                                                 |
| `ds-cli`      | The command `datasmith`, with its watch and its local API.                                    | `ds-run` and the crates below it, but not `ds-model`                 |
| `ds-app`      | The commands of the interface and the state of the open project.                              | `ds-run`, the crates below it, `ds-ask` and `ds-cli`                 |
| `ds-lab`      | Messy files with known answers, for tests and measurements. It never ships.                   | `ds-run` and the crates below it, but not the two destination crates |

Some borders are useful to know:

- `ds-recipe`, `ds-model` and `ds-protect` work only with values in memory. They do not read or write files.
- Only `ds-engine` depends on DuckDB. A crate that does not need the engine compiles without it. `ds-run`, `ds-cli`, `ds-app` and `ds-lab` need it.
- `ds-app` uses `ds-cli` for the texts and the parts of a pipeline folder, so the app and the terminal say the same.

## From the interface to Rust

The interface is plain Svelte 5 with TypeScript. The screens are in `apps/desktop/src/screens`, one folder for each part of the path: `files`, `clean`, `database`, `protect` and `run`. The shared pieces, the texts and the table are in `apps/desktop/src/lib`. [Interface](ui.md) describes the design and says where each part is.

### One way in

The interface calls one function for all commands: `call(name, input)` in `apps/desktop/src/lib/api/client.ts`. TypeScript knows the input and the output of each name.

1. `client.ts` gives the name and the input to the system around the page.
2. In the app, this is the Tauri command `call` in `apps/desktop/src-tauri/src/main.rs`. It runs the work outside of the thread of the window.
3. `App::call` in `ds-app` finds the command, reads the input as a type and gives back the output or a `Problem`.

A `Problem` has a code and never a value, a name or a path. The interface has a text for each code, in English and Spanish.

The other Tauri commands are only about the window: they open the file dialogs of the system and close the window. They have no rule of the domain.

### The list of commands

`crates/ds-app/src/commands.rs` has the list of all commands. Each line has a description, a name, an input type and an output type. A macro makes `App::call` from this list.

The same list gives the TypeScript types in `apps/desktop/src/lib/api/generated/commands.ts`. Do not edit that file. After a change of a command or its types, run `pnpm run types`. The test `the_types_of_the_interface_are_current` fails when the file is old.

The output types are views, made for the screens. A change inside the recipe does not change them by itself.

### The bridge for browsers

The interface can also run in a browser, only for development and tests. Then `apps/desktop/src/lib/api/bridge.ts` takes the place of Tauri. It sends the same commands over HTTP to the example `bridge` in `crates/ds-app/examples/bridge.rs`. The bridge runs the real `App`, so a browser test uses the real commands. The app and its packages do not contain it.

The bridge listens only on this computer, needs a token, and accepts only the page of the development server. The development server adds the token, so the page never has it. Playwright starts the development server and the bridge for the tests in `apps/desktop/tests`. The command is `pnpm --dir apps/desktop test:e2e`.

### The open project

`ds-app` has at most one open project. One worker thread does its long work, one piece after the other. The code that chooses the next piece is in `crates/ds-app/src/worker.rs`. New files and runs go first, and proposals that nobody waits for go last. While there is work, the interface asks for `status` again and again, and reads the project when something changed.

Each decision raises the revision of the project. A result of the worker for an older revision is dropped. A command that changes the recipe sends the revision that the person saw. Undo, redo and the choice of a place do not send it.

## Where SQL is built

**Decided:** each kind of SQL has its own crates.

| SQL for           | Crate                                              | Where names are quoted                             |
| ----------------- | -------------------------------------------------- | -------------------------------------------------- |
| DuckDB            | `ds-engine`                                        | `crates/ds-engine/src/quote.rs`                    |
| A destination     | `ds-output` for SQLite, `ds-postgres` for Postgres | `sqlite/schema.rs` and `schema.rs` of these crates |
| A source database | `ds-import` for SQLite, `ds-postgres` for Postgres | `database.rs` and `schema.rs` of these crates      |

A recipe never contains SQL. Its typed steps become SQL inside `ds-engine`. A formula is not SQL either: `ds-recipe` reads its text and checks it.

The app opens a source database only to read. SQLite opens the file as read only, and Postgres reads inside a read only transaction.

DuckDB is closed down before it sees data. It loads no extension, it reads and writes only in the folder of the working data, and nobody can change its settings later. This is in `crates/ds-engine/src/connection.rs`. A Parquet file is also made by DuckDB, in that folder.

Tests and the scenario also have their own SQL, to look at the result from outside.

## How a project is stored

A project has parts with different rules, so they are in different places. `crates/ds-project/src/store.rs` owns the folders. The data folder and the cache folder are the ones that the system gives to the app.

| Part           | Place                                                                          | What it has                                                                                         |
| -------------- | ------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------- |
| Recipe         | `recipe.datasmith.json` in the project folder, or a file that the person chose | The steps, types, keys, relations and copies. It has no value of the data, no path and no password. |
| Private part   | `private.json` in the project folder                                           | The values that steps use, the places of files and databases, and what earlier files looked like.   |
| Card           | `project.json` in the project folder                                           | The name of the project and the place of its recipe.                                                |
| Records        | `runs/` in the project folder                                                  | Times, counts and decisions of each run.                                                            |
| Working data   | The cache folder                                                               | The rows of the files and the prepared tables, in `work.duckdb`.                                    |
| Passwords      | `secrets/` in the data folder                                                  | One file for each password, and for the key of a language model service.                            |
| Keys of copies | `keys/` in the data folder                                                     | One file for each key of protected copies.                                                          |

The project folder is `projects/<key>` in the data folder.

- A step that compares with a value has only the id of the value. The value itself is in the private part. So a recipe that goes to another person has no value.
- The working data can be deleted at any time. The app makes it again from the files and the recipe.
- On Linux, only the user can open the folders and files of the secrets, the keys and the working data. The files of the secrets are not encrypted.
- Undo keeps earlier states of the recipe, in memory, while the project is open.

[The recipe file](recipe.md) describes the format of the recipe.

## How a run goes

A run reads the files again, prepares all tables and saves them. The code is in `crates/ds-run`, and `save.rs` has the complete order. The app calls it from its worker, and `datasmith` calls it from `crates/ds-cli/src/job.rs`. There is no second implementation of a step.

1. **Look at the destination.** The run stops when a question of the project is open or when the destination is one of the sources.
2. **Read.** `ds-import` reads the files, and `ds-postgres` reads the tables of a server. The rows go into the working data without a change of a step.
3. **Compare.** The run compares the files with the last ones. A change that can give wrong values becomes a question.
4. **Prepare.** `ds-engine` runs the steps and decides about each row.
5. **Save.** `ds-output` or `ds-postgres` writes the tables.

A run ends with saved tables, with nothing new, with a question for a person, with an error, or because a person stopped it. The type `State` in `crates/ds-run/src/run.rs` holds the state of a run. A state only goes forward, and an end never changes. Only the work itself changes it.

### All or nothing

The destination gets everything or stays as it was.

- A new SQLite database is written beside the old one, checked, and then takes its name in one step.
- A SQLite database that keeps its rows changes inside one transaction. This is also true for new tables beside things of other people.
- Postgres changes inside one transaction.
- Files are also written beside the old ones first. To replace a folder, the run first gives the old folder another name. After a crash between the two moves, the next run gives the old folder its name again.

A run writes its record before it changes the destination. So the next run can put a run in order that a crash ended.

### Without the app

The app can export a pipeline folder with the program `datasmith`, the recipe, the private values of the steps (`private.json`) and the settings. When the person asks for it, the app also writes the passwords and the keys of the copies into the folder. `crates/ds-project/src/pipeline.rs` owns this folder. A run of the folder first saves the database and then each protected copy. It stops at the first part that does not end well.

A question goes into the state of the folder, and the run changes nothing for that part. [Pipelines](pipelines.md) describes the files, the commands, the exit codes, the schedule and the local API.

## How rows are counted

Every row of a source table has exactly one end. The type `Count` in `crates/ds-run/src/tables.rs` holds the sum:

```
read = saved + joined + set aside + removed
```

- **Saved:** the row is in the result.
- **Joined:** the row is a part of a new row, for example after a group step.
- **Set aside:** the row waits for a person, for example because a value does not fit its type.
- **Removed:** a step or a decision removed the row, for example a filter.

The number of rows in the database is a separate number, because one source row can become several rows, and a row can be added for a partner that is missing.

`ds-engine` gives each row the first reason that takes it, in `crates/ds-engine/src/rows.rs`. It then compares the sum of all reasons with the number of source rows. `ds-run` checks the sum again after the last step. When a sum does not balance, the run fails and saves nothing.

Some steps give a table other rows, such as a group or a pivot. The recipe cuts the steps into stages at these places. The engine keeps which old rows each new row comes from, so the count still goes back to the files.

## Where protection lives

A protected copy is a second result, made from the same clean tables. The work has four places:

- `ds-protect` guesses what a column says about a person and changes values in memory. It has the key and all calculations with it.
- `ds-engine` measures what somebody can still find out, counted for each person, in `risk.rs` and its folder.
- `ds-run` plans, makes, measures and writes the copy, in `protect.rs` and its folder. The preview, the measurement and the saving make the copy in the same way.
- `ds-app` shows it and takes the decisions of the person, in `protecting.rs` and its folder.

A column that nobody confirmed does not enter a copy. The app says what risk remains, and it never promises that nobody can be found. [Protected copies](protection.md) describes the methods, the measurement and the limits.

## Help from a language model

**Decided:** this help is optional and never decides. It is off at the start.

`crates/ds-app/src/helper.rs` writes the text for the model and checks the answer. `crates/ds-app/src/asking.rs` keeps the way that the person chose, in a file of this computer and not in a project. `ds-ask` sends the request, or starts the program of the person that sends it (`crates/ds-ask/src/program.rs`). Only `ds-app` depends on `ds-ask`, so the command `datasmith` cannot contact a model.

An answer only becomes proposed steps. The person opens each one as a normal preview. [Help from a language model](helper.md) describes what is sent and what an answer can do.

## Checks

`pnpm run validate` runs the checks in this order, and stops at the first one that fails:

1. `format`, `rules`, `types` and `lint` check the text of the code. `rules` has the rules of this repository, such as no data files, and it checks the commit messages.
2. `web` and `test-web` build the interface and run its unit tests.
3. `clippy` and `test-rust` check and test the complete workspace. The tests use a Postgres server in a container when the computer can run one.
4. `licenses` and `audit` check the dependencies.

The browser tests of `apps/desktop/tests` are not a part of `validate` or of CI. Run them by hand.

[Dependencies](dependencies.md) says why each dependency is there.

### The scenario

`pnpm run scenario` builds the programs and runs two things:

1. **A small company.** The example `scenario` of `ds-app` goes the complete path through the same commands as the window. It starts with an empty home. It also runs the pipeline folder and the local API. With a Postgres server, it does the path a second time, to Postgres.
2. **The lab.** `ds-lab check` makes messy files from a seed, runs them, and compares each result with its known answer.

On Linux both programs run without a network, when the system has a way to take it away. In CI on Linux this is required.

### The gate of the lab

A case of the lab has files and a `truth.json` with the right result. The lab never asks the app if a result is right. The worst verdict is "wrong in silence": something is wrong, and the app did not say it.

The gate is 0 results that are wrong in silence. `ds-lab check` fails with one. It also fails when a planted failure of protection is not found or not measured as calculated.

### CI

`.github/workflows/check.yml` runs for each push to a branch, on Linux and on Windows. Both build the interface first, because the app contains it. Then both run `validate` and `scenario`. A third job builds the `.deb` and the Windows installer and keeps them for 14 days. Nothing installs them.

Windows leaves out the steps `rules`, `licenses` and `audit`, because they do not depend on the system. It has no Postgres server and keeps its network during the scenario.
