# Datasmith

Datasmith is a desktop app that turns messy files into a sound database. It also makes protected copies that can be shared, and it repeats the work when new files arrive. It is for people who know their data but not data engineering.

It is free and open source, and it works on your own computer. It needs no account and no network.

![The table of the example with invented data: the questions of the app at the left, and the count of every row](docs/images/clean.png)

![The proposed database of the example: a relation with its evidence, the tables with their keys, and the place of the result](docs/images/database.png)

The images show the example of the app, which has invented data.

## What works today

- **Read** text files (CSV, TSV and others), Excel (`.xlsx` and `.xls`), OpenDocument spreadsheets, JSON (also one record in each line), SQLite databases and the tables of a Postgres server. Lists inside a JSON file become related tables. The app finds the tables, the header, the letters and the separator, also when a file has titles, notes, total rows or several tables in one sheet.
- **Understand** each column. The app proposes a type with its reason and shows the values that do not fit. When the file does not have the answer, for example if the day or the month comes first, it asks.
- **Correct** a cell, a type, a name, or the words that mean "missing". Each change has undo.
- **Change** the table with steps: filters, formulas, similar spellings, months that become rows, groups, values of another table, and rules. The app shows the result before you accept a step.
- **Repeat** the work with the next file, or with a folder of files. The app says what changed and asks only about that.
- **Count** every row. A row is saved, removed for a reason that you can see, or set aside. The numbers open the rows.
- **Connect** the tables. The app proposes the keys, the relations and the tables that hide inside another one, with its evidence. You decide.
- **Save** into a SQLite or Postgres database with exact types and keys, or as an Excel workbook, CSV files or Parquet files. What was there before stays as it was until the new result is complete.
- **Explain** the saved tables with a page beside them, and the same as JSON: what each table and column means, its type, its relations and the file it comes from. It has no values of the data.
- **Protect** a copy for somebody who must not know who the people are. The app proposes what is about a person and what happens to it, and says with numbers what somebody can still find out. It never calls a copy anonymous. [What it does, measures and cannot know](docs/protection.md) has the name of a test for each claim.
- **Repeat** the work without the app. The screen Run makes a folder with a small program that reads the new files on a schedule or when a file arrives, and that can serve the result to other programs on the same computer. When a file has another shape, it stops, changes nothing and asks. [What a pipeline folder does and cannot do](docs/pipelines.md) has the name of a test for each claim.
- **Ask** in your own words for steps, when you want. This help from a language model is off until you choose a way: copy and paste by hand, a program that you already use with your account (Claude Code, Codex, Antigravity or another agent that speaks ACP), a service with your key, or a model on your computer. The model gets the names and the shapes of the columns and never a value of a cell. It only proposes steps, and you see each result before you accept it. [What the help sends and cannot do](docs/helper.md).

The interface is in English and Spanish.

The app only reads from a server that is a source. The connection to a Postgres server is encrypted and its certificate is checked, unless you choose otherwise. The password is not in the project or its recipe. It is in a file in the data folder of the app, and it is not encrypted.

## Build

You need [Node.js](https://nodejs.org) 24, [pnpm](https://pnpm.io) 12, [Rust](https://rustup.rs), a C++ compiler, and the [system packages of Tauri](https://tauri.app/start/prerequisites/).

```sh
pnpm install
pnpm run app
```

The first build compiles a database engine, so it can take an hour on a small computer. The next ones are fast. The app has an example with invented data, so you can try it without a file of your own.

`pnpm run package` makes the package for the system that you build on: a `.deb` for Linux or an installer for Windows. The package has the app, the command `datasmith` and the licenses of the included packages. The packages are not signed.

`pnpm run validate` runs every check. `pnpm run scenario` goes the complete path of a small company with invented files, without a network.

## Known limits

This is a first prototype. Nobody outside the project has used it yet.

- The app proposes and asks, and it can still be wrong. The checks measure 0 results that are wrong in silence on the generated messy files of the project, which are not your files. Look at the counts and at the rows that were set aside.
- These changes inside the values are not noticed: a number such as 0 or 9999 that means "missing", another unit in the same column, and codes that change their letters but keep their shape.
- A protected copy lowers the risk and does not remove it. The page of each copy says what somebody can still find out. Somebody who already knows some events of a person can often find that person when the event columns stay.
- Passwords of saved connections, keys of protected copies and the key of a language model service are files that only your user can open on Linux. On Windows they have the permissions of their folder. They are not encrypted and not in the keyring of the system.
- With 1 million rows and 20 columns the app needs about 1 GB of memory and about half a minute to read the file. Larger files work, more slowly.
- Parquet files and other database servers than Postgres are not sources. Relations of a table with itself are not supported.
- The packages are not signed, and the app does not update itself. The automatic checks build the Windows package, and nobody installed or tried it.
- The help from a language model was never measured with a real model, and nobody sent a real request through a program of a service.

## More to read

- [Architecture](docs/architecture.md) and the [format of a recipe](docs/recipe.md).
- [Protection](docs/protection.md), [pipeline folders](docs/pipelines.md) and [help from a language model](docs/helper.md).
- [Interface](docs/ui.md) and [dependencies](docs/dependencies.md).

## License

[Apache License 2.0](LICENSE).
