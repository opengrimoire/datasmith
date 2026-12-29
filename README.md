# DataSmith

DataSmith is a desktop app that turns messy files into a sound database. It also makes protected copies that can be shared, and it repeats the work when new files arrive. It is for people who know their data but not data engineering.

It is free and open source, and it works on your own computer. It needs no account and no network.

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

The interface is in English and Spanish.

The app only reads from a server that is a source. The connection to a Postgres server is encrypted and its certificate is checked, unless you choose otherwise. The password is not in the project or its recipe. It is in a file in the data folder of the app that only your user can open, and it is not encrypted.

## Build

You need [Node.js](https://nodejs.org) 24, [pnpm](https://pnpm.io) 12, [Rust](https://rustup.rs), a C++ compiler, and the [system packages of Tauri](https://tauri.app/start/prerequisites/).

```sh
pnpm install
pnpm run app
```

The first build compiles a database engine, so it can take an hour on a small computer. The next ones are fast. The app has an example with invented data, so you can try it without a file of your own.

## License

[Apache License 2.0](LICENSE).
