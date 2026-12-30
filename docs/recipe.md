# The recipe file

A recipe says how Datasmith makes a database from your files. It names the sources, the tables, the steps and the destination. It is one text file, so you can read it, compare two versions and give it to another person.

This page describes format 1, the only format that exists now. A claim with the name of a test is shown by that test. The other claims come from reading the code.

## What to know before you share or open one

- A recipe is a list of typed parts. It has no field for SQL, scripts, passwords, keys or the path of a file.
- A recipe can still have private words. Names of columns, headers of files and notes are in it. Read [Which values can be in a recipe](#which-values-can-be-in-a-recipe) before you share one.
- The app checks the complete file before it opens it. A file with a part that the app does not know is refused.
- The checks show that a recipe is well formed. They do not show that its steps are right for you. A step can remove rows, so look at the steps before you run them.

## The file

- The file is JSON in UTF-8. A byte order mark at the start is accepted.
- The normal name is `recipe.datasmith.json`. The person can move it to another folder or give it another name. A pipeline folder has a file with the same name.
- The app writes it with indents and a final new line. The same recipe always gives the same text. (`a_recipe_is_the_same_after_writing_and_reading`)
- The names of fields use camel case, such as `nextId`. An empty optional field is not written.
- A part that can have several forms says which one with the field `type`.
- If another program changed the file while the project is open, the app does not write over it. It asks you to open the project again.
- The field `format` has the version, and the app reads it before everything else. With a number above 1, the app says that a newer version wrote the file and does not read the rest. With 0 or without the field, the file is refused. (`other_files_are_refused`)

## Top level

| Field         | What it has                                                   |
| ------------- | ------------------------------------------------------------- |
| `format`      | The version of the format                                     |
| `id`          | The id of the project                                         |
| `name`        | The name of the project                                       |
| `nextId`      | The next free number for an id. A number is never used again. |
| `sources`     | The files or databases to read, and the tables inside them    |
| `tables`      | The tables of the result, each with its steps and its key     |
| `relations`   | How the tables fit together                                   |
| `destination` | The kind of destination, without its place. Optional.         |
| `copies`      | The protected copies                                          |

## Ids

Steps, keys and relations refer to a column by its id and never by its name. So a person can rename a column and nothing breaks.

An id is one letter and a number without zeros at the start, such as `c7`. All parts of a recipe share one set of numbers. Each number is used one time and is less than `nextId`. (`an_id_has_one_form`, `parts_that_do_not_fit_are_faults`)

| Letter | Part                          | Letter | Part           |
| ------ | ----------------------------- | ------ | -------------- |
| `s`    | Source                        | `p`    | Step           |
| `a`    | Area, a table inside a source | `r`    | Relation       |
| `t`    | Table of the result           | `y`    | Protected copy |
| `c`    | Column                        |        |                |

Three ids are random. They have one letter and 16 lower-case hexadecimal digits: `d` for the project, `k` for the key of a copy, and `v` for a private value. A `k` id is only the name of the key, not the key. A `v` id is only a reference. The value is in another file.

## Sources and areas

A source has `id`, `name`, `format`, `folder` and `areas`. When `folder` is true, the files of a folder are read one below the other. The place of the source is not in the recipe.

| `format.type` | What it reads      | More fields in `read`                                            |
| ------------- | ------------------ | ---------------------------------------------------------------- |
| `text`        | CSV and similar    | `encoding`, and `separator`: one character or null               |
| `book`        | Excel, LibreOffice | None                                                             |
| `database`    | SQLite, Postgres   | None                                                             |
| `json`        | JSON               | `tables`: the lists inside the file, each with `path` and `name` |

An area is one table inside a source. These are its main fields:

- `sheet` is the name of the sheet or of the table in a database.
- `headerRows` is 0, 1 or 2. With 0, the columns are known only by their order.
- `columns` has one entry for each column of the file. `header` is the header, `also` has other headers for the same column, and `never` has headers that are not this column.
- `ignored` has headers that the person does not want.
- `rows` says what happens with hidden rows, doubtful totals and rows with a single cell: `keep`, `remove` or `setAside`.
- `file` is the column with the name of the file. It exists only when `folder` is true. (`only_the_tables_of_a_folder_have_the_name_of_the_file`)
- `open` lists guesses that nobody confirmed. A run waits until a person answers.

## Tables

| Field        | What it has                                                                                |
| ------------ | ------------------------------------------------------------------------------------------ |
| `id`, `name` | The id and the name in the destination                                                     |
| `input`      | Where the rows come from: `areas` of sources, or the `split` step of another table         |
| `steps`      | The steps, in order                                                                        |
| `key`        | `columns` that identify a row, or a `generated` column with a number                       |
| `required`   | Columns that need a value                                                                  |
| `notes`      | Free text of a person, for the table or for a column                                       |
| `refused`    | Suggestions that a person closed, so that the app does not repeat them                     |
| `existing`   | What to do with rows and blanks when the table is already in the destination               |
| `about`      | Who the table is about, and what each column says about a person. Protected copies use it. |

Two tables or two columns of one table cannot have the same name. Upper and lower case count as the same. (`two_columns_never_have_the_same_name`)

## Steps

A step has an `id` and an `action`. `off` is true when the person turned the step off. `open` is true when the app is not sure, and then a run waits for an answer. The field `type` of the action is the kind.

| Kind         | What it does                                                 | Main fields                                                      |
| ------------ | ------------------------------------------------------------ | ---------------------------------------------------------------- |
| `rename`     | Changes the name of a column                                 | `column`, `name`                                                 |
| `remove`     | Removes columns                                              | `columns`                                                        |
| `clean`      | Removes extra spaces or accents, or changes the case         | `columns`, `how`                                                 |
| `missing`    | Says which words mean that there is no value                 | `column`, `words` (private)                                      |
| `replace`    | Replaces complete values, also cells that a person corrected | `column`, `pairs` (private)                                      |
| `setType`    | Gives a column its type                                      | `column`, `to`, `misfits`                                        |
| `copy`       | Copies a column                                              | `column`, `to`                                                   |
| `join`       | Joins the text of two or more columns                        | `columns`, `between`, `to`                                       |
| `formula`    | Calculates a new column                                      | `formula`, `to`                                                  |
| `cut`        | Cuts a column into 2 to 20 columns                           | `column`, `at`, `from`, `to`                                     |
| `fill`       | Fills empty cells with the value above                       | `columns`                                                        |
| `filter`     | Keeps or removes rows                                        | `keep`, `condition` (its values are private)                     |
| `duplicates` | Keeps one row of each group of repeated rows                 | `columns`, `keep`                                                |
| `lookup`     | Brings columns from another table                            | `table`, `pairs`, `take`                                         |
| `unpivot`    | Turns columns into rows                                      | `columns`, `label`, `value`, `missing`                           |
| `group`      | Makes one row for each group                                 | `columns`, `figures`                                             |
| `pivot`      | Turns rows into columns                                      | `columns`, `label`, `value`, `to`, `several`, `labels` (private) |
| `rule`       | Checks the values                                            | `rule` (its limits, lists and shapes are private), `otherwise`   |
| `split`      | Moves columns to another table                               | `into`, `key`, `columns`, `conflicts`                            |

"Private" means that the recipe has only a `v` id there.

- `misfits` and `otherwise` say what happens with a value that does not fit: `setAside`, `empty` or `stop`.
- The types are `text`, `integer`, `decimal`, `date`, `dateTime`, `time` and `boolean`. The type also says how to read the value, for example the decimal mark or the order of day and month. A unit can only come from a closed list of currencies, or be `%`. (`a_recipe_only_has_known_units`)
- `between` and `at` come from a closed list of separators, such as `space`, `comma` or `dash`.

### Formulas

A formula is a tree of typed parts, not a text. The app turns the text that a person writes into this tree. The recipe has only the tree, and it never has SQL.

A part is a `column`, a `number`, a `value` (with a `v` id), a `truth`, a `missing`, or a `call` of a function. The functions come from a closed list, such as `add`, `if`, `round` or `year`. A formula has at most 500 parts and 40 levels. (`a_formula_that_is_too_deep_is_refused`)

## Relations and destination

A relation has `id`, `from`, `columns`, `to` and `withoutPartner`. The columns must match the key of the other table, in count and in type. `withoutPartner` says what happens with a row that has no partner: `setAside`, `empty` or `add`. Without this field, a run asks when it finds such a row. Relations cannot make a circle, and two tables cannot need each other. (`two_tables_cannot_need_each_other`)

The destination has a `type`. For `sqlite` and `postgres`, `way` is `replace`, `add` or `update`. For `files`, `format` is `csv`, `excel` or `parquet`. The path, the server, the user and the password are not in the recipe.

## Protected copies

| Field                    | What it has                                                                        |
| ------------------------ | ---------------------------------------------------------------------------------- |
| `id`, `name`, `language` | The id, the name, and the language of invented values                              |
| `receiver`               | `team`, `organization` or `everybody`                                              |
| `group`                  | The smallest group of people, from 2 to 1,000,000                                  |
| `key`                    | `kept` with a `k` id, or `once`. The secret is not here.                           |
| `columns`                | The method for each column that a person decided                                   |
| `leavesOut`              | True when people whose description is shared by too few people are not in the copy |
| `accepted`               | The risk that a person accepted. A later copy with more risk stops.                |
| `destination`            | The kind of destination, without its place                                         |

A column that nobody confirmed does not enter a copy. (`a_column_that_nobody_confirmed_is_not_in_the_copy`) [Protected copies](protection.md) explains the methods and the risk that remains.

## Which values can be in a recipe

These values are **not** in a recipe. It has only a `v` id for them:

- Values of a filter, of a list and of a rule, with their limits and shapes.
- Values that a step replaces, and the new values. This includes corrected cells.
- Words that mean "no value", "yes" or "no".
- The labels of a pivot step.
- Texts in a formula, and numbers that a formula compares with something.

They are in the private part of the project, in the file `private.json`. Only the user of the computer can open that file. It also has the places of sources, destinations and copies. A test plants values, makes complete runs and looks for the values in the data of the app. Only the private part has them. (`every_row_of_every_case_has_a_place_and_no_value_leaves_the_database`)

These things **are** in a recipe, and they can say something private:

- **Names** of the project, sources, tables and columns.
- **Headers** of the files, names of sheets, and names of fields in a JSON file. If a file has data in its header, that data is in the recipe. The same happens when a row of data was taken as the header.
- **New columns of a pivot step.** Their names usually come from the values of a column.
- **Notes**, exactly as the person wrote them.
- **Numbers in a formula** that are not in a comparison, such as `1.16`.
- **Settings of protected copies:** the size and limits of number ranges, who receives a copy, the accepted risk, and which columns identify or describe a person.

So read these parts before you give a recipe to somebody. A pipeline folder is different: it has the recipe and also a `private.json` with the values. Do not share it as if it were only a recipe.

## What the app checks when it opens a recipe

There are two results. A **fault** refuses the complete file. A **broken part** lets the file open, but the part does nothing and a run waits for a person. A message about a fault says the place and the reason. It does not repeat a name or a value of the file.

### The file is refused

- It is too large, it is not a recipe, or a newer version wrote it.
- It has an unknown field, an unknown kind of step or an id with a wrong form. (`a_step_that_does_not_exist_is_refused`)
- Two parts have the same id, or an id is not less than `nextId`.
- A name is empty or too long, it has control or invisible characters, or two tables, two copies or two columns that a file gives have the same name.
- A table, a step or a relation refers to a part that is nowhere in the recipe, or tables make a circle.
- A list that needs something is empty, or a formula or a condition is too deep.
- It asks for more than a limit below. The app checks the size first, so a very large recipe does not cost time. (`a_recipe_that_asks_for_too_much_work_is_refused_at_once`)

| Limit                                                       | Largest     |
| ----------------------------------------------------------- | ----------- |
| Size of the file                                            | 16 MiB      |
| Sources, tables, relations, copies                          | 500 of each |
| Areas of a source                                           | 500         |
| Lists of a JSON file                                        | 1,000       |
| Columns of a table, headers of an area                      | 4,000       |
| Steps of a table                                            | 5,000       |
| `unpivot`, `group` and `pivot` steps of a table             | 10          |
| Closed suggestions of a table                               | 32,000      |
| Columns in the list of a copy                               | 100,000     |
| Letters of a name                                           | 200         |
| Letters of a header, a JSON path or a note                  | 4,000       |
| Levels of a condition                                       | 8           |
| Decimals of a number                                        | 18          |
| Work of all steps, counted as columns that the app looks at | 100,000,000 |

### The file opens, but a part waits

- A step lost its column, or the column has another type now. (`a_step_that_lost_its_column_does_nothing_and_waits`)
- A step gives a column a name that the table already has, fills a column that is already filled, or removes all columns.
- The private values of a step are not on this computer. (`a_step_without_its_values_is_found`)
- A private value does not fit the type of its column. (`a_limit_that_is_not_of_the_type_breaks_only_its_step`)
- The columns of a key are gone, or a relation does not match the key of the other table.

A step that is off asks nothing. (`a_step_that_is_off_asks_nothing`) The app checks the inside of its action only when somebody turns it on. The ids and the names of its new columns are checked at once, and the step counts for the limits of size.

### A recipe of another person

A recipe of another person arrives without its private values and places. The app asks where your files are, and each step that needs a value says so. If you copy a recipe on the same computer, the copy starts with the values and the places of the sources that this computer knows. It does not get the destination, the places of the copies, the pipeline folder or the schedule. (`a_moved_file_and_a_copied_file_find_their_values`)

The answers of the other person are in the file. This includes confirmed guesses, the class of each column and the accepted risk of a copy. Check them, because your data can be different.

## Example

This recipe reads a list of products from a CSV file, reads the price as a decimal, keeps the rows from a certain price and saves the table in SQLite. It is written by hand from the definitions in the code, and no test reads it.

```json
{
  "format": 1,
  "id": "d00000000000000a1",
  "name": "Product list",
  "nextId": 10,
  "sources": [
    {
      "id": "s1",
      "name": "products",
      "format": { "type": "text", "read": { "encoding": "utf8", "separator": "," } },
      "areas": [
        {
          "id": "a2",
          "headerRows": 1,
          "columns": [
            { "id": "c3", "header": "Code" },
            { "id": "c4", "header": "Price" }
          ]
        }
      ]
    }
  ],
  "tables": [
    {
      "id": "t5",
      "name": "products",
      "input": {
        "type": "areas",
        "areas": ["a2"],
        "columns": [
          { "id": "c6", "name": "code", "from": ["c3"] },
          { "id": "c7", "name": "price", "from": ["c4"] }
        ]
      },
      "steps": [
        {
          "id": "p8",
          "action": {
            "type": "setType",
            "column": "c7",
            "to": { "type": "decimal", "mark": "point", "scale": 2 },
            "misfits": "setAside"
          }
        },
        {
          "id": "p9",
          "action": {
            "type": "filter",
            "keep": true,
            "condition": { "type": "atLeast", "column": "c7", "limit": "v00000000000000b2" }
          }
        }
      ],
      "key": { "type": "columns", "columns": ["c6"] }
    }
  ],
  "destination": { "type": "sqlite", "way": "replace" }
}
```

The price of the filter is not in the file. It has only the id `v00000000000000b2`. Another person who opens this recipe sees that the last step has no value, and gives one.
