import type {
  ColumnAsk,
  ColumnKind,
  ColumnNotice,
  DateFormat,
  Encoding,
  Evidence,
  RunCause,
  RunOutcome,
} from "../api/generated/commands.ts";

const numbers = new Intl.NumberFormat("en-US");
const lists = new Intl.ListFormat("en-US", { type: "conjunction" });
const n = (value: number): string => numbers.format(value);
/** A number with its word. */
const some = (value: number, one: string, more: string): string => `${n(value)} ${value === 1 ? one : more}`;
const rows = (value: number): string => some(value, "row", "rows");
/** The first names of a list, and how many more there are. */
const list = (names: readonly string[]): string => {
  const shown = names.length > 4 ? names.slice(0, 3) : names;
  const more = names.length - shown.length;
  return lists.format(more > 0 ? [...shown, `${n(more)} more`] : shown);
};

const kinds: Record<ColumnKind["type"], string> = {
  raw: "Not decided",
  text: "Text",
  integer: "Whole number",
  decimal: "Decimal number",
  date: "Date",
  dateTime: "Date and time",
  time: "Time",
  boolean: "Yes or no",
};

const formats: Record<DateFormat, string> = {
  yearFirst: "year, month, day",
  dayFirst: "day, month, year",
  monthFirst: "month, day, year",
  named: "the month as a word",
  serial: "the number of a spreadsheet",
};

/** The parts of a union by the name of their type. */
type Of<Union extends { type: string }, Name extends Union["type"]> = Extract<Union, { type: Name }>;
/** One text for each type of a union. */
export type Texts<Union extends { type: string }> = {
  [Name in Union["type"]]: (item: Of<Union, Name>) => string;
};

const evidence: Texts<Evidence> = {
  dayFirst: (it) => `Day, month, year, because ${some(it.rows, "value allows", "values allow")} only this.`,
  monthFirst: (it) => `Month, day, year, because ${some(it.rows, "value allows", "values allow")} only this.`,
  bothOrders: (it) =>
    `${some(it.day, "value allows", "values allow")} only day, month, year, and ${n(it.month)} only month, day, year.`,
  twoWays: (it) => `${some(it.rows, "value", "values")} can be read as day or as month first.`,
  point: (it) =>
    `The point separates the decimals, because ${some(it.rows, "value allows", "values allow")} only this.`,
  comma: (it) =>
    `The comma separates the decimals, because ${some(it.rows, "value allows", "values allow")} only this.`,
  bothMarks: (it) =>
    `${some(it.point, "value has", "values have")} a decimal point, and ${n(it.comma)} a decimal comma.`,
  groups: (it) =>
    `${some(it.rows, "value looks", "values look")} like 1,234 or 1.234. The mark can be for thousands or for decimals.`,
  leadingZeros: (it) =>
    `Text, because ${some(it.rows, "value starts", "values start")} with a zero that a number would lose.`,
};

const asks: Texts<ColumnAsk> = {
  dateOrder: () => "Does the day or the month come first?",
  decimalMark: () => "Which mark separates the decimals?",
  mixedFormats: (it) =>
    it.twoWays
      ? "The dates are written in several ways, and some can be read in two ways. Is this right?"
      : "The dates are written in several ways. Is this right?",
  missingWord: (it) => `Does \u201c${it.word}\u201d mean that the value is missing?`,
  mostly: (it) =>
    `${some(it.rows, "value is", "values are")} different from the others. Is this the right type?`,
  percentages: () => "Some values have a percent sign. 5% becomes 0.05. Is this right?",
  serialDates: () => "These numbers can be dates of a spreadsheet. Are they dates?",
  century: () => "The years have two digits. Is the century right?",
  yesNo: () => "Do these two words mean yes and no?",
  identifier: () => "Is this a number to calculate with, or a code?",
  misfits: (it) => `${some(it.rows, "value does", "values do")} not fit. Is this the right type?`,
  currencies: () => "There are several currencies in this column. Is this right?",
};

const notices: Texts<ColumnNotice> = {
  damagedNumbers: (it) =>
    `${some(it.rows, "value looks", "values look")} like 1.23E+15. A spreadsheet already lost digits, and only the original file has them.`,
  damagedText: (it) =>
    `${some(it.rows, "value has", "values have")} broken letters. They were lost before this file.`,
  wrongCheckDigits: (it) => `${some(it.rows, "code has", "codes have")} a wrong check digit.`,
  formulaErrors: (it) => `${some(it.rows, "cell has", "cells have")} an error of a formula.`,
};

/** Every text of the interface in English. The other catalogs must have the same parts. */
export const en = {
  common: {
    app: "DataSmith",
    cancel: "Cancel",
    close: "Close",
    back: "Back",
    more: "More",
    retry: "Try again",
    stop: "Stop",
    undo: "Undo",
    redo: "Redo",
    nothingFound: "Nothing found",
    list,
    quoted: (word: string) => `\u201c${word}\u201d`,
  },
  values: { yes: "Yes", no: "No" },
  settings: {
    title: "Settings",
    theme: "Theme",
    language: "Language",
    system: "Same as the system",
    light: "Light",
    dark: "Dark",
  },
  projects: {
    title: "Projects",
    unnamed: "New project",
    exampleName: "Corner Shop",
    example: "Try with an example",
    openRecipe: "Open a shared recipe",
    name: "Name",
    opened: "Last opened",
    actions: (name: string) => `Actions for ${name}`,
    deleted: "Deleted",
    restore: "Restore",
    open: "Open",
    copy: "Make a copy",
    copyName: (name: string) => `${name} (copy)`,
    delete: "Delete",
  },
  project: {
    rename: "Change the name of the project",
    files: "Files",
    clean: "Clean",
    run: "Run",
    questions: (count: number) => some(count, "open question", "open questions"),
    leaving: "The database is not saved yet",
    leavingStops: "If you leave now, the run stops and the database stays as it was before.",
    stay: "Keep saving",
    leave: "Stop and leave",
    work: {
      reading: "Reading",
      preparing: "Preparing the table",
      checking: "Checking",
      saving: "Saving",
      finished: "Finished",
      needsDecision: "Waiting for a decision",
      failed: "Failed",
      cancelled: "Stopped",
    },
    stopped: "The table is not complete yet.",
    goOn: "Continue",
  },
  files: {
    drop: "Drop files here, or",
    choose: "choose them",
    list: "Files",
    waiting: "New",
    none: "Choose a file at the left.",
    already: (name: string) => `This file has the same content as ${name}, which is already in the project.`,
    again: (name: string) => `This is another way to read ${name}.`,
    add: (count: number) => (count === 1 ? "Add the table" : `Add ${n(count)} tables`),
    replace: "Read it this way",
    refuse: "Do not add",
    noTables: "There is no table in this file.",
    table: (place: number) => `Table ${n(place)}`,
    namesIn: "Names in",
    namesWithout: "without names",
    row: (place: number) => `row ${n(place)}`,
    data: (count: number, first: number, last: number) =>
      `${some(count, "row", "rows")} of data, from ${n(first)} to ${n(last)}`,
    totals: (count: number) =>
      `${some(count, "row is a total or repeats", "rows are totals or repeat")} the names, and will be removed`,
    separatedBy: "separated by",
    separator: "Separator",
    separators: {
      ",": "comma",
      ";": "semicolon",
      "\t": "tab",
      "|": "vertical bar",
      ":": "colon",
      " ": "space",
    },
    oneColumn: "nothing",
    lettersIn: "letters in",
    letters: "Letters",
    book: "spreadsheet",
    target: "Goes to",
    newTable: "a new table",
    nameOfTable: "Name of the table",
    sameColumns: (count: number) => `${some(count, "column is", "columns are")} the same`,
    similar: (name: string, count: number) => `${name} has ${n(count)} of these columns.`,
    addThere: "Add the rows there",
    addRows: "Add the rows",
    newColumns: (names: string) => `Only the file has: ${names}. The columns come at the end of the table.`,
    goneColumns: (names: string) => `Only the table has: ${names}. The new rows have no value there.`,
    otherWays: (names: string) => `Perhaps written in another way than in the table: ${names}.`,
    outside: (count: number) => `${rows(count)} outside of the tables will not be read:`,
    hiddenSheet: "hidden",
    doubts: {
      letters: "Do all letters look right?",
      header: "Is this the row with the names of the columns?",
      hiddenRows: (count: number | null) =>
        `The spreadsheet hides ${count === null ? "some rows" : rows(count)}. What happens with them?`,
      doubtfulTotals: (count: number | null) =>
        `${count === null ? "Some rows look" : some(count, "row looks", "rows look")} like a total of other rows. What happens with them?`,
      singleCells: (count: number | null) =>
        `${count === null ? "Some rows have" : some(count, "row has", "rows have")} only one value, like a title or a note. What happens with them?`,
    },
    yes: "Yes",
    choices: { keep: "Keep", remove: "Remove", setAside: "Set aside" },
    startHere: "Names of the columns",
    startHereTwo: "Names in this row and the next",
    startWithout: "First row of data, without names",
    rawRows: "The file as it is",
    rowActions: (place: number) => `Actions for row ${n(place)}`,
    before: "Rows before",
    after: "Rows after",
    moreColumns: (count: number) => some(count, "more column", "more columns"),
    lost: "This computer does not know where the file is.",
    choosePlace: "Choose the file",
    readAgain: "Change how it is read",
    startsIn: (place: number) => `The data starts in row ${n(place)}`,
  },
  encodings: {
    utf8: "UTF-8",
    utf16Le: "UTF-16",
    utf16Be: "UTF-16 BE",
    windows1252: "Windows-1252",
    windows1250: "Windows-1250",
    dos850: "DOS 850",
    macintosh: "Macintosh",
  } satisfies Record<Encoding, string>,
  clean: {
    noTables: "Add a table in Files first.",
    rename: "Change the name of the table",
    allRows: "All rows",
    empty: "There are no rows here.",
    noRows: "The table has no rows.",
    of: (name: string, kind: "fits" | "doesNotFit" | "missing") =>
      ({
        fits: `Values of ${name} that fit the type`,
        doesNotFit: `Values of ${name} that do not fit the type`,
        missing: `Missing values of ${name}`,
      })[kind],
    until: (step: string) => `The table after: ${step}`,
    copy: "Copy",
    copyWithNames: "Copy with the names of the columns",
    edit: "Change this value",
    openColumn: "Open the column",
    removeColumn: "Remove the column",
  },
  table: {
    question: "This column has an open question",
    place: (file: string, line: number) => `${file}, row ${n(line)}`,
    fits: (count: number) => some(count, "fits the type", "fit the type"),
    doesNotFit: (count: number) => some(count, "does not fit the type", "do not fit the type"),
    missing: (count: number) => `${n(count)} missing`,
  },
  editor: {
    label: "New value",
    save: "Change",
    every: "Every equal value of this column changes too.",
    becomes: (text: string) => `It becomes ${text}`,
    misfit: "This does not fit the type of the column.",
    missing: "It becomes a missing value.",
  },
  steps: {
    label: "Steps",
    read: "Rows of the files",
    byReading: { keep: "Kept rows", remove: "Totals and notes", setAside: "Unclear rows" },
    required: (column: string) => `${column} is missing`,
    joined: "Joined with others",
    setAside: "set aside",
    saved: "To save",
    quiet: (count: number) =>
      some(count, "step without changes in the rows", "steps without changes in the rows"),
    hideQuiet: "Show fewer steps",
    actions: (step: string) => `Actions for: ${step}`,
    edit: "Change this step",
    up: "Move up",
    down: "Move down",
    see: "See the table after this step",
    turnOff: "Turn off",
    turnOn: "Turn on",
    remove: "Remove",
    off: "off",
    rename: (column: string, name: string) => `${column} is now ${name}`,
    removeColumns: (columns: string) => `Without ${columns}`,
    clean: (columns: string, changes: string) => `${columns}: ${changes}`,
    cleaned: {
      spaces: "clean spaces",
      accents: "without accents",
      case: { lower: "in small letters", upper: "in capital letters", words: "with a capital for each word" },
    },
    copy: (column: string, name: string) => `${name} is a copy of ${column}`,
    join: (columns: string, name: string) => `${name} has ${columns} together`,
    cut: (column: string, names: string) => `${column} in parts: ${names}`,
    fill: (columns: string) => `Empty cells of ${columns} take the value above`,
    broken: {
      noColumn: "It does nothing, because a column that it needs is not there any more.",
      type: "It does nothing, because a column that it needs has another type now.",
      nothingLeft: "It does nothing, because no column would stay.",
      sameName: "It does nothing, because another column has the same name.",
      filled: "It does nothing, because this column already takes values from above.",
      other: "It does nothing after the changes before it.",
    },
    missing: (columns: string, words: string) => `${words} in ${columns} means missing`,
    missingUnknown: (columns: string) => `Words for missing values in ${columns}`,
    replace: (columns: string) => `Changed values in ${columns}`,
    setType: (columns: string, kind: string) => `${columns}: ${kind.toLowerCase()}`,
    filterKeep: "Keep only some rows",
    filterRemove: "Remove some rows",
    split: "A table of its own",
  },
  forms: {
    add: "Add a step",
    searchSteps: "Search the steps",
    names: {
      remove: "Remove columns",
      clean: "Clean text",
      replace: "Replace values",
      fill: "Fill empty cells from above",
      cut: "Split a column",
      join: "Join columns",
      copy: "Copy a column",
    },
    notes: {
      remove: "Leave out columns that nobody needs",
      clean: "Extra spaces, accents, capital letters",
      replace: "Change a value everywhere in a column",
      fill: "For names that stand only in the first row of a group",
      cut: "One column becomes several, such as first and last name",
      join: "Several columns become one",
      copy: "Keep the original and change the copy",
    },
    column: "Column",
    columns: "Columns",
    search: "Search the columns",
    copyOf: (name: string) => `${name} (copy)`,
    newName: "Name of the new column",
    spaces: "Remove extra spaces",
    accents: "Remove accents",
    case: "Capital letters",
    cases: {
      same: "Leave them as they are",
      lower: "all lower case",
      upper: "ALL UPPER CASE",
      words: "First Letter Of Each Word",
    },
    fillNote:
      "Each empty cell takes the last value above it in the same file. This also crosses the border of a group, so look at the result.",
    between: "Between the values",
    cutAt: "Split at",
    separators: {
      nothing: "nothing",
      space: "space",
      comma: "comma ,",
      semicolon: "semicolon ;",
      dash: "dash -",
      slash: "slash /",
      point: "point .",
      colon: "colon :",
      underscore: "underscore _",
      bar: "bar |",
      line: "new line",
    },
    rest: "When there are more parts than columns",
    rests: { start: "The last column takes the rest", end: "The first column takes the rest" },
    parts: "New columns",
    part: (place: number) => `Name of new column ${n(place)}`,
    addPart: "Another column",
    dropPart: (place: number) => `Leave out new column ${n(place)}`,
    pairs: "Values to replace",
    from: "Value",
    to: "New value",
    pair: {
      from: (place: number) => `Value ${n(place)}`,
      to: (place: number) => `New value ${n(place)}`,
    },
    toMissing: "missing",
    dropPair: (place: number) => `Leave out value ${n(place)}`,
    made: "New columns with their types",
    changes: "Cells that change",
    cells: (count: number) => some(count, "cell", "cells"),
    nothingChanges: "No cell changes.",
    onlyTouched: "Show only the rows that change",
    saved: (before: number, after: number) => `Rows to save: ${n(after)} instead of ${n(before)}`,
    breaks: (count: number): string =>
      count === 1 ? "Another step would not work any more:" : "Other steps would not work any more:",
    accept: "Add",
    change: "Change",
  },
  column: {
    name: "Name",
    type: "Type",
    fits: "fit the type",
    doesNotFit: "do not fit the type",
    missing: "missing",
    order: "Order of the date",
    mark: "Written as",
    scale: "Decimals",
    markExample: { point: "Point, as in 1,234.50", comma: "Comma, as in 1.234,50" },
    written: (formats: string) => `Written as: ${formats}`,
    firstYear: "First year of two digits",
    years: (first: number, last: number) => `Two digits mean ${String(first)} to ${String(last)}`,
    confirm: "Yes, this is right",
    check: "Check how this column is read.",
    misfits: "Values that do not fit the type",
    misfitChoices: {
      setAside: "Set the row aside, without saving it",
      empty: "Leave the value out",
      stop: "Stop, and ask me",
    },
    words: "Words for a missing value",
    wordsNote: "Write one and press Enter.",
    dropWord: (word: string) => `Remove ${word}`,
    noWord: "It is a value",
    isMissing: "It means missing",
    common: "Most common values",
    counted: (values: number, different: number | null) =>
      different === null
        ? some(values, "value", "values")
        : `${some(values, "value", "values")}, ${n(different)} different`,
    longest: (letters: number) => `The longest has ${some(letters, "letter", "letters")}`,
  },
  run: {
    title: (tables: number): string =>
      tables === 1 ? "Save this table in the database" : "Save these tables in the database",
    choosePlace: "Change where the database is saved",
    knownBy: "each row is known by",
    gets: "each row gets",
    getsWhy: ", to tell it apart from the others",
    changeKey: (table: string) => `Change what each row of ${table} is known by`,
    looking: "Looking for what makes each row different",
    number: "a new number",
    numberName: "number",
    save: "Save",
    questions: (count: number) => `${some(count, "question is", "questions are")} open.`,
    answer: "Answer",
    repeated: (count: number, table: string, columns: string) =>
      `${some(count, "row", "rows")} of ${table} ${count === 1 ? "has" : "have"} no ${columns}, or the same as another row.`,
    repeatedRows: (count: number, table: string) =>
      `${some(count, "row", "rows")} of ${table} cannot be told apart from another row.`,
    useNumber: "Give each row a number",
    file: (name: string) => `${name}:`,
    noTable: (name: string) => `The table is not in ${name} anymore.`,
    letters: (name: string, damaged: boolean) =>
      damaged
        ? `Some letters of ${name} are damaged, so names can be wrong.`
        : `${name} uses other letters than the last time, so names with accents can be wrong.`,
    unclear: (name: string) =>
      `${name} has more than one table that can be the one of this project. Read the file again to choose one.`,
    rowsOutside: (name: string, now: number, before: number) =>
      `${name} has ${rows(now)} outside its tables, and the last time it had ${n(before)}. They are not saved.`,
    moreTables: (name: string, now: number, before: number) =>
      `${name} has ${some(now, "table", "tables")}, and the last time it had ${n(before)}. The new ones are not saved.`,
    otherOrder: (name: string, column: string) =>
      `In ${name}, some dates of ${column} only make sense with the day and the month the other way round, so the rest can be wrong too.`,
    otherMark: (name: string, column: string) =>
      `In ${name}, some numbers of ${column} only make sense with the other decimal mark, so the rest can be wrong too.`,
    noColumns: (name: string, columns: string) => `These columns are not in ${name} anymore: ${columns}.`,
    fewRows: (name: string, now: number, before: number) =>
      `${name} has only ${rows(now)}. The last time it had ${n(before)}.`,
    misfits: (table: string, count: number) =>
      `${some(count, "row", "rows")} of ${table} ${count === 1 ? "has a value that does" : "have values that do"} not fit.`,
    otherDatabase: (name: string) =>
      `There is already a database called ${name}, and this project did not make it. Saving replaces everything in it.`,
    changedDatabase: (name: string) =>
      `Somebody changed ${name} after the last time. Saving replaces those changes.`,
    seeFile: "See the file",
    seeRows: "See the rows",
    saveFewer: "Save with fewer rows",
    readAsBefore: "Read it as before",
    withoutRows: "Save without those rows",
    withoutTables: "Save without the new ones",
    replace: "Replace it",
    otherPlace: "Choose another place",
    last: "Saved before",
    outcomes: {
      started: "In progress",
      saved: "Saved",
      needsDecision: "Not saved, it needed a decision",
      failed: "Not saved",
      cancelled: "Stopped",
    } satisfies Record<RunOutcome, string>,
    causes: {
      questions: "There were open questions.",
      file: "A file could not be read.",
      shape: "A file was different from the last time.",
      misfits: "Some values did not fit.",
      key: "Some rows could not be told apart.",
      destination: "The place had another database.",
      write: "The database could not be written.",
      step: "Some values of the steps were not on this computer.",
      program: "The app closed before the end, or something failed in it.",
    } satisfies Record<RunCause, string>,
    counts: {
      saved: (count: number) => `${n(count)} saved`,
      joined: (count: number) => `${n(count)} joined`,
      setAside: (count: number) => `${n(count)} set aside`,
      removed: (count: number) => `${n(count)} removed`,
    },
    of: (count: number) => `of ${rows(count)}`,
  },
  kinds,
  formats,

  evidence,
  asks,
  notices,
  problems: {
    request: "This version of the app does not know that action.",
    nothing_open: "The project is not open anymore. Open it again.",
    stale: "Something changed at the same moment. Look at it and try again.",
    not_there: "That is not in the project anymore.",
    damaged: "The file of this project is damaged. Your other files were not changed.",
    newer: "A newer version of the app made this project. Update the app to open it.",
    changed_outside: "Another program changed the recipe of this project. Open the project again.",
    in_use: "This project is open in another window.",
    disk_full: "The disk is full. Make space and try again.",
    folder: "The folder could not be used. Check that you can write in it.",
    does_not_fit: "This change does not fit the other steps, so nothing changed.",
    name_taken: "Another column has this name already.",
    needs_header: "First say which row has the names of the columns.",
    unclear_table: "More than one table of the file can be this one. Read the file again to choose one.",
    needs_values: "Some values of this project are not on this computer. Somebody has to enter them again.",
    bad_value: "A value has the wrong form.",
    too_many: "This is too much at once. Select fewer cells.",
    too_large: "The project would be too large to open again, so nothing changed.",
    storage: "The working data could not be read or written. Your files were not changed.",
    resources: "There was not enough memory or disk space. Your files were not changed.",
    stopped: "Stopped.",
    internal: "Something went wrong in the app. Your files were not changed.",
  },
  destinationProblems: {
    no_folder: "The folder of the database is not there. Choose another place.",
    not_a_database: "The place has a file that is not a database. Choose another name.",
    in_use: "Another program uses the database. Close it there and try again.",
    changed: "Another program changed the database during the work. Nothing was replaced. Try again.",
    denied: "The system does not allow to write there. Choose another place.",
    is_source: "This is one of the files that the project reads. Choose another name.",
    write: "The database could not be written. The old one did not change.",
  },
  fileProblems: {
    unreadable: "This file cannot be read as a table.",
    gone: "The file is not in its place anymore.",
    locked: "Another program uses the file. Close it there and try again.",
    changed: "The file changed while it was read. Try again.",
    no_table: "There is no table in this file.",
    broken: "The file is damaged. Try to export it again.",
    too_large: "The file is larger than the app can read.",
    password: "The file has a password. Save it without one and try again.",
    unsupported: "The app cannot read this kind of file. Save it as CSV or XLSX.",
  },
};

/** The shape of a catalog. */
export type Catalog = typeof en;
