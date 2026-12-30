# Interface

**Decided:** the idea, the colors, the type, the words and the behavior in this file. A change of a value here needs a reason.

## Idea

The app is a **workbench with one table on it**. The person always sees their own data, not a diagram about their data. They change something, and the table changes in front of them.

It has one signature: **the count**. A narrow column at the left lists the steps, and between them stands the number of rows, like a sum on paper:

```
  ventas_marzo.xlsx         10,214
  Remove total rows            -12
  Remove duplicates           -201
  Dates that do not fit         -9   set aside
  ------------------------------
  To save                    9,992
```

Each number opens exactly those rows. At the end, the sum is always right. This is how a person without technical knowledge can trust the result.

One color has only one meaning: **the green of a protected copy**. Everything that shows protected data has it, and nothing else does. Nobody should confuse the original with the copy.

A person who only knows spreadsheets can finish the path. The words "ETL", "schema", "foreign key", "normalize", "pipeline" and "null" are not in the main path. A developer finds the exact words in the details of a table and in the dictionary.

## Generic patterns that are banned

If a screen has one of these, it is wrong.

- A canvas with nodes and lines, or a wizard with numbered circles.
- A dashboard of cards with one big number, an icon and a percentage in each.
- A card around every section, or cards inside cards. Use space and a thin rule.
- Gradients, glows, glass, colored shadows, and large rounded corners.
- An icon beside every heading or menu entry. Icons are for actions without room for a word.
- Badges and pills for plain text. Capital letters with wide spacing as section labels.
- Welcome messages, slogans, and empty states with an illustration.
- A shield, a lock or a grade that says "safe".
- Robots, sparkles or a chat bubble for AI.
- Text that repeats what is visible, such as "Here you can see your steps".
- A toast for something that the screen already shows.
- Animation when a page or a list appears.

## Color

Two themes, and no other choice: light, dark, or follow the system. Components use the names, never a hex value. A script checks that.

| Token         | Light     | Dark      | Use                                                  |
| ------------- | --------- | --------- | ---------------------------------------------------- |
| `frame`       | `#EEEEF1` | `#151518` | The window: title bar, steps, room around the page   |
| `frame-hover` | `#E0E0E5` | `#2A2B2F` | Pointer or keyboard row on the frame                 |
| `surface`     | `#FFFFFF` | `#1F2023` | The page, which holds the table                      |
| `raised`      | `#FFFFFF` | `#353638` | Fields, menus, popovers, dialogs                     |
| `hover`       | `#E8E8ED` | `#3B3B3F` | Pointer or keyboard row, never the selected state    |
| `touched`     | `#F7E9DC` | `#3A2A1E` | Cells that the selected step changed                 |
| `guard-bg`    | `#DDEDE9` | `#16322E` | Header band of a protected copy                      |
| `rule`        | 10% black | 10% white | Thin lines                                           |
| `rule-strong` | `#82828E` | `#868692` | Field borders, the line above the sum                |
| `text`        | `#17171F` | `#ECECF2` | Values and main text                                 |
| `text-2`      | `#52525C` | `#C2C2CC` | Labels, headers, units                               |
| `text-3`      | `#676772` | `#A8A8B4` | Notes, missing values, planned parts                 |
| `accent`      | `#404048` | `#ECECF2` | Links, focus outline, selected step, main button     |
| `on-accent`   | `#F4F4F7` | `#27282A` | Text on the main button                              |
| `guard`       | `#0B5F55` | `#6FC9B9` | Only for protected data                              |
| `problem`     | `#7A4F00` | `#DDB158` | Values that do not fit, open questions               |
| `danger`      | `#A12A20` | `#F09184` | Only for something that was lost or cannot be undone |
| `close`       | `#D93B3B` | `#E54545` | The button that closes the window, under the pointer |
| `on-close`    | `#FFFFFF` | `#FFFFFF` | The cross on that button                             |
| `scrim`       | 35% dark  | 55% black | What a dialog puts over the window                   |

The neutral colors are the ones of the other apps of the same maintainer, so the apps look like one family. The accent is neutral too. The colors that carry a meaning (`touched`, `guard`, `problem`, `danger`) belong to Datasmith.

All text colors have a contrast of at least 4.5 on every background, with one exception: `text-3` on `frame-hover` in the light theme has 4.25, so a row on the frame uses `text` or `text-2`. `rule-strong` has at least 3 where a field stands. Color is never the only sign: a changed cell also has a small corner mark, and a value that does not fit has a dotted underline.

## Type

IBM Plex Sans for the interface, and IBM Plex Mono for the values in cells. Both are in the app. The second font has a job: a person who looks for a wrong value must see the difference between `0` and `O`, `1` and `l`, and one or two spaces.

| Role                      | Size and line | Weight                   |
| ------------------------- | ------------- | ------------------------ |
| Page title                | 20 / 26       | 600                      |
| Section                   | 15 / 22       | 600                      |
| Body, field, button, step | 14 / 20       | 400, and 600 for the sum |
| Cell                      | 13 / 20, mono | 400                      |
| Note, unit                | 12.5 / 16     | 400                      |

Prose is at most 68 characters wide. Use `rem`. Numbers are aligned right, with figures of equal width, and written in the format of the language. A minus is the real sign (U+2212).

## Space and shape

- Steps of 4 px: 4, 8, 12, 16, 24, 32, 48.
- Table rows are 28 px high, and controls are 32 px.
- Corners are 6 px on controls and 8 px on the page and on floating surfaces. The table has square corners.
- Floating surfaces have one thin `rule` border and one soft shadow. Nothing else has a shadow.
- Motion: 120 ms for color, 160 ms for panels. None when the system asks for reduced motion.

## Window

The smallest window is 900 by 600. The layout depends on the space of its container.

The system draws no title bar. The app has its own bar, 36 px high, on `frame`. It holds the way back, the name of the project, the five tabs, the progress of long work, undo, redo, the settings, and at the right the three buttons of the window on every system. A drag on its free room moves the window, and a double click fills the screen. The buttons of the window are not in the order of the Tab key, because the system has its own keys for them. A dialog covers the bar, so it repeats the free room and the three buttons.

The page is a sheet on the frame: `surface`, one thin `rule` border, 8 px corners, and 6 px of frame at the right and below. The steps stand directly on the frame, without a line between them and the page.

```
+---------------------------------------------------------------------------------------+
| < Ventas 2026      |  Files   Clean   Database   Protect   Run          ...  _  []  x |
+--------------------+---------------------------------------------+--------------------+
|                    |  Ventas   Clientes   +                      | Fecha              |
|                    |                                             | Date               |
| ventas_marzo.xlsx  |  Fecha      | Cliente  | Total      | ...   |                    |
|            10,214  |  ▇▇▇▇▇▇▇▇▁  | ▇▇▇▇▇▇▇▇ | ▇▇▇▇▇▇▇▁▁  |       | 9,983  fit         |
|                    |  2026-03-01 | C-0012   |   1,250.00 |       |     9  do not fit  |
| Remove totals -12  |  2026-03-01 | C-0044   |     310.50 |       |    22  missing     |
| Duplicates   -201  |  2026-03-02 | C-0012   |          – |       |                    |
| Set aside      -9  |  ...                                        | Day, month, year   |
| ---------------    |                                             | because 14 values  |
| To save     9,992  |                                             | allow only this.   |
|                    |                                             | Change             |
| + Step             |                                             |                    |
+--------------------+---------------------------------------------+--------------------+
```

- **Steps:** 240 px on `frame`. **Column panel:** 300 px, opens when a column or a step is selected, and moves the table. Below 1100 px it covers the table, with a way back. The form of a step stays beside the table in every window, because the table shows what the step does.
- **The strip** under each header shows which part fits, does not fit, and is missing. A click filters.
- The five tabs are the path, but they are not a wizard. A person can go to any of them at any time. A tab with an open question has its number, such as "Database 2".

## Behavior

- **Selected state** is a line or a check mark in `accent`, never only a background.
- **Focus:** text fields have no outline. Everything else has a 2 px `accent` outline for the keyboard only.
- **Loading:** show nothing for 200 ms, then thin bars in the shape of the table. A long read shows real progress, and what was read can already be seen. The progress of long work and its "Stop" stand in the title bar, so the page does not move. Everything long can be cancelled.
- **Errors:** one plain sentence and an action in the place where it happened. Say what happened and what is still safe: "The database did not answer. Nothing was changed there." No codes on the first level.
- **Dialogs** are rare. Changes have undo. A question before an action exists only for deleting a key and for replacing a database that has other content.
- No checkbox to accept a warning, and no disclaimer that must be confirmed.
- Use our own select, tooltip and confirmation. Never the native `select` or `window.confirm`.
- Copying cells gives tab-separated values that a spreadsheet understands.
- The table only draws visible rows and gets pages from Rust. It has the ARIA roles of a grid.

## Keyboard

| Key                                   | Action                              |
| ------------------------------------- | ----------------------------------- |
| Arrows, Home, End, Page Up, Page Down | Move in the table                   |
| Enter                                 | Open the column or the step         |
| `Ctrl+K`                              | Search columns, steps and actions   |
| `Ctrl+F`                              | Search values in the table          |
| `Ctrl+Z`, `Ctrl+Shift+Z`              | Undo, redo                          |
| `Alt+Up`, `Alt+Down`                  | Move the selected step              |
| Delete                                | Remove the selected step            |
| Escape                                | Close the top layer, then the panel |
| `Ctrl+1` to `Ctrl+5`                  | The five tabs                       |
| `Ctrl+Enter`                          | Run                                 |
| `?`                                   | List of keys                        |

## Words

- Sentence case, short verbs, and the same word for the same thing: "Run" starts "Running" and ends with "Finished".
- A heading has no description below it. A needed description is one flowing sentence.
- Say "missing", not "null". Say "does not fit", not "invalid" or "error". Say "set aside", not "rejected".
- Spanish is written as Spanish, for a reader in Mexico, and not translated word by word: "Apartadas" for set aside, "No coincide" for does not fit, "Copia protegida", "Se repite siempre con". Dates, decimals and names of months follow the language.
- The interface language and the format of the data are different things. A person with a Spanish app can have files with a decimal point.

## Where it is in the code

- `apps/desktop/src/lib/styles/tokens.css` is the only file with color values.
- `apps/desktop/src/lib/ui` has the shared pieces. `pnpm --dir apps/desktop dev` shows all of them at `/gallery.html`.
- `apps/desktop/src/lib/text` has the texts, one typed catalog for each language. TypeScript refuses a catalog with a missing text.
- `apps/desktop/src/lib/table` has the table.
- `pnpm --dir apps/desktop test:e2e` opens the screens in a browser and checks them with axe, also at 900 px. With the variable `SHOTS`, it saves pictures in that folder.
