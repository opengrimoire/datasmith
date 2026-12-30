import type {
  AreaDoubt,
  BlockView,
  ClassName,
  ColumnAsk,
  ColumnKind,
  ColumnNotice,
  ConnectionProblem,
  DateFormat,
  Encoding,
  Evidence,
  IdentifierName,
  Language,
  MethodName,
  ExcelLimit,
  HelperAgent,
  HelperForm,
  HelperProblem,
  HelperRefusal,
  HelperWay,
  OtherView,
  PeriodName,
  PipelineState,
  ReasonName,
  ReceiverName,
  RuleKind,
  RunCause,
  RunOutcome,
  SecretState,
  ServerProblem,
  ThingKind,
  WayName,
  WeekdayView,
  WhyOut,
} from "../api/generated/commands.ts";
import type { ScheduleKind } from "../project/schedule.ts";

const numbers = new Intl.NumberFormat("en-US");
const lists = new Intl.ListFormat("en-US", { type: "conjunction" });
const choices = new Intl.ListFormat("en-US", { type: "disjunction" });
const n = (value: number): string => numbers.format(value);
/** A number with its word. */
const some = (value: number, one: string, more: string): string => `${n(value)} ${value === 1 ? one : more}`;
/** One year, or the first and the last one. */
const years = ([first = 0, last = first]: readonly number[]): string =>
  first === last ? `in ${String(first)}` : `from ${String(first)} to ${String(last)}`;
const rows = (value: number): string => some(value, "row", "rows");
/** The first names of a list, and how many more there are. */
const list = (names: readonly string[], format = lists): string => {
  const shown = names.length > 4 ? names.slice(0, 3) : names;
  const more = names.length - shown.length;
  return format.format(more > 0 ? [...shown, `${n(more)} more`] : shown);
};

const PERIODS = {
  month: ["month", "month"],
  quarter: ["quarter", "quarter"],
  year: ["year", "year"],
  fiveYears: ["periods of 5 years", "period of 5 years"],
  tenYears: ["periods of 10 years", "period of 10 years"],
} satisfies Record<PeriodName, [now: string, old: string]>;

/** What a less exact column becomes, and what the person can no longer do with it. */
function priceOf(column: string, before: MethodName, after: MethodName): string {
  switch (after.type) {
    case "period": {
      const old = before.type === "period" ? PERIODS[before.to][1] : "day";
      return `${column}: ${PERIODS[after.to][0]} in place of ${old}. You can no longer compare by ${old}.`;
    }
    case "range": {
      const old = before.type === "range" ? `groups of ${before.size}` : "the exact number";
      return `${column}: groups of ${after.size} in place of ${old}. You can no longer tell apart two numbers of one group.`;
    }
    case "start": {
      const old = before.type === "start" ? `the first ${n(before.letters)}` : "the complete text";
      const now = after.letters === 1 ? "the first letter" : `the first ${n(after.letters)} letters`;
      return `${column}: ${now} in place of ${old}. You can no longer tell apart values with the same start.`;
    }
    case "common":
      return `${column}: only common values. You can no longer see the ones that few people have.`;
    case "remove":
      return `${column}: not in the copy. You can no longer use it.`;
    default:
      return column;
  }
}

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

/** What other people can make in a database. */
const things: Record<ThingKind, string> = {
  table: "table",
  view: "view",
  index: "index",
  trigger: "trigger",
  policy: "access rule",
  other: "object",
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
  yesNo: () => "The app reads the two words of this column as yes and no. Is this right?",
  identifier: () =>
    "This can be a number to calculate with, or a code. Choose the right type, then confirm it.",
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
    app: "Datasmith",
    cancel: "Cancel",
    close: "Close",
    minimize: "Minimize",
    maximize: "Maximize",
    restore: "Restore the size",
    leave: "Close Datasmith",
    back: "Back",
    more: "More",
    retry: "Try again",
    stop: "Stop",
    undo: "Undo",
    redo: "Redo",
    nothingFound: "Nothing found",
    list: (names: readonly string[]) => list(names),
    either: (names: readonly string[]) => list(names, choices),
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
    save: "Save",
    licenses: {
      title: "Licenses of the included packages",
      show: "Show the licenses",
      none: "This program was not installed from a package, so it has no file with the licenses.",
    },
    helper: {
      title: "Help from a language model",
      way: "How the app reaches it",
      ways: {
        off: "Off",
        paste: "Copy and paste",
        service: "A service with a key",
        local: "A server on this computer",
        program: "A program on this computer, with your account",
      } satisfies Record<HelperWay["type"], string>,
      agent: "Program",
      agents: {
        claude: "Claude Code, of Anthropic",
        codex: "Codex, of OpenAI",
        antigravity: "Antigravity, of Google",
        other: "Another agent (ACP)",
      } satisfies Record<HelperAgent, string>,
      command: "Where the program is",
      commandNote: (name: string) =>
        `Leave it empty, and the app looks for \u201c${name}\u201d in the usual folders.`,
      otherCommand: "Name or place of the program",
      arguments: "What starts it as an agent",
      argumentsNote: "The words after the name, with spaces between them. For example: acp",
      modelNote: "Leave it empty for the model that the program chooses.",
      signIn: (command: string) =>
        `The program uses the account that you have there, and the app has no key. To sign in, write \u201c${command}\u201d in a terminal.`,
      absent: (name: string) => `This computer has no program \u201c${name}\u201d in the usual folders.`,
      form: "Kind of service",
      forms: {
        anthropic: "Anthropic",
        openAi: "OpenAI, or a service with the same form",
      } satisfies Record<HelperForm, string>,
      address: "Address",
      model: "Model",
      key: "Key",
      keyKept: "This computer keeps a key for this address. Write another one to replace it.",
      forgetKey: "Forget the key",
      contacts: {
        off: "The app contacts only the database servers that you add.",
        paste:
          "The app contacts only the database servers that you add. You copy the text and paste it into a program of your choice.",
        sends: (host: string) =>
          `The app contacts only the database servers that you add, and ${host} when you press \u201cSend\u201d on a text that you can read first.`,
        program: (name: string) =>
          `The app contacts only the database servers that you add. When you press \u201cSend\u201d on a text that you can read first, it starts ${name}, and that program sends the text to its service.`,
      },
    },
  },
  helper: {
    open: "Ask a language model",
    words: "What should change in this table?",
    names: "Send the names of the columns",
    hidden: (names: number) =>
      `${some(names, "name looks", "names look")} like a value of the data, so the text has a number in its place.`,
    leftOut: (columns: number) =>
      `The text does not describe ${some(columns, "more column", "more columns")} of this table.`,
    text: "The text that leaves this computer",
    textNote:
      "It has no value of your data. The name of a column can say something private too, so read the text first.",
    pasteNote:
      "It has no value of your data. Copy it into a program of your choice, and paste the answer below.",
    programNote:
      "It has no value of your data. The name of a column can say something private too, so read the text first. The program adds instructions of its own to it.",
    reading: "The app is reading the table.",
    send: (host: string) => `Send to ${host}`,
    sending: "Waiting for the answer. It can take some minutes.",
    copy: "Copy the text",
    copied: "Copied",
    notCopied: "The text could not be copied. Select it and copy it yourself.",
    answer: "The answer",
    read: "Read the answer",
    notMeasured:
      "Nobody measured how often a model proposes the right steps. Each step opens as one of your own: look at its result before you accept it.",
    none: "The answer has no step.",
    proposed: (steps: number) =>
      `The answer has ${some(steps, "step", "steps")}. You see each one before anything changes.`,
    look: "Look at the first step",
    next: (kind: string, at: number, of: number) => `Proposed step ${n(at)} of ${n(of)}: ${kind}`,
    drop: "Drop the proposed steps",
    lost: "The next proposed step does not fit the table as it is now, for example because it needs a step that you did not accept. The proposed steps are gone.",
    refusals: {
      notJson: "The answer is not in the form that the text asks for. Nothing of it was used.",
      notSteps: "The answer is not a list of steps. Nothing of it was used.",
      tooMany: "The answer has too many steps. Ask for less in one request.",
      unknownStep: "The answer has something that is not a step of this app. Nothing of it was used.",
      notAllowed:
        "The answer has a formula, a rule, a pivot or columns from another table. A model cannot propose these here. Nothing of it was used.",
      badName: "The answer gives a column a name that cannot be used. Nothing of it was used.",
      badValue:
        "The answer has a value that is not in your words. A model never sees your data, so write the values that a step needs in your request.",
      doesNotFit: "A step of the answer does not fit this table. Nothing of it was used.",
    } satisfies Record<HelperRefusal, string>,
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
    database: "Database",
    protect: "Protect",
    run: "Run",
    questions: (count: number) => some(count, "open question", "open questions"),
    leaving: "The app is still saving",
    leavingStops: "If you leave now, the run stops and what was there before stays as it was.",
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
    chooseFolder: "Use a whole folder as one table",
    folder: "folder",
    /** The files of a folder, and what happens with each one. */
    inFolder: (used: number, all: number) => `${n(used)} of ${some(all, "file", "files")} of the folder`,
    states: {
      repeats: (name: string) => `Has the same content as ${name}`,
      already: (name: string) => `Is already in the project, in ${name}`,
      otherKind: "Is another kind of file than most of them",
      letters: "Its letters are written in another way than in the other files",
      noTable: "Does not have the columns of the other files",
      unclear: "Has more than one table with the columns of the other files",
      otherWay: (columns: string) => `Its values are written in another way: ${columns}`,
    },
    lacks: (columns: string) => `Does not have ${columns}`,
    more: (columns: string) => `Only this file has ${columns}, so that is not read`,
    moreTables: (count: number) => `${some(count, "other table that is", "other tables that are")} not read`,
    moreRows: (count: number) => `${rows(count)} outside its tables`,
    columnsWaiting: (name: string, columns: string, count: number): string =>
      count === 1
        ? `${name} has a new column that no table has: ${columns}.`
        : `${name} has new columns that no table has: ${columns}.`,
    addColumns: (count: number): string => (count === 1 ? "Add it" : "Add them"),
    neverRead: (count: number): string => (count === 1 ? "Never read it" : "Never read them"),
    notRead: "Not read",
    read: "Read",
    readColumn: (column: string) => `Read ${column}`,
    leftOut: "Left out",
    rowsOfFile: (count: number) => rows(count),
    otherFiles: (count: number) =>
      `${some(count, "file is", "files are")} of a kind that the app does not read.`,
    unnamed: (count: number) =>
      `${some(count, "file has a name", "files have names")} that the app cannot read. Change ${count === 1 ? "it" : "them"} to add ${count === 1 ? "that file" : "those files"}.`,
    withName: "Add a column with the name of the file",
    nameOfFile: "File",
    dataOfFiles: (count: number, files: number) =>
      `${some(count, "data row", "data rows")} in ${some(files, "file", "files")}`,
    shownFile: (name: string) => `This is ${name}. The other files are read in the same way.`,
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
    lettersIn: "letters of",
    letters: "Letters",
    book: "spreadsheet",
    database: "database",
    json: "JSON",
    /** The names of the columns that the app makes for the lists of a file. */
    made: { id: "id", place: "place", value: "value" },
    rowsOfData: (count: number) => `${some(count, "row", "rows")} of data`,
    unread: "Not read:",
    columnOf: (column: string, table: string) => `${column} in ${table}`,
    unreadWhy: {
      view: (names: string) => `${names}: only a view of other tables`,
      virtual: (names: string) => `${names}: another program makes its rows`,
      empty: (names: string) => `${names}: without rows`,
      content: (names: string) => `${names}: pictures, files, damaged letters or very long values`,
      unreadable: (names: string) => `${names}: damaged`,
      lists: (names: string) => `${names}: lists inside other lists`,
      denied: (names: string) => `${names}: this user has no right to read it`,
      hidden: (names: string) => `${names}: the server hides some rows from this user`,
    } satisfies Record<WhyOut, (names: string) => string>,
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
    server: "Tables of a Postgres server",
    useServer: "Use a Postgres server",
    changeServer: "Change the server",
    lostFolder: "This computer does not know where the folder is.",
    chooseFolderPlace: "Choose the folder",
    readAgain: "Change how it is read",
    startsIn: (place: number) => `The table starts in row ${n(place)}`,
  },
  encodings: {
    utf8: "all languages (UTF-8)",
    utf16Le: "all languages (UTF-16)",
    utf16Be: "all languages (UTF-16 BE)",
    windows1252: "Western Europe and America (Windows-1252)",
    windows1250: "Central Europe (Windows-1250)",
    dos850: "old programs (DOS 850)",
    macintosh: "old Mac computers (Macintosh)",
  } satisfies Record<Encoding, string>,
  clean: {
    noTables: "Add a table in Files first.",
    rename: "Change the name of the table",
    allRows: "All rows",
    empty: "There are no rows here.",
    noRows: "The table has no rows.",
    sameKey: "Rows that cannot be told apart",
    of: (name: string, kind: "fits" | "doesNotFit" | "missing") =>
      ({
        fits: `Values of ${name} that fit`,
        doesNotFit: `Values of ${name} that do not fit`,
        missing: `Missing values of ${name}`,
      })[kind],
    until: (step: string) => `The table after: ${step}`,
    copy: "Copy",
    copyWithNames: "Copy with the names of the columns",
    edit: "Change this value",
    openColumn: "Open the column",
    removeColumn: "Remove the column",
    keepValue: "Keep only the rows with this value",
    removeValue: "Remove the rows with this value",
    keepMissing: "Keep only the rows where it is missing",
    removeMissing: "Remove the rows where it is missing",
  },
  table: {
    question: "This column has an open question",
    place: (file: string, line: number) => `${file}, row ${n(line)}`,
    fits: (count: number) => some(count, "fits", "fit"),
    doesNotFit: (count: number) => some(count, "does not fit", "do not fit"),
    missing: (count: number) => `${n(count)} missing`,
    goes: { removed: "This step removes it", setAside: "This step sets it aside" },
  },
  tests: {
    oneOf: "is",
    notOneOf: "is not",
    contains: "contains",
    atLeast: "is at least",
    atMost: "is at most",
    empty: "is missing",
    notEmpty: "has a value",
    /** The same for days. */
    from: "is on or after",
    until: "is on or before",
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
    noPartner: (columns: string, table: string) => `${columns} is not in ${table}`,
    added: "Added for other tables",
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
    formula: (name: string) => `Calculate ${name}`,
    join: (columns: string, name: string) => `${name} has ${columns} together`,
    cut: (column: string, names: string) => `${column} in parts: ${names}`,
    fill: (columns: string) => `Empty cells of ${columns} take the value above`,
    broken: {
      noColumn: "It does nothing, because a column that it needs is not there any more.",
      type: "It does nothing, because a column that it needs has another type now.",
      nothingLeft: "It does nothing, because no column would stay.",
      sameName: "It does nothing, because another column has the same name.",
      filled: "It does nothing, because this column already takes values from above.",
      noValues: "It does nothing, because its values are not on this computer.",
      value: "It does nothing, because one of its values is not of the type of the column any more.",
      other: "It does nothing after the changes before it.",
    },
    missing: (columns: string, words: string) => `${words} in ${columns} means missing`,
    missingUnknown: (columns: string) => `Words for missing values in ${columns}`,
    replace: (columns: string) => `Changed values in ${columns}`,
    setType: (columns: string, kind: string) => `${columns}: ${kind.toLowerCase()}`,
    filter: (keep: boolean, conditions: string) => `${keep ? "Keep" : "Remove"} the rows where ${conditions}`,
    filterKeep: "Keep only some rows",
    filterRemove: "Remove some rows",
    sameRows: "Equal rows only once",
    duplicates: {
      first: (columns: string) => `One row for each ${columns}, the first`,
      last: (columns: string) => `One row for each ${columns}, the last`,
      largest: (columns: string, by: string) => `One row for each ${columns}, with the largest ${by}`,
      smallest: (columns: string, by: string) => `One row for each ${columns}, with the smallest ${by}`,
      latest: (columns: string, by: string) => `One row for each ${columns}, with the latest ${by}`,
      earliest: (columns: string, by: string) => `One row for each ${columns}, with the earliest ${by}`,
    },
    lookup: (columns: string, from: string) => `${columns} from ${from}`,
    unpivot: (count: number, label: string, value: string) =>
      `${some(count, "column", "columns")} into rows, in ${label} and ${value}`,
    pivot: (label: string, value: string) => `${label} to columns, with ${value}`,
    group: (columns: string, figures: string) => `One row for each ${columns}, with ${figures}`,
    newRows: "New rows",
    change: "Change the step",
    ties: "Unclear which one stays",
    noKey: "Without a key for the other table",
    split: "A table of its own",
  },
  unite: {
    which: "Table",
    what: (other: string, into: string) =>
      `The rows of ${other} go below the rows of ${into}, and ${other} disappears.`,
    newColumns: (other: string, names: string) =>
      `Only ${other} has: ${names}. The columns come at the end of the table.`,
    goneColumns: (into: string, names: string) =>
      `Only ${into} has: ${names}. The new rows have no value there.`,
    otherWays: (names: string) => `Perhaps written in another way in the two tables: ${names}.`,
    lost: (other: string, count: number) =>
      count === 1 ? `This step of ${other} disappears:` : `These steps of ${other} disappear:`,
    accept: "Add the rows",
    none: "No other table has enough of these columns.",
    waits: "The files are still being read.",
  },
  lookup: {
    table: "Table to look in",
    pairs: "How a row finds its partner",
    own: "Find the value of",
    ownAt: (place: number) => `Find the value of column ${n(place)}`,
    there: (table: string) => `In this column of ${table}`,
    thereAt: (table: string, place: number) => `In column ${n(place)} of ${table}`,
    addPair: "Another column must fit too",
    dropPair: (place: number) => `Leave out column ${n(place)}`,
    take: "Columns to bring",
    allFound: (table: string) => `Each row finds its partner in ${table}.`,
    withoutPartner: (count: number, table: string) =>
      `${rows(count)} ${count === 1 ? "finds" : "find"} no partner in ${table}. The new columns stay empty there.`,
    withoutValue: (count: number) => `${rows(count)} ${count === 1 ? "has" : "have"} no value to find.`,
    onlyAlone: "Show only the rows without a partner",
    alone: (count: number) => `${rows(count)} without a partner`,
    aloneIn: (step: string) => `${step}, rows without a partner`,
    repeated: (table: string, count: number) =>
      `${table} has ${rows(count)} with a value that must be there only once, so it is not clear which row counts.`,
    chooseOne: "Choose the row that stays",
  },
  rules: {
    what: "What must be true",
    kinds: {
      notEmpty: "It has a value",
      unique: "It is not repeated",
      range: "It is between two limits",
      list: "It is in a list",
      like: "It is written like an example",
      email: "It is an email address",
      exists: "It is in another table",
    } satisfies Record<RuleKind, string>,
    together: "Only rows with the same value in all of these columns are repeated.",
    least: "At least",
    most: "At most",
    values: "Good values",
    takeValues: (count: number) => `Add ${some(count, "value", "values")} of the column`,
    takeOthers: (count: number) => `Add ${some(count, "other value", "other values")} of the column`,
    tooMany: (count: number) =>
      `This column has more than ${n(count)} different values. For a list this long, use another table.`,
    shapes: "Good examples",
    moreShapes: "Only the most common ways to write are here.",
    example: "Another example",
    exampleNote: "The letters and digits can be others: Ab-12 also allows Xy-90.",
    otherwise: "When it is not true",
    fails: (count: number) => `${rows(count)} ${count === 1 ? "does" : "do"} not pass.`,
    allPass: "Every row passes.",
    onlyFailing: "Show only the rows that do not pass",
    stopped: (table: string, count: number, rule: string) =>
      `${rows(count)} of ${table} ${count === 1 ? "does" : "do"} not pass this rule: ${rule}.`,
    texts: {
      notEmpty: (column: string) => `Each ${column} has a value`,
      unique: (columns: string) => `Each ${columns} is there only once`,
      range: (column: string, least: string | null, most: string | null) => {
        if (least !== null && most !== null) return `Each ${column} is between ${least} and ${most}`;
        if (least !== null) return `Each ${column} is at least ${least}`;
        return most === null ? `Each ${column} is between its limits` : `Each ${column} is at most ${most}`;
      },
      list: (column: string) => `Each ${column} is in its list`,
      values: (column: string, values: string) => `Each ${column} is ${values}`,
      like: (column: string) => `Each ${column} is written like its examples`,
      email: (column: string) => `Each ${column} is an email address`,
      exists: (column: string, table: string) => `Each ${column} is in ${table}`,
    },
  },
  suggestions: {
    label: "Suggestions",
    refuse: (text: string) => `Do not suggest: ${text}`,
    spaces: (cells: number) => `${some(cells, "cell has", "cells have")} extra spaces`,
    emptyOne: (column: string) => `${column} is always empty`,
    empty: (count: number) => `${n(count)} columns are always empty`,
    periods: (count: number) => `${n(count)} columns are months or dates that could be rows`,
    fill: (columns: string, cells: number) =>
      `${some(cells, "empty cell", "empty cells")} in ${columns} could take the value above`,
    spellings: (count: number, column: string) =>
      `${some(count, "name", "names")} in ${column} with more than one spelling`,
    copies: (count: number) =>
      `${some(count, "row is an exact copy", "rows are exact copies")} of another one`,
    repeated: (count: number, columns: string) =>
      `${some(count, "row repeats", "rows repeat")} the ${columns} of another one`,
  },
  spellings: {
    groups: "Groups of spellings",
    none: "No values of this column look like the same thing.",
    joinSure: (count: number) => `Join the ${n(count)} groups with the same letters`,
    use: (value: string) => `Write all of them as ${value}`,
    more: "There are more groups. They appear after you join these.",
    leftOut: "This column has too many different values. The least common ones were not compared.",
  },
  unpivot: {
    /** The first names of the new columns. */
    start: { month: "Month", label: "Column", value: "Value" },
    columns: "Columns that become rows",
    label: "New column for their names",
    value: "New column for their values",
    leaveOut: "Leave out cells without a value",
    gone: (count: number) =>
      `${rows(count)} ${count === 1 ? "disappears, because it has" : "disappear, because they have"} no value in these columns.`,
  },
  pivot: {
    label: "Column whose values become columns",
    value: "Column that fills them",
    made: "New columns",
    nameOf: (value: string) => `Name of the column for ${value}`,
    several: "When several rows fill the same cell",
    ask: "Ask me",
    shared: (count: number) =>
      `${rows(count)} would fill the same cells of the new columns, and each cell has one value. Choose what counts.`,
    tooMany: (count: number) =>
      `This column has more than ${n(count)} different values. That is too many for new columns.`,
    noValues: "This column has no values.",
  },
  group: {
    /** The first names of the new columns. */
    start: {
      rows: "Rows",
      count: (column: string) => `Count of ${column}`,
      sum: (column: string) => `Sum of ${column}`,
      average: (column: string) => `Average of ${column}`,
      smallest: (column: string) => `Smallest ${column}`,
      largest: (column: string) => `Largest ${column}`,
      earliest: (column: string) => `Earliest ${column}`,
      latest: (column: string) => `Latest ${column}`,
      first: (column: string) => `First ${column}`,
      last: (column: string) => `Last ${column}`,
    },
    columns: "One row for each",
    figures: "Results",
    what: "With these results",
    whatAt: (place: number) => `Result ${n(place)}`,
    ofAt: (place: number) => `Column of result ${n(place)}`,
    nameAt: (place: number) => `Name of result ${n(place)}`,
    allRows: "All rows",
    summaries: {
      count: "Count",
      sum: "Sum",
      average: "Average",
      smallest: "Smallest",
      largest: "Largest",
      first: "First value",
      last: "Last value",
    },
    days: { smallest: "Earliest", largest: "Latest" },
    add: "Another result",
    drop: (place: number) => `Leave out result ${n(place)}`,
    partial: (count: number) =>
      `${rows(count)} ${count === 1 ? "is" : "are"} set aside, so the results are without ${count === 1 ? "it" : "them"}.`,
    without: (count: number) => `Without ${rows(count)} that ${count === 1 ? "is" : "are"} set aside`,
  },
  formula: {
    /** The first name of the new column. */
    start: "Result",
    label: "Formula",
    placeholder: "[Price] * [Pieces]",
    pieces: "Columns and functions",
    signs: "Also + - * / and = < > to compare. The sign & puts texts together.",
    aside: (count: number) =>
      `${rows(count)} ${count === 1 ? "is" : "are"} set aside, because the formula has no result there, as when it divides by zero.`,
    onlyAside: "Show only these rows",
    wrong: "The formula has a mistake.",
    faults: {
      empty: "The formula is empty.",
      sign: (part: string) => `A formula cannot use ${part}. Texts stand between quotes, such as "north".`,
      unfinished: "A quote or a square bracket is not closed yet.",
      missing: "Something is missing here: a column, a value or a function.",
      open: "This bracket is not closed yet.",
      unexpected: (part: string) => `${part} does not fit here. A sign or a comma can be missing before it.`,
      comma: "Write decimals with a point, such as 2.5. A comma only separates the parts of a function.",
      unknownFunction: (part: string) => `There is no function ${part}.`,
      unknownColumn: (part: string) => `There is no column ${part}. A text stands between quotes.`,
      unclear: (part: string) => `Several columns can be ${part}. Write the name exactly as in the table.`,
      parts: (least: number, most: number) => {
        if (least === most) return `This function needs ${some(least, "part", "parts")}.`;
        return `This function needs ${n(least)} to ${some(most, "part", "parts")}.`;
      },
      kind: (wanted: string, has: string) => `This must be ${wanted}, but its type is \u201c${has}\u201d.`,
      noValue: (wanted: string) => `This must be ${wanted}, but it is always missing.`,
      digits: "This number has too many digits.",
      tooLarge: "This formula is too long. Calculate a part of it in another step first.",
    },
    needs: {
      number: "a number",
      whole: "a whole number",
      text: "a text",
      day: "a date",
      truth: "a comparison, or something else that is true or not",
      order: "a number, a date or a time",
      written: "a value, and not a comparison",
      same: (kind: string) => `of the type \u201c${kind}\u201d like the other parts`,
    },
    /** What stands between the brackets of each function, and what it gives. */
    functions: {
      if: { of: "condition, value, other value", note: "One value when it is true, another one when not" },
      and: { of: "condition, condition", note: "True when all are true" },
      or: { of: "condition, condition", note: "True when at least one is true" },
      not: { of: "condition", note: "True when it is not true" },
      isBlank: { of: "column", note: "True when the value is missing" },
      ifBlank: { of: "column, value", note: "The first one that is not missing" },
      round: { of: "number, decimals", note: "The nearest number. A half goes away from zero" },
      abs: { of: "number", note: "The number without its minus" },
      mod: { of: "number, divisor", note: "What stays after a division" },
      sum: { of: "number, number", note: "The sum of these columns in the same row" },
      average: { of: "number, number", note: "The average of these columns in the same row" },
      min: { of: "value, value", note: "The smallest or earliest in the same row" },
      max: { of: "value, value", note: "The largest or latest in the same row" },
      left: { of: "text, letters", note: "The first letters" },
      right: { of: "text, letters", note: "The last letters" },
      middle: { of: "text, start, letters", note: "Some letters from a place on. The first place is 1" },
      length: { of: "text", note: "How many letters it has" },
      upper: { of: "text", note: "ALL UPPER CASE" },
      lower: { of: "text", note: "all lower case" },
      proper: { of: "text", note: "First Letter Of Each Word" },
      trim: { of: "text", note: "Without extra spaces" },
      substitute: { of: "text, old, new", note: "Another text in place of a part" },
      contains: { of: "text, part", note: "True when the part is in it. Accents and capitals do not matter" },
      year: { of: "date", note: "The year as a number" },
      month: { of: "date", note: "The month, from 1 to 12" },
      day: { of: "date", note: "The day of the month" },
      weekday: { of: "date", note: "The day of the week. Sunday is 1" },
      date: { of: "year, month, day", note: "A date from three numbers, or the date without its time" },
    },
  },
  forms: {
    add: "Add a step",
    searchSteps: "Search the steps",
    names: {
      filter: "Keep or remove rows",
      duplicates: "Remove duplicate rows",
      lookup: "Bring columns from another table",
      unpivot: "Turn columns into rows",
      pivot: "Turn rows into columns",
      group: "Summarize rows in groups",
      formula: "Calculate a column",
      rule: "Check the values",
      remove: "Remove columns",
      clean: "Clean text",
      spellings: "Join similar spellings",
      replace: "Replace values",
      fill: "Fill empty cells from above",
      cut: "Split a column",
      join: "Join columns",
      copy: "Copy a column",
      unite: "Add the rows of another table",
    },
    notes: {
      filter: "Only the rows that fit a condition, a filter",
      duplicates: "Rows that are there twice, or only the latest of each customer",
      lookup: "Each order finds its customer, as with VLOOKUP",
      unpivot: "A table with one column for each month gets one row for each month",
      pivot: "A table with one row for each month gets one column for each month",
      group: "Totals and averages for each customer or month",
      formula: "A formula with other columns, such as price by pieces, or with IF",
      rule: "A code is never repeated, an amount has limits, a city is in a list",
      remove: "Leave out columns that nobody needs",
      clean: "Extra spaces, accents, capital letters",
      spellings: "Names and places that are written in several ways",
      replace: "Change a value everywhere in a column",
      fill: "For names that stand only in the first row of a group",
      cut: "One column becomes several, such as first and last name",
      join: "Several columns become one",
      copy: "Keep the original and change the copy",
      unite: "Two tables with the same columns become one, a union",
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
    rows: "Rows",
    keeps: { keep: "Keep the rows where", remove: "Remove the rows where" },
    allOrAny: "How many conditions",
    all: "all of this is true",
    any: "one of this is true",
    condition: (place: number) => `Condition ${n(place)}`,
    test: "Condition",
    addCondition: "Another condition",
    dropCondition: (place: number) => `Leave out condition ${n(place)}`,
    value: (place: number) => `Value ${n(place)}`,
    writeLike: (example: string) => `Write it as ${example}`,
    or: "or",
    goes: (count: number) => `${rows(count)} ${count === 1 ? "leaves" : "leave"} the table.`,
    nothingGoes: "No row leaves the table.",
    onlyGoing: "Show only the rows that go",
    ties: (count: number) =>
      `${rows(count)} ${count === 1 ? "is" : "are"} set aside, because it is not clear which one stays.`,
    same: "Rows are duplicates when",
    sames: { all: "every column is the same", some: "these columns are the same" },
    sameNote: "A row where one of these columns is missing is never a duplicate.",
    stays: "The row that stays",
    keepsOne: {
      first: "The first one",
      last: "The last one",
      largest: "The largest or latest",
      smallest: "The smallest or earliest",
    },
    by: "By this column",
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
    becomes: (before: number, after: number) => `The table has ${rows(after)} instead of ${n(before)}.`,
    saved: (before: number, after: number) => `Rows to save: ${n(after)} instead of ${n(before)}`,
    breaks: (count: number): string =>
      count === 1 ? "Another step would not work any more:" : "Other steps would not work any more:",
    accept: "Add",
    change: "Change",
  },
  column: {
    name: "Name",
    type: "Type",
    fits: "fit",
    doesNotFit: "do not fit",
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
    words: "Words that mean empty",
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
  database: {
    proposals: "Proposed changes",
    tables: "Tables",
    looking: "Looking for what belongs together",
    acceptAll: (count: number, all: number): string =>
      count === all ? `Accept all ${n(count)}` : `Accept the ${n(count)} that fit completely`,
    accept: "Accept",
    refuse: "Keep as it is",
    spaces: (table: string, count: number) =>
      `In ${table}, ${some(count, "cell has", "cells have")} extra spaces. A code with a space is not the same as the code without it.`,
    cleanSpaces: "Remove the spaces",
    same: (table: string, into: string) =>
      `${table} and ${into} have the same columns. Their rows can be in one table, ${into}.`,
    split: (count: number, columns: string, table: string, key: string, name: string) =>
      `In ${table}, ${columns} ${count === 1 ? "is" : "are"} the same each time that ${key} is the same. ${count === 1 ? "It" : "They"} can go to a table of their own, ${name}.`,
    fewer: (things: number, all: number, name: string) =>
      `${name} would have ${rows(things)}, and now ${rows(all)} repeat that information.`,
    conflicts: (count: number, key: string) =>
      `${rows(count)} ${count === 1 ? "says" : "say"} something else than other rows with the same ${key}. The app asks which one is right.`,
    filled: (count: number, key: string) =>
      `${rows(count)} ${count === 1 ? "has" : "have"} an empty cell where other rows with the same ${key} have a value.`,
    withoutKey: (count: number, key: string) =>
      `${rows(count)} ${count === 1 ? "has" : "have"} no ${key}, so ${count === 1 ? "it" : "they"} would be set aside.`,
    relation: (table: string, to: string, columns: string) =>
      `Each row of ${table} belongs to one row of ${to}, through ${columns}.`,
    allFound: (different: number, to: string): string =>
      different === 1 ? `Its only value is in ${to}.` : `All ${n(different)} different values are in ${to}.`,
    someFound: (different: number, missing: number, count: number, to: string) =>
      `${n(different - missing)} of ${n(different)} different values are in ${to}. ${n(missing)} ${missing === 1 ? "is" : "are"} not, in ${rows(count)}.`,
    becomesText: (column: string, table: string) =>
      `${column} of ${table} would be a text, as in the other table.`,
    isKey: "Each row is known by it",
    newNumber: "New number",
    refersTo: (table: string) => `→ ${table}`,
    allColumns: (count: number) => `Show all ${n(count)} columns`,
    details: (table: string) => `Change ${table}`,
    name: "Name",
    meaning: "What it means",
    meaningNote: "It goes in the page that explains the saved tables.",
    knownBy: "Each row is known by",
    changeKey: "Choose other columns",
    useColumns: "Use these columns",
    fixedKey: (table: string) => `Its rows come from ${table}, and this is what tells them apart there.`,
    connect: "Connect with another table",
    connectWith: "Table to connect with",
    keyThere: (table: string) => `Each row of ${table} is known by`,
    sameHere: (table: string) => `${table} says it in`,
    connectNow: "Connect",
    own: "Move columns to a new table",
    ownName: "Name of the new table",
    ownKey: "Each row there is known by",
    ownColumns: (key: string) => `Columns that depend only on ${key}`,
    ownNow: "Move",
    relations: "How the tables belong together",
    without: (table: string) => `When a row has a value that is not in ${table}:`,
    ask: "Ask me",
    alone: (count: number) => `${rows(count)} ${count === 1 ? "has" : "have"} such a value now.`,
    broken: "It does nothing, because one of its columns or the key of the other table changed.",
    remove: "Remove",
    removeRelation: (table: string, to: string) => `Remove the connection of ${table} with ${to}`,
    where: "Where it will be saved",
    kind: "Save as:",
    kinds: {
      sqlite: { label: "SQLite database", note: "One file for apps and developers." },
      postgres: { label: "Postgres database", note: "Tables in a server that many people can use." },
      excel: { label: "Excel workbook", note: "A sheet for each table." },
      csv: { label: "CSV files", note: "A folder with a text file for each table." },
      parquet: { label: "Parquet files", note: "A folder with a file for each table, for data tools." },
    },
    server: {
      none: "a Postgres server",
      choose: "Choose the server",
      about: (schema: string, user: string) => `Schema ${schema}, user ${user}`,
      host: "Server",
      port: "Port",
      badPort: "A number from 1 to 65535.",
      database: "Database",
      schema: "Schema",
      schemaNote: "It is made if it is missing.",
      user: "User",
      password: "Password",
      passwordNote:
        "It is kept in a file of this computer that only your user can open. It is not encrypted.",
      passwordKept: "Empty keeps the saved one.",
      protection: "Protection of the connection:",
      protections: {
        checked: {
          label: "Encrypted, and the server is checked",
          note: "Nobody between both computers can read or change the data.",
        },
        unchecked: {
          label: "Encrypted only",
          note: "Another computer can pretend to be the server.",
        },
        off: { label: "None", note: "Only for a server on this computer." },
      },
      authority: "File with the certificate of the authority",
      connect: "Connect",
      connecting: "Connecting",
    },
    how: "When the database is already there:",
    ways: {
      replace: { label: "Replace its tables", note: "They only have what the files have now." },
      add: { label: "Add the new rows", note: "What the database has does not change." },
      update: {
        label: "Add the new rows and update the others",
        note: "Rows that are not in the files stay.",
      },
    },
    onlyNew: (table: string) =>
      `No columns say which row of ${table} is which, so new rows are added and the others are not updated.`,
    otherValues: (table: string) => `When a row of ${table} has other values in the files:`,
    blankValues: (table: string) =>
      `When a cell of ${table} is empty in the files and the database has a value:`,
  },
  protect: {
    firstTitle: "Make a copy that you can share",
    first:
      "The copy leaves out or changes what says who a person is. The app then measures what somebody could still find out.",
    name: "Name of the copy",
    receives: "Who receives it?",
    receivers: {
      team: { label: "My team", note: "They already work with these people." },
      organization: { label: "Another organization", note: "They can know some of the people." },
      everybody: { label: "Everybody", note: "Anybody can combine it with other information, for ever." },
    } satisfies Record<ReceiverName, { label: string; note: string }>,
    add: "New copy",
    make: "Make the copy",

    rename: "Change the name of the copy",
    drop: "Remove from the project",
    dropTitle: (name: string) => `Remove ${name} from the project?`,
    dropNote: "The files that it already made stay where they are.",
    looking: "Looking at what the columns say about people",
    measuring: "Measuring again",
    about: "Each row is about:",
    whoColumn: (column: string) => `the person that ${column} names`,
    whoThrough: (table: string) => `the person of its row in ${table}`,
    whoNobody: "no person",
    whoOpen: "Choose",
    whoAsk: "No column shows a person here. Choose who the rows are about, or “no person”.",
    whoFirst: (tables: string) =>
      `Say first who the rows of ${tables} are about. That changes what the columns mean.`,
    column: "Column",
    is: "What it is",
    happens: "In the copy",
    before: "Original",
    after: "Copy",
    notThere: "not in the copy",
    waiting: (count: number) =>
      `${some(count, "column waits", "columns wait")} for you. A column stays out of the copy until you confirm it.`,
    confirm: (count: number): string => (count === 1 ? "Confirm the proposal" : `Confirm all ${n(count)}`),
    confirmOne: "Confirm",
    classes: {
      identifies: "Another identifier",
      describes: "Describes the person",
      sensitive: "Sensitive",
      freeText: "Free text",
      other: "Not about a person",
    } satisfies Record<ClassName, string>,
    identifiers: {
      curp: "CURP",
      rfc: "RFC",
      nss: "Social security number",
      clabe: "CLABE",
      iban: "IBAN",
      card: "Card number",
      email: "Email address",
      phone: "Phone number",
      ip: "Internet address",
      coordinates: "Coordinates",
      name: "Full name",
      firstName: "First name",
      surname: "Surname",
      company: "Name of a company",
      address: "Street address",
      code: "Code of a person",
    } satisfies Record<IdentifierName, string>,
    reasons: {
      shape: (it) => `${n(it.percent)}% of the values look like this.`,
      name: () => "The name of the column says it.",
      key: () => "It tells the rows apart.",
      file: () => "It has the names of your files, and they can tell a month or a place.",
      allDifferent: () => "Nearly every value is different.",
      inside: () => "Some texts have a phone, an email or another identifier inside.",
      long: () => "The texts are long, and can say anything.",
      when: () => "It says when something happened.",
      onePerPerson: () => "Each person has only one value.",
      nothing: () => "Nothing shows that it is about a person.",
    } satisfies Texts<ReasonName>,
    ways: {
      keep: "Stays as it is",
      remove: "Not in the copy",
      token: "Secret code",
      invented: "Invented value",
      period: "Less exact date",
      range: "Group of numbers",
      start: "First letters",
      common: "Only common values",
      moveDates: "Moved dates",
      changeAmounts: "Changed amounts",
      exchange: "Exchanged in small groups",
    } satisfies Record<WayName, string>,
    wayNotes: {
      keep: "Everybody who gets the copy sees the original value.",
      remove: "Nothing of this column leaves.",
      token: "The same value has the same code, so tables still fit together.",
      invented: "It looks real, but it is made up. Two people can get the same one.",
      period: "The first day of the month, the year or a longer time.",
      range: "The lowest number of its group.",
      start: "The rest of the text goes away.",
      common: "A value that few people have becomes empty.",
      moveDates: "Each person has another number of days, so the time between two dates stays.",
      changeAmounts: "Each person has another factor, so their amounts still fit together.",
      exchange: "People who look alike get the value of each other.",
    } satisfies Record<WayName, string>,
    period: "Exact to",
    periods: {
      month: "Month",
      quarter: "Quarter",
      year: "Year",
      fiveYears: "5 years",
      tenYears: "10 years",
    } satisfies Record<PeriodName, string>,
    size: "Size of a group",
    least: "Lowest",
    most: "Highest",
    noLimit: "Empty for no limit.",
    letters: "Letters that stay",
    calculated: "Calculated from other columns:",
    link: (result: string, parts: readonly string[], product: boolean) =>
      `${result} = ${parts.join(product ? " \u00d7 " : " + ")}`,
    linkRows: (right: number, of: number) => `in ${n(right)} of ${rows(of)}`,
    remains: "What remains",
    /** The only place that has the word, to say why nothing else does. */
    limits:
      "The app never calls a copy anonymous. These numbers are about this file alone. They do not know what the person who receives it already knows, or which other files they have.",
    alone: (alone: number, people: number, columns: string) =>
      alone === 0
        ? `Nobody is alone with their ${columns}.`
        : `${n(alone)} of ${some(people, "person", "people")} ${alone === 1 ? "is" : "are"} the only one with their ${columns}. Somebody who knows that can find their rows.`,
    few: (few: number, group: number) =>
      few === 0
        ? `Every group has at least ${n(group)} people.`
        : `${some(few, "person is", "people are")} in a group of fewer than ${n(group)}.`,
    noDescriptions: "No column of the copy describes a person.",
    nothingYet: "Nothing is measured yet, because the copy waits for your answers above.",
    secret: (count: number, columns: string) =>
      count === 0
        ? `Nobody's group gives away their ${columns}.`
        : `${some(count, "person is", "people are")} in a group where everybody has the same ${columns}. Knowing the group is enough to know it.`,
    found: ([one, two, three]: readonly [number, number, number], tried: number, columns: string) =>
      `Somebody who knows one event of a person (${columns}) finds ${n(one)} of ${some(tried, "person", "people")}. With two events, ${n(two)}. With three, ${n(three)}.`,
    matched: (count: number, people: number) =>
      count === 0
        ? "Somebody who has the original finds nobody by comparing both files."
        : `Somebody who has the original finds ${n(count)} of ${some(people, "person", "people")} by comparing both files.`,
    leftOut: (people: number, count: number) =>
      `${some(people, "person", "people")} with ${rows(count)} ${people === 1 ? "is" : "are"} not in the copy, because their group is too small.`,
    worse:
      "More people can be found, or more people are left out, than in the copy that you accepted. Saving accepts the new numbers.",
    see: "See",
    improve: "Improve",
    searching: "Looking for the smallest loss",
    better: (group: number) => `To have at least ${n(group)} people in every group:`,
    nearly: (people: number) => `Or lose less, and leave ${some(people, "person", "people")} out:`,
    use: "Use this",
    lost: (percent: number) => `These columns lose about ${n(percent)}% of their detail.`,
    heavy: "That is a lot. A copy without one of these columns can be more useful.",
    noBetter: (group: number) =>
      `No change of these columns gives every group ${n(group)} people. Remove one of them, or choose smaller groups.`,
    already: "Every group already has enough people.",
    incomplete: "There were too many ways to try all of them, so a smaller loss can exist.",
    tooMany: "People are too different for this search. Make one of the columns less exact first.",
    /** What a change does, and what the person can no longer do with the data. */
    change: priceOf,
    blocks: {
      noPerson: (it) => `Say who the rows of ${it.name} are about.`,
      noColumns: () => "The copy has no column yet.",
      leftover: (it) =>
        `${it.column.name} of ${it.column.tableName} still has identifiers of ${some(it.people, "person", "people")}.`,
      open: (it) =>
        `${it.column.name} of ${it.column.tableName} identifies a person. It can only leave as a secret code or as an invented value. Choose one of them, or remove the column.`,
      name: (it) =>
        `The name ${it.column ?? it.table ?? ""} has something of a person in it. Give it another name.`,
      pattern: (it) =>
        `All values of ${it.column.name} moved in the same way, so one known value gives away all of them.`,
      telling: (it) =>
        `${it.column.name} still tells when ${it.date.name} was, so moving that date hides nothing. Remove ${it.column.name}, or make both less exact.`,
      key: (it) =>
        `${rows(it.rows)} of ${it.table} could not be told apart anymore. Use a secret code for what identifies them.`,
      repeated: (it) =>
        `${it.column.name} must be different in every row, and ${rows(it.rows)} would have the same value.`,
      rule: (it) => `${rows(it.rows)} would break the rule of ${it.column.name}.`,
      noValue: (it) => `${it.column.name} must have a value, and ${rows(it.rows)} would have none.`,
    } satisfies Texts<BlockView>,
    showAll: "Show all",
    useful: "What the data is still good for",
    average: (column: string, before: string, after: string) =>
      before === after
        ? `The average of ${column} stays ${before}.`
        : `The average of ${column} goes from ${before} to ${after}.`,
    different: (column: string, before: number, after: number) =>
      before === after
        ? `${column} keeps its ${some(before, "different value", "different values")}.`
        : `${column} goes from ${some(before, "different value", "different values")} to ${n(after)}.`,
    related: (one: string, other: string, before: string, after: string) =>
      `The relation between ${one} and ${other} is ${after}, and ${before} in the original (from −1 to 1, and 0 is no relation).`,
    settings: "Groups and codes",
    group: "Smallest group",
    groupNote: (offered: number) =>
      `People. The app offers ${n(offered)} here. The number is ours, not from a law.`,
    badGroup: "A whole number from 2.",
    leaveOut: "Leave out the people whose group is smaller",
    language: "Invented values in",
    languages: { en: "English", es: "Spanish" } satisfies Record<Language, string>,
    key: "Secret of the codes",
    keys: {
      kept: "Its own, kept on this computer",
      once: "A new one each time, never kept",
      same: (name: string) => `The same as ${name}`,
      missing: "Not on this computer",
      fresh: "Another new one",
    },
    keyNotes: {
      kept: (copies: number): string =>
        copies < 2
          ? "The next copy has the same codes, so both can be joined."
          : `${n(copies)} copies have the same codes. Somebody who has several can join them.`,
      once: "Two copies never have the same codes, so nobody can join them.",
      missing:
        "The secret of this copy is on another computer. With a new one, the codes do not match the ones of earlier copies.",
    },
    where: "Where it will be saved",
    kind: "Save as",
    choosePlace: "Choose another place",
    save: "Save the copy",
    saving: "Saving the copy",
    accepts: "Saving means that you accept what remains.",
    why: {
      blocks: (count: number) => `${some(count, "thing", "things")} to solve before the copy can be saved`,
      leftovers: (count: number) =>
        `${some(count, "column still contains", "columns still contain")} original values`,
      place: "Choose the server first",
      questions: "The project has open questions",
    },
    ends: {
      saved: (place: string | null) => (place === null ? "Saved." : `Saved in ${place}`),
      waits: "Not saved. The files need an answer first, in Run.",
      blocked: "Not saved. The rows that were read now do not let the copy leave:",
      worse:
        "Not saved. With the rows that were read now, more people can be found or are left out than you accepted. Look at the numbers and save again.",
      original: "Not saved. That place has the original, a source file or another copy.",
      shared: "Not saved. That database has tables that this copy did not make. Choose an empty one.",
    },
    last: "Last copies",
    report: (name: string) => `The page ${name} says how the copy was made and what remains.`,
  },
  run: {
    title: (tables: number): string => (tables === 1 ? "Save this table in" : "Save these tables in"),
    choosePlace: "Change where it is saved",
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
    moreSheets: (name: string, sheets: string, count: number) =>
      count === 1
        ? `${name} has a new sheet: ${sheets}. It is not saved.`
        : `${name} has new sheets: ${sheets}. They are not saved.`,
    otherOrder: (name: string, column: string) =>
      `In ${name}, some dates of ${column} only make sense with the day and the month the other way round, so the rest can be wrong too.`,
    otherMark: (name: string, column: string) =>
      `In ${name}, some numbers of ${column} only make sense with the other decimal mark, so the rest can be wrong too.`,
    noColumns: (name: string, columns: string) => `These columns are not in ${name} anymore: ${columns}.`,
    sameColumn: (name: string, missing: string, other: string, examples: string) =>
      `The column ${missing} is not in ${name}. ${other} has the same kind of values (${examples}). Is it the same?`,
    isSame: "Yes, always",
    isOther: "No, stop here",
    goWithout: (missing: string) => `No, go on without ${missing}`,
    newColumns: (name: string, columns: string, beside: string, examples: string, count: number) =>
      count === 1
        ? `The column ${columns} is new in ${name} (${examples}). A step turns ${beside} and others like it into rows. Does it belong with them?`
        : `These columns are new in ${name}: ${columns}. A step turns ${beside} and others like it into rows. Do they belong with them?`,
    toRows: "Yes, turn it into rows too",
    allToRows: "Yes, turn them into rows too",
    neverRead: "No, never read it",
    neverReadThem: "No, never read them",
    withoutColumns: (count: number): string => (count === 1 ? "Go on without it" : "Go on without them"),
    readOtherWay: "Read the column the other way from now on",
    readThemToo: {
      dates: "Read these dates too from now on",
      numbers: "Read these numbers too from now on",
    },
    becomes: (example: string, value: string) => `If they are read, ${example} becomes ${value}.`,
    newForm: (name: string, column: string, before: string, example: string) =>
      `Until now, ${column} was written like ${before}. In ${name} it is written like ${example}.`,
    zerosGone: (name: string, columns: string, example: string) =>
      `Until now, the values of ${columns} had zeros at the start. In ${name} they have none, for example ${example}.`,
    zerosNew: (name: string, columns: string, example: string) =>
      `Until now, the values of ${columns} had no zeros at the start. In ${name} they have them, for example ${example}.`,
    noMark: (name: string, columns: string, example: string) =>
      `Until now, the numbers of ${columns} had decimals. In ${name} none has them, for example ${example}.`,
    twoOrders: (name: string, column: string, now: number, turned: number) =>
      `Every date of ${column} in ${name} can be read in two ways. Read as until now, they are in ${some(now, "month", "months")}. With the day and the month the other way round, they are in ${some(turned, "month", "months")}.`,
    farYears: (name: string, column: string, before: readonly number[], now: readonly number[]) =>
      `Until now, the dates of ${column} were ${years(before)}. In ${name} they are ${years(now)}.`,
    larger: (name: string, column: string, example: string) =>
      `The numbers of ${column} are at least ten times larger in ${name} than until now, for example ${example}.`,
    smaller: (name: string, column: string, example: string) =>
      `The numbers of ${column} are at least ten times smaller in ${name} than until now, for example ${example}.`,
    newWords: (name: string, column: string, example: string) =>
      `${column} always had one of a few values. In ${name} none of them comes again, and there are others, such as ${example}.`,
    emptied: (name: string, columns: string) =>
      `Until now, most rows had a value in ${columns}. In ${name}, most rows have none.`,
    lost: {
      negative: (name: string, columns: string) =>
        `Until now, some numbers of ${columns} were below zero. In ${name}, none is.`,
      timed: (name: string, columns: string) =>
        `Until now, ${columns} had a time of day. In ${name}, each time is 00:00.`,
      afternoon: (name: string, columns: string) =>
        `Until now, some times of ${columns} were after 13:00. In ${name}, none is. The file may say 1:00 for 13:00.`,
      accented: (name: string, columns: string) =>
        `Until now, some texts of ${columns} had letters such as é or ñ. In ${name}, none has one.`,
    },
    rewritten: (name: string, columns: string, example: string) =>
      `In ${name}, the values of ${columns} are written in another way than until now, for example ${example}.`,
    broken: (name: string, columns: string, example: string) =>
      `Some letters of ${columns} are damaged in ${name}, for example ${example}. The program that made the file saved them wrong.`,
    fewRows: (name: string, now: number, before: number) =>
      `${name} has only ${rows(now)}. The last time it had ${n(before)}.`,
    misfitValues: (name: string, column: string, now: number, of: number, examples: string) =>
      `In ${name}, ${n(now)} of ${rows(of)} have a value of ${column} that does not fit, such as ${examples}.`,
    misfitStep: (name: string, step: string, now: number, of: number) =>
      `In ${name}, ${n(now)} of ${rows(of)} do not fit this step: ${step}.`,
    fewSaved: (name: string, now: number, of: number) =>
      now === 0
        ? `None of the ${rows(of)} of ${name} would be saved.`
        : `Only ${n(now)} of ${rows(of)} of ${name} would be saved.`,
    lastTime: (count: number, of: number) => `The last time it was ${n(count)} of ${n(of)}.`,
    otherFiles: (count: number, of: number) =>
      `In another file of the folder it was ${n(count)} of ${n(of)}.`,
    misfits: (table: string, count: number) =>
      `${some(count, "row", "rows")} of ${table} ${count === 1 ? "has a value that does" : "have values that do"} not fit.`,
    longNumbers: (table: string, column: string, more: number) => {
      const others = more === 0 ? "" : ` and ${some(more, "other column", "other columns")}`;
      return `Some numbers of ${column}${others} in ${table} have more than 15 digits now. The database can only keep them exact as text. The last time it kept them as numbers, so a program that reads the database can notice it.`;
    },
    otherDatabase: (name: string) =>
      `There is already a database called ${name}, and this project did not make it. Saving replaces everything in it.`,
    otherStructure: (name: string, table: string | null, column: string | null) => {
      const again =
        "The app can make it again from these files. The rows that only the database has go away then.";
      if (table === null) return `${name} has other tables than the ones of this project. ${again}`;
      if (column === null) return `The columns of ${table} are not the ones that ${name} has. ${again}`;
      return `Some numbers of ${column} in ${table} have more than 15 digits now, and ${name} would not keep them exact. ${again}`;
    },
    makeAgain: "Make it again",
    otherValues: (table: string, count: number) =>
      `In ${table}, ${some(count, "row has", "rows have")} other values in the files than in the database.`,
    blankValues: (table: string, count: number) =>
      `In ${table}, ${some(count, "row has", "rows have")} an empty cell in the files where the database has a value.`,
    overwrites: (name: string, table: string, count: number) =>
      `Somebody changed ${name} after the last time. Saving gives other values to ${rows(count)} of ${table}.`,
    rowsThere: (file: string, table: string, count: number, there: number) =>
      `${table} already has ${n(there)} of the ${rows(count)} of ${file}. Nothing says if they are the same ones, or others with equal values.`,
    loadedBefore: (file: string, table: string, count: number, there: number) =>
      `${file} gives other rows than the last time. ${table} already has ${n(there)} of the ${n(count)}, and the old ones stay there.`,
    addOthers: (count: number) => (count === 0 ? "Add none of them" : `Add the other ${n(count)}`),
    addAll: (count: number) => (count === 1 ? "Add it" : `Add all ${n(count)}`),
    needsKey: (name: string, table: string) =>
      `A step of ${table} puts rows of several files together. To add to ${name}, the app must know which columns name each row.`,
    chooseKey: "Choose the columns",
    overwrite: "Save the values of the files",
    useFiles: "Use the values of the files",
    keepDatabase: "Keep the values of the database",
    emptyDatabase: "Leave them empty",
    changedDatabase: (name: string, stays: boolean) =>
      stays
        ? `Somebody changed ${name} after the last time. Saving makes the tables of this project again, without those changes. Everything else in the database stays.`
        : `Somebody changed ${name} after the last time. Saving replaces those changes.`,
    otherFile: (name: string) =>
      `There is already a file called ${name}, and this project did not make it. Saving replaces it.`,
    strangeFile: (folder: string, name: string) =>
      `The folder ${folder} has ${name}, which this project did not make. The app does not remove it. Choose another folder, or move it to another place.`,
    notInExcel: (table: string, why: ExcelLimit, column: string): string => {
      const reasons: Record<ExcelLimit, string> = {
        name: `Excel does not accept the name ${table} for a sheet. It can have 31 characters, but none of these: [ ] : * ? / \\`,
        sameName: `Excel sees the name ${table} as the same as the one of another table. Give one of them another name.`,
        rows: `${table} has more rows than a sheet of Excel can have.`,
        columns: `${table} has more columns than a sheet of Excel can have.`,
        cell: `${column} in ${table} has a text that is too long for a cell of Excel.`,
      };
      return reasons[why];
    },
    otherKind: "Save it as something else",
    others: (name: string, others: readonly OtherView[]) => {
      const named = (isLost: boolean) => {
        const found = others.filter((other) => other.isLost === isLost);
        return lists.format(found.map(({ kind, name }) => `the ${things[kind]} ${name}`));
      };
      const [stops, lost] = [named(false), named(true)];
      const parts = [
        `The new tables do not fit everything that other people made in ${name}.`,
        stops === "" ? "" : `This stays, but does not work as before: ${stops}.`,
        lost === "" ? "" : `This is removed: ${lost}.`,
      ];
      return parts.filter((part) => part !== "").join(" ");
    },
    saveAnyway: "Save anyway",
    otherServer: (name: string) =>
      `${name} already has tables of this project, and this computer did not save them last. Saving makes them match these files.`,
    inTheWay: (name: string, others: readonly OtherView[]) => {
      const found = lists.format(others.map(({ kind, name }) => `the ${things[kind]} ${name}`));
      return `The columns changed, so the tables in ${name} must be made again. Other people made something that depends on them: ${found}. The app does not remove it. Remove it there first, or choose another schema.`;
    },
    rowsInUse: (table: string, count: number | null) =>
      `The table ${table}, which this project did not make, needs ${count === null ? "rows" : rows(count)} that the files do not have anymore. Nothing was removed. Change it there first, or keep the rows that are not in the files.`,
    otherWay: "Change how it is saved",
    zeroByte: (table: string, column: string) =>
      `${column} in ${table} has a hidden character that Postgres cannot keep. Clean the hidden characters of this column.`,
    seeTable: "See the table",
    nameTaken: (name: string, thing: string) =>
      `This project needs the name ${thing} in ${name}, and other people already use it there for something else.`,
    seeFile: "See the file",
    seeFolder: "See the folder",
    seeServer: "See the server",
    rows: (name: string, kinds: string) =>
      `${name} has rows of a kind that it did not have the last time: ${kinds}.`,
    rowKinds: {
      hiddenRows: "hidden rows",
      doubtfulTotals: "rows that look like totals",
      singleCells: "rows with only one value",
      letters: "rows with damaged letters",
      header: "names of columns that are not clear",
    } satisfies Record<AreaDoubt, string>,
    treatAsBefore: "Save anyway",
    filesGone: (folder: string, names: string, count: number) =>
      count === 1
        ? `The content of ${names} is not in ${folder} anymore, so its rows would go from the result.`
        : `The content of these files is not in ${folder} anymore, so their rows would go from the result: ${names}.`,
    withoutGone: "Save without those rows",
    unclearInFolder: (name: string) => `${name} has more than one table with the columns of the other files.`,
    newFile: {
      noTable: (name: string) =>
        `${name} is new in the folder and does not have the columns of the other files.`,
      letters: (name: string) =>
        `${name} is new in the folder and uses other letters than the other files, so names with accents can be wrong.`,
      rowsOutside: (name: string, now: number) =>
        `${name} is new in the folder and has ${rows(now)} outside its tables. They are not saved.`,
      moreTables: (name: string, now: number) =>
        `${name} is new in the folder and has ${some(now, "table", "tables")}, more than the other files. The others are not saved.`,
      moreSheets: (name: string, sheets: string, count: number) =>
        count === 1
          ? `${name} is new in the folder and has a sheet that the other files do not have: ${sheets}. It is not saved.`
          : `${name} is new in the folder and has sheets that the other files do not have: ${sheets}. They are not saved.`,
      noColumns: (name: string, columns: string) =>
        `${name} is new in the folder and does not have these columns: ${columns}.`,
      rows: (name: string, kinds: string) =>
        `${name} is new in the folder and has rows of a kind that the other files do not have: ${kinds}.`,
    },
    withoutFile: "Continue without this file",
    seeRows: "See the rows",
    saveFewer: "Save with fewer rows",
    keepAsText: "Keep them as text",
    readAsBefore: "Read it as before",
    withoutRows: "Save without those rows",
    withoutTables: "Save without the new ones",
    withoutSheets: (count: number): string =>
      count === 1 ? "Save without the new sheet" : "Save without the new sheets",
    replace: "Replace it",
    replaceTables: "Make the tables again",
    column: "Column",
    databaseValue: "In the database",
    filesValue: "In the files",
    empty: "empty",
    otherPlace: "Choose another place",
    last: "Last runs",
    nothingNew: "What was saved is already up to date with these files and steps.",
    otherForm: (names: string) =>
      `The columns of ${names} came in another order or with another writing. Each one went to its place.`,
    outcomes: {
      started: "In progress",
      saved: "Saved",
      nothingNew: "Nothing new to save",
      needsDecision: "Not saved, it needed a decision",
      failed: "Not saved",
      cancelled: "Stopped",
    } satisfies Record<RunOutcome, string>,
    causes: {
      questions: "There were open questions.",
      file: "A file could not be read.",
      shape: "A file was different from the last time.",
      misfits: "Some values did not fit.",
      rule: "Some rows did not pass a rule.",
      key: "Some rows could not be told apart.",
      tables: "Some rows did not fit with another table.",
      destination: "The place already had something different.",
      workbook: "Excel cannot have one of the tables.",
      write: "The result could not be written.",
      server: "The server did not let the run finish.",
      unsure: "The connection was lost at the end, so it is not known whether the tables were saved.",
      step: "A step could not finish.",
      protection: "The copy would show too much about people.",
      program: "The app closed before the end, or something failed in it.",
    } satisfies Record<RunCause, string>,
    counts: {
      saved: (count: number) => `${n(count)} saved`,
      joined: (count: number) => `${n(count)} joined`,
      setAside: (count: number) => `${n(count)} set aside`,
      removed: (count: number) => `${n(count)} removed`,
      added: (count: number) => `${n(count)} added for other tables`,
    },
    changes: {
      inserted: (count: number) => `${n(count)} new`,
      updated: (count: number) => `${n(count)} updated`,
      there: (count: number) => `${n(count)} already there`,
    },
    newNumbers: "All its rows have a new number.",
    guarded: (count: number) =>
      `${some(count, "text starts", "texts start")} with ' now, so that a spreadsheet does not run ${count === 1 ? "it as a formula" : "them as formulas"}.`,
    asText: (names: string) =>
      `Saved as text, because Excel would change some of its numbers or days: ${names}.`,
    dictionary: (name: string) => `The page ${name} says what each table and column is.`,
    noDictionary:
      "The tables are saved, but not the page that explains them. Another file may have its name, or the folder does not allow it. Save again to try again.",
    inDatabase: (parts: string, total: number) => `In the database: ${parts}, ${rows(total)} in total`,
    keeps: (count: number) => `${rows(count)} of the files had other values, and the database kept its own`,
    of: (count: number) => `of ${rows(count)}`,
    several: (table: string, count: number) =>
      `In ${table}, ${rows(count)} would fill the same cells of the new columns, and each cell has one value.`,
    conflicts: (table: string, count: number, key: string, part: string) =>
      `In ${table}, ${some(count, "row says", "rows say")} something else than other rows with the same ${key}. ${part} has one row for each ${key}.`,
    filled: (table: string, count: number, key: string, part: string) =>
      `In ${table}, ${some(count, "row has", "rows have")} nothing where other rows with the same ${key} have a value. ${part} keeps that value.`,
    keepCommon: "Keep the most common values",
    keepLast: "Keep the last values",
    noPartner: (table: string, count: number, columns: string, other: string, examples: string) =>
      `In ${table}, ${some(count, "row has", "rows have")} a value in ${columns} that is not in ${other}, such as ${examples}.`,
    fewPartners: (name: string, now: number, of: number, columns: string, other: string, examples: string) =>
      `In ${name}, ${n(now)} of ${rows(of)} have a value in ${columns} that is not in ${other}, such as ${examples}.`,
    makeEmpty: (columns: string) => `Save them without ${columns}`,
    addThere: (table: string) => `Add these values to ${table}`,
    setThemAside: "Set these rows aside",
    isRight: "That is right",
    tooLarge: (table: string) =>
      `The result of a step of ${table} would be too large. It has too many rows, or a sum has too many digits.`,
    became: (count: number) => `${rows(count)} after the steps`,
    without: {
      schedule: {
        label: "When a run starts",
        kinds: {
          off: "Only when somebody starts it",
          every: "Every day",
          week: "Every week",
          month: "Every month",
          newFile: "When a file is new or changed",
        } satisfies Record<ScheduleKind, string>,
        days: {
          monday: "Monday",
          tuesday: "Tuesday",
          wednesday: "Wednesday",
          thursday: "Thursday",
          friday: "Friday",
          saturday: "Saturday",
          sunday: "Sunday",
        } satisfies Record<WeekdayView, string>,
        on: "on",
        onDay: "on day",
        at: "at",
        day: "Day of the week",
        dayOfMonth: "Day of the month",
        hour: "Hour",
        minute: "Minute",
        does: "the folder reads the files again and saves",
        next: (moment: string) => `Next start: ${moment}`,
        watching: "The computer looks for files while your user has a session on it.",
        lost: "The system does not have this schedule anymore.",
        again: "Install it again",
        unavailable:
          "This computer has no program that starts a run at a fixed time. The page in the folder says other ways to start a run.",
        unknown: "The system has a schedule for this folder that the project does not know.",
        remove: "Remove it",
      },
      folder: {
        title: "Run without the app",
        about:
          "A folder with a small program that does the same work from a terminal, at a moment that repeats, or from another program. It can go to another computer.",
        create: "Create the folder",
        states: {
          gone: "The folder is not in this place anymore.",
          problem: "The folder cannot be used as it is.",
          current: "The folder has the project as it is now.",
          behind: "The project changed after the folder was written.",
          answered:
            "Somebody answered a question in the folder. The answers come into the project when you update the folder.",
          both: "The project changed here, and somebody answered a question in the folder. Only one of the two can stay.",
        } satisfies Record<Exclude<PipelineState, "none">, string>,
        update: "Update the folder",
        writeAgain: "Write it again",
        other: "Choose another place",
        keepFolder: "Keep the answers of the folder",
        keepApp: "Keep the changes of the app",
        taken: "Answers of the folder",
        page: (page: string) => `The page ${page} in the folder says how to use it.`,
        question: "The folder waits for an answer",
        noAnswers:
          "This question needs a change of the project. Decide it with the new file on the screen Files, and update the folder.",
        secrets: {
          title: "Passwords and secrets",
          destination: "Password of the database",
          source: (name: string) => `Password of ${name}`,
          copy: (name: string) => `Password of the copy ${name}`,
          key: (name: string) => `Secret of the copy ${name}`,
          file: (file: string) => `file ${file}`,
          variable: (name: string) => `variable ${name}`,
          states: {
            ready: "Ready",
            missing: "Missing",
            readable: "Other users of this computer can read the file",
            wrong: "The file does not have a password or a secret",
            other: "It is not the secret that the app has, so the same person would get other codes",
          } satisfies Record<SecretState, string>,
          write: "Write them into the folder",
          warning: "Anybody who has the folder can read them.",
        },
        runs: "Last runs without the app",
        runOf: (copy: string) => `Protected copy ${copy}`,
      },
      api: {
        title: "Local API",
        about: (what: string) =>
          `Other programs on this computer can read ${what} while the folder serves it. Every request needs a token.`,
        original: "the database",
        copy: (name: string) => `the protected copy ${name}`,
        address: "Address",
        start: "Start it in the folder",
        example: "Example",
        tokens: (count: number) =>
          count === 0
            ? "The folder has no token, so the API does not start."
            : `The folder has ${some(count, "token", "tokens")}.`,
        newRead: "New token to read",
        newRun: "New token to read and start runs",
        removeAll: "Remove all tokens",
        once: "This token is visible only now. Copy it before you leave this screen.",
        copyToken: "Copy",
        copied: "Copied",
        notCopied: "The window did not let the app copy it. Select the token and copy it.",
        hide: "Hide it",
      },
    },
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
    schedule:
      "The schedule of this project could not be removed from the system, so the project was not deleted. Open the project and remove its schedule on the screen Run.",
    does_not_fit: "This change does not fit the other steps, so nothing changed.",
    name_taken: "Another column has this name already.",
    needs_header: "First say which row has the names of the columns.",
    unclear_table: "More than one table of the file can be this one. Read the file again to choose one.",
    several: "Several rows fill the same cell of a new column.",
    not_unique: "Another table has several rows where a step needs only one.",
    needs_values: "Some values of this project are not on this computer. Somebody has to enter them again.",
    bad_value: "A value has the wrong form.",
    too_many: "This is too much at once. Select fewer cells.",
    result_too_large: "The result would be too large. It has too many rows, or a sum has too many digits.",
    made_by_step:
      "An earlier step made this value or its row. Choose the step before that one in the list, and repair the value there.",
    too_large: "The project would be too large to open again, so nothing changed.",
    storage: "The working data could not be read or written. Your files were not changed.",
    resources: "There was not enough memory or disk space. Your files were not changed.",
    stopped: "Stopped.",
    internal: "Something went wrong in the app. Your files were not changed.",
  },
  helperProblems: {
    off: "No way to a language model is chosen. Choose one in the settings.",
    address:
      "This address cannot be used. It starts with https://, or with http:// when it is on this computer, and it has no user, password or question mark.",
    notLocal: "This address is not on this computer. Use localhost or 127.0.0.1.",
    model: "Write the name of the model.",
    noKey: "The key has a sign that cannot be sent. Copy it again.",
    unreachable: "Nothing answers at this address. Check the address in the settings, and your network.",
    slow: "The answer did not come in time. Try again.",
    key: "The service refuses the key. Check the key in the settings.",
    notFound: "The service does not know this model or this address. Check both in the settings.",
    limit: "The account of the service reached a limit or has no credit. Try again later.",
    busy: "The service has a problem of its own. Try again later.",
    refused: "The service refused the request.",
    answer: "The answer of the service cannot be read.",
    declined: "The model declined to answer.",
    cutShort: "The answer was not complete. Ask for less in one request.",
    command:
      "This program cannot be used. Write its name, or its complete place from the first folder, and at most 24 words after it.",
    noProgram: "This computer has no such program. Check its name or its place in the settings.",
    script:
      "This is a script of the system, and the app starts only programs. Write the place of the program itself in the settings.",
    signedOut:
      "The program has no account that is signed in. Sign in with the program in a terminal, then try again.",
    failed: "The program ended without an answer. Try it in a terminal to see what it says.",
    tools: "The program started to use a tool, so the app stopped it. Nothing of its answer was used.",
  } satisfies Record<HelperProblem, string>,
  connectionProblems: {
    name: "The server, the database, the schema or the user has a sign that cannot be used.",
    environment:
      "This computer has settings for Postgres (PGOPTIONS, PGHOSTADDR or PGSSL...) that would change the connection. Remove them and open the app again.",
    noComputer: "No computer has this name. Check the server.",
    noServer: "The computer answers, but not on this port. Check the port, and that Postgres is running.",
    noAnswer: "The server did not answer. Check its name and your network.",
    notPostgres: "What answers there is not Postgres. Check the port.",
    noTls:
      "The server does not offer an encrypted connection. If it is on this computer, choose “None” as protection.",
    authority:
      "This computer does not know the authority that signed the certificate of the server. Ask who manages the server for the file of that authority.",
    otherComputer:
      "The certificate of the server is for another name. Write the server as the certificate does.",
    certificate: "The certificate of the server is not valid. Perhaps it is too old.",
    authorityFile: "The file of the authority cannot be read, or it has no certificate.",
    login: "The server does not accept this user and password.",
    notAllowed: "The server does not let this user connect from this computer.",
    noDatabase: "The server has no database with this name.",
    busy: "The server has too many connections. Try again later.",
    tooOld: "This version of Postgres is too old. It must be 14 or newer.",
    encoding: "The database does not use UTF-8, so it would lose letters. Choose another database.",
    readOnly: "This server only lets people read. Choose the main server.",
    noSchema: "The database has no schema with this name.",
    noSchemaRight: "This user cannot use this schema.",
    noCreateRight: "This user cannot make tables there. Ask who manages the server for the right CREATE.",
    noTemporaryRight:
      "This user cannot make temporary tables. Ask who manages the server for the right TEMPORARY.",
  } satisfies Record<ConnectionProblem, string>,
  serverProblems: {
    lost: "The connection to the server was lost. Nothing was changed. Try again.",
    unsure:
      "The connection was lost at the end, so it is not known whether the tables were saved. The app looks again in the next run.",
    in_use: "Somebody else is changing these tables. Nothing was changed. Try again later.",
    changed: "Somebody changed the database during the work. Nothing was replaced. Try again.",
    denied: "This user does not have the right to change these tables. Nothing was changed.",
    full: "The server has no space or memory left. Nothing was changed.",
    too_large: "A row is too large for Postgres. Remove columns or split the table.",
    other: "The server did not accept the tables. Nothing was changed.",
  } satisfies Record<ServerProblem, string>,
  destinationProblems: {
    no_folder: "The folder where it is saved is not there. Choose another place.",
    not_a_database: "The place has a file that is not a database. Choose another name.",
    occupied: "The place has something else with this name. Choose another name.",
    in_use: "Another program uses what is there. Close it there and try again.",
    changed: "Another program changed what is there during the work. Nothing was replaced. Try again.",
    denied: "The system does not allow to write there. Choose another place.",
    is_source: "The files that the project reads are in this place. Choose another name.",
    write: "The result could not be written. What was there did not change.",
  },
  fileProblems: {
    unreadable: "This file cannot be read as a table.",
    gone: "The file is not in its place anymore.",
    locked: "Another program uses the file. Close it there and try again.",
    changed: "The file changed while it was read. Try again.",
    no_table: "There is no table in this file.",
    broken: "The file is damaged. Try to export it again.",
    too_large: "The file is larger than the app can read.",
    too_many: "The folder has more files than the app can read as one table.",
    password: "The file has a password. Save it without one and try again.",
    unsupported: "The app cannot read this kind of file. Save it as CSV or XLSX.",
  },
};

/** The shape of a catalog. */
export type Catalog = typeof en;
