// Written by a test of the crate `ds-app`. Do not edit it: run `pnpm run types`.

/**
 * What a column says about a person.
 */
export type AboutName = { 
/**
 * The class.
 */
class: ClassName, 
/**
 * The kind of identifier.
 */
identifier: IdentifierName | null, };

/**
 * The changes of the search that a person accepts.
 */
export type AcceptWayInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The copy.
 */
copy: string, 
/**
 * True for the changes that also leave a few people out.
 */
nearly: boolean, };

/**
 * A new copy.
 */
export type AddCopyInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * Its name.
 */
name: string, 
/**
 * Who receives it.
 */
receiver: ReceiverName, 
/**
 * The language of invented values.
 */
language: Language, };

/**
 * A draft that enters the project.
 */
export type AddDraftInput = { 
/**
 * The draft.
 */
draft: number, 
/**
 * The tables that enter.
 */
tables: Array<ChosenTable>, 
/**
 * For a folder, the name of a column with the name of the file, or nothing for no such column. A column that the
 * project has already keeps its own name.
 */
column: string | null, 
/**
 * For a file with lists, the names of the columns that the app makes for them.
 */
names: MadeNames | null, };

/**
 * Why two values look like the same thing.
 */
export type Alike = "writing" | "order" | "letters";

/**
 * Rows that get nothing from the other table of a step.
 */
export type AloneRows = { 
/**
 * Rows without a value to look for.
 */
withoutValue: number, 
/**
 * Rows with a value that the other table does not have.
 */
withoutPartner: number, };

/**
 * The answer to a decision.
 */
export type AnswerInput = { 
/**
 * The number of the decision that the person saw.
 */
number: number, 
/**
 * What the person says.
 */
say: Say, };

/**
 * What a token can do.
 */
export type ApiRight = "read" | "run";

/**
 * What the API of the folder serves.
 */
export type ApiServes = { "type": "original" } | { "type": "copy", 
/**
 * Its name.
 */
name: string, };

/**
 * A new token.
 */
export type ApiTokenInput = { 
/**
 * What the token can do.
 */
right: ApiRight, 
/**
 * The language of the person.
 */
language: Language, };

/**
 * The local API of the open project.
 */
export type ApiView = { 
/**
 * Where the server listens when it runs, as `http://127.0.0.1:8737`. `None` without a folder.
 */
address: string | null, 
/**
 * What a terminal in the folder writes to start the server.
 */
command: string | null, 
/**
 * What it serves, when the settings of the folder are clear about it.
 */
serves: ApiServes | null, 
/**
 * How many tokens the folder has.
 */
tokens: number, 
/**
 * A token that was made now. Nobody can read it again.
 */
token: string | null, 
/**
 * Why the API cannot serve, or why the last action did not work.
 */
problem: string | null, };

/**
 * What the reading of a table was not sure about.
 */
export type AreaDoubt = "letters" | "header" | "hiddenRows" | "doubtfulTotals" | "singleCells";

/**
 * A table of a file.
 */
export type AreaView = { 
/**
 * Its id.
 */
id: string, 
/**
 * The sheet of a spreadsheet.
 */
sheet: string | null, 
/**
 * What nobody answered yet.
 */
open: Array<AreaDoubt>, 
/**
 * The decisions about its rows.
 */
rows: RowChoices, 
/**
 * First row of the header, or of the data without a header.
 */
start: number | null, 
/**
 * The headers of columns that the files have now and that no table has.
 */
newColumns: Array<string>, 
/**
 * The headers of columns that nobody wants.
 */
ignored: Array<string>, 
/**
 * Why it cannot be read.
 */
problem: Problem | null, };

/**
 * A change of one column.
 */
export type BetterChange = { 
/**
 * The column.
 */
column: ColumnName, 
/**
 * What the copy does now.
 */
before: MethodName, 
/**
 * What it would do.
 */
after: MethodName, };

/**
 * What the search for a better copy found.
 */
export type BetterView = { "type": "tooMany", } | { "type": "found", 
/**
 * The people of the copy.
 */
people: number, 
/**
 * The people in small groups now.
 */
small: number, 
/**
 * The smallest loss with nobody in a small group.
 */
whole: BetterWay | null, 
/**
 * A smaller loss that leaves a few people out.
 */
nearly: BetterWay | null, 
/**
 * False when a smaller loss can exist.
 */
complete: boolean, };

/**
 * Changes that make a copy better.
 */
export type BetterWay = { 
/**
 * The changes.
 */
changes: Array<BetterChange>, 
/**
 * The people that the copy leaves out.
 */
small: number, 
/**
 * What it loses of these columns, in percent.
 */
lost: number, 
/**
 * True when it loses very much.
 */
heavy: boolean, };

/**
 * What happens with a value of the database when the cell of the file is empty.
 */
export type BlanksChoice = "keep" | "empty";

/**
 * Something that does not let a copy leave.
 */
export type BlockView = { "type": "noPerson", 
/**
 * The table.
 */
table: string, 
/**
 * Its name.
 */
name: string, } | { "type": "noColumns", } | { "type": "leftover", 
/**
 * The column.
 */
column: ColumnName, 
/**
 * The people.
 */
people: number, } | { "type": "open", 
/**
 * The column.
 */
column: ColumnName, } | { "type": "name", 
/**
 * The name of the table.
 */
table: string | null, 
/**
 * The name of the column.
 */
column: string | null, } | { "type": "pattern", 
/**
 * The column.
 */
column: ColumnName, } | { "type": "telling", 
/**
 * The column.
 */
column: ColumnName, 
/**
 * The moved date.
 */
date: ColumnName, } | { "type": "key", 
/**
 * The name of the table.
 */
table: string, 
/**
 * The rows.
 */
rows: number, } | { "type": "repeated", 
/**
 * The column.
 */
column: ColumnName, 
/**
 * The rows.
 */
rows: number, } | { "type": "rule", 
/**
 * The column.
 */
column: ColumnName, 
/**
 * The rows.
 */
rows: number, } | { "type": "noValue", 
/**
 * The column.
 */
column: ColumnName, 
/**
 * The rows.
 */
rows: number, };

/**
 * The case of letters.
 */
export type Case = "lower" | "upper" | "words";

/**
 * A cell before a step.
 */
export type CellBefore = { 
/**
 * The value, or the text that does not fit.
 */
text: string | null, 
/**
 * What it was.
 */
state: CellState, };

/**
 * A cell that a person opens to change it.
 */
export type CellInput = { 
/**
 * The revision that the person sees.
 */
revision: number, 
/**
 * The table.
 */
table: string, 
/**
 * The rows that the person looks at.
 */
view: View, 
/**
 * The place of the row in them, from 0.
 */
row: number, 
/**
 * The column.
 */
column: string, };

/**
 * The kinds of cells that the strip under a header shows.
 */
export type CellKind = "fits" | "doesNotFit" | "missing";

/**
 * What a cell is.
 */
export type CellState = "blank" | "emptied" | "value" | "misfit" | "misfitEmptied";

/**
 * What a person decides.
 */
export type Change = { "type": "renameProject", 
/**
 * The new name.
 */
name: string, } | { "type": "renameTable", 
/**
 * The table.
 */
table: string, 
/**
 * The new name.
 */
name: string, } | { "type": "renameColumn", 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, 
/**
 * The new name.
 */
name: string, } | { "type": "setType", 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, 
/**
 * The type.
 */
to: Reading, 
/**
 * What happens with values that do not fit.
 */
misfits: Misfits, 
/**
 * False when the person still has to answer another question about the column, so its step stays open.
 */
settles: boolean, } | { "type": "setMissing", 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, 
/**
 * The words.
 */
words: Array<string>, } | { "type": "accept", 
/**
 * The table.
 */
table: string, 
/**
 * The step.
 */
step: string, } | { "type": "answerArea", 
/**
 * The table of the file.
 */
area: string, 
/**
 * The question.
 */
doubt: AreaDoubt, 
/**
 * What happens with the rows.
 */
choice: RowChoice, } | { "type": "ignoreColumns", 
/**
 * The table of the file.
 */
area: string, 
/**
 * Their headers.
 */
headers: Array<string>, } | { "type": "refuse", 
/**
 * The table.
 */
table: string, 
/**
 * What it proposes.
 */
suggestion: SuggestionKind, 
/**
 * Its columns. Equal rows have none.
 */
columns: Array<string>, } | { "type": "split", 
/**
 * The table that has the columns.
 */
table: string, 
/**
 * The name of the new table.
 */
name: string, 
/**
 * The columns that name each row of the new table. They stay in the first table too.
 */
key: Array<string>, 
/**
 * The columns that move.
 */
columns: Array<string>, } | { "type": "setConflicts", 
/**
 * The table of the step.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * The choice.
 */
choice: ConflictChoice, } | { "type": "setDestination", 
/**
 * The kind.
 */
kind: DestinationKind, } | { "type": "setWay", 
/**
 * The way.
 */
way: WayChoice, } | { "type": "setMeaning", 
/**
 * The table.
 */
table: string, 
/**
 * The column, or `None` for the table.
 */
column: string | null, 
/**
 * The text. An empty one removes it.
 */
text: string, } | { "type": "setOthers", 
/**
 * The table.
 */
table: string, 
/**
 * The choice.
 */
choice: OthersChoice, } | { "type": "setBlanks", 
/**
 * The table.
 */
table: string, 
/**
 * The choice.
 */
choice: BlanksChoice, } | { "type": "relate", 
/**
 * The table with the columns.
 */
table: string, 
/**
 * The columns, in the order of the key.
 */
columns: Array<string>, 
/**
 * The other table.
 */
to: string, 
/**
 * The columns there that name each row. They become the key of the other table.
 */
key: Array<string>, } | { "type": "unrelate", 
/**
 * The relation.
 */
relation: string, } | { "type": "setWithoutPartner", 
/**
 * The relation.
 */
relation: string, 
/**
 * The choice.
 */
choice: PartnerChoice, } | { "type": "setOff", 
/**
 * The table.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * True to let it rest.
 */
off: boolean, } | { "type": "removeStep", 
/**
 * The table.
 */
table: string, 
/**
 * The step.
 */
step: string, } | { "type": "moveStep", 
/**
 * The table.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * Its new place, from 0.
 */
to: number, } | { "type": "setKey", 
/**
 * The table.
 */
table: string, 
/**
 * The key.
 */
key: KeyChoice, };

/**
 * A change of a copy.
 */
export type ChangeCopyInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The copy.
 */
copy: string, 
/**
 * The change.
 */
change: CopyChange, };

/**
 * A decision of a person.
 */
export type ChangeInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The decision.
 */
change: Change, };

/**
 * The cells of a column that a tried step changes.
 */
export type ChangedColumn = { 
/**
 * The column.
 */
column: string, 
/**
 * How many.
 */
cells: number, };

/**
 * What a run changed in a table of a database that was already there.
 */
export type ChangedView = { 
/**
 * Rows that the database did not have.
 */
inserted: number, 
/**
 * Rows that got other values.
 */
updated: number, 
/**
 * Rows that the database had already.
 */
there: number, 
/**
 * Rows with other values in the files, where the database keeps its own ones.
 */
kept: number, 
/**
 * All rows of the table after the run.
 */
total: number, };

/**
 * An answer that a question can get.
 */
export type ChoiceView = { 
/**
 * The word for the command.
 */
word: string, 
/**
 * What it does.
 */
text: string, };

/**
 * A table that enters the project.
 */
export type ChosenTable = { 
/**
 * Its place in the draft.
 */
table: number, 
/**
 * Its name in the project.
 */
name: string, 
/**
 * The table of the project that takes its rows, or nothing for a new table.
 */
into: string | null, };

/**
 * What a column says about a person.
 */
export type ClassName = "identifies" | "describes" | "sensitive" | "freeText" | "other";

/**
 * What the app cannot decide alone about a column.
 */
export type ColumnAsk = { "type": "dateOrder" } | { "type": "decimalMark" } | { "type": "mixedFormats", 
/**
 * True when some dates fit two ways.
 */
twoWays: boolean, } | { "type": "missingWord", 
/**
 * The word.
 */
word: string, } | { "type": "mostly", 
/**
 * How many do not.
 */
rows: number, } | { "type": "percentages" } | { "type": "serialDates" } | { "type": "century" } | { "type": "yesNo" } | { "type": "identifier" } | { "type": "misfits", 
/**
 * How many.
 */
rows: number, } | { "type": "currencies" };

/**
 * What a step that a person tries does with a column.
 */
export type ColumnChange = "new" | "gone" | "touched";

/**
 * A column with its type, and with what its values show.
 */
export type ColumnDetail = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Its type.
 */
kind: ColumnKind, 
/**
 * The table that has the steps below. It is another one when the column moved to a table of its own.
 */
home: string, 
/**
 * The step that gives the type.
 */
typeStep: TypeStep | null, 
/**
 * The step that says which words mean that there is no value.
 */
missingStep: MissingStep | null, 
/**
 * What the values show, or nothing while the app did not look at them.
 */
shown: Shown | null, };

/**
 * A column of a view.
 */
export type ColumnHead = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Its type.
 */
kind: ColumnKind, 
/**
 * What the step that a person tries does with it.
 */
change: ColumnChange | null, };

/**
 * A column of a table.
 */
export type ColumnInput = { 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, };

/**
 * The type of a column.
 */
export type ColumnKind = { "type": "raw" } | { "type": "text" } | { "type": "integer" } | { "type": "decimal", 
/**
 * The number of decimals.
 */
scale: number, } | { "type": "date" } | { "type": "dateTime" } | { "type": "time" } | { "type": "boolean" };

/**
 * The names of a column and of its table.
 */
export type ColumnName = { 
/**
 * The table.
 */
table: string, 
/**
 * Its name.
 */
tableName: string, 
/**
 * The column.
 */
column: string, 
/**
 * Its name.
 */
name: string, };

/**
 * Something in a column that a person should know. It asks nothing.
 */
export type ColumnNotice = { "type": "damagedNumbers", 
/**
 * How many.
 */
rows: number, } | { "type": "damagedText", 
/**
 * How many.
 */
rows: number, } | { "type": "wrongCheckDigits", 
/**
 * How many.
 */
rows: number, } | { "type": "formulaErrors", 
/**
 * How many.
 */
rows: number, };

/**
 * A column of a table at its end.
 */
export type ColumnView = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Its type.
 */
kind: ColumnKind, 
/**
 * What it means, in the words of the person.
 */
meaning: string, 
/**
 * True when each row needs a value.
 */
required: boolean, 
/**
 * Its cells by their kind, when they are counted.
 */
strip: Strip | null, 
/**
 * Letters of its longest value, when the app looked at them.
 */
longest: number | null, 
/**
 * What the app asks about it.
 */
asks: Array<ColumnAsk>, 
/**
 * What a person should know about it.
 */
notices: Array<ColumnNotice>, };

/**
 * Columns with the count of the cells that change.
 */
export type ColumnsAndCells = { 
/**
 * The columns.
 */
columns: Array<string>, 
/**
 * The cells.
 */
cells: number, };

/**
 * A value that many rows have.
 */
export type CommonValue = { 
/**
 * Its text, cut when it is long.
 */
text: string, 
/**
 * The rows that have it.
 */
rows: number, };

/**
 * A condition about one column. Numbers have a point for the decimals and no other marks, and days start with the
 * year.
 */
export type ConditionInput = { "type": "empty", 
/**
 * The column.
 */
column: string, } | { "type": "notEmpty", 
/**
 * The column.
 */
column: string, } | { "type": "oneOf", 
/**
 * The column.
 */
column: string, 
/**
 * The values.
 */
values: Array<string>, } | { "type": "notOneOf", 
/**
 * The column.
 */
column: string, 
/**
 * The values.
 */
values: Array<string>, } | { "type": "contains", 
/**
 * The column.
 */
column: string, 
/**
 * The part.
 */
text: string, } | { "type": "atLeast", 
/**
 * The column.
 */
column: string, 
/**
 * The limit.
 */
limit: string, } | { "type": "atMost", 
/**
 * The column.
 */
column: string, 
/**
 * The limit.
 */
limit: string, };

/**
 * What a column says about a person.
 */
export type ConfirmColumn = { 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, 
/**
 * The class.
 */
class: ClassName, 
/**
 * The kind of identifier.
 */
identifier: IdentifierName | null, };

/**
 * What a person confirms about the tables, in one step.
 */
export type ConfirmInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The copy that gets the columns.
 */
copy: string | null, 
/**
 * Who the rows of tables are about.
 */
people: Array<ConfirmWho>, 
/**
 * What columns say.
 */
columns: Array<ConfirmColumn>, 
/**
 * The calculations of tables.
 */
links: Array<ConfirmLinks>, };

/**
 * The calculations of a table.
 */
export type ConfirmLinks = { 
/**
 * The table.
 */
table: string, 
/**
 * All of them. The earlier ones go away.
 */
links: Array<LinkName>, };

/**
 * Who the rows of a table are about.
 */
export type ConfirmWho = { 
/**
 * The table.
 */
table: string, 
/**
 * The person.
 */
who: WhoName, };

/**
 * What happens with rows that say something else than the table that a step makes.
 */
export type ConflictChoice = "mostCommon" | "last" | "setAside";

/**
 * Why a server cannot be used.
 */
export type ConnectionProblem = "name" | "environment" | "noComputer" | "noServer" | "noAnswer" | "notPostgres" | "noTls" | "authority" | "otherComputer" | "certificate" | "authorityFile" | "login" | "notAllowed" | "noDatabase" | "busy" | "tooOld" | "encoding" | "readOnly" | "noSchema" | "noSchemaRight" | "noCreateRight" | "noTemporaryRight";

/**
 * A copy in the list.
 */
export type CopyCard = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Who receives it.
 */
receiver: ReceiverName, };

/**
 * Cells for another program.
 */
export type CopyCellsInput = { 
/**
 * The cells.
 */
cells: TablePageInput, 
/**
 * True to start with the names of the columns.
 */
names: boolean, };

/**
 * One change of a copy.
 */
export type CopyChange = { "type": "rename", 
/**
 * The new name.
 */
name: string, } | { "type": "receiver", 
/**
 * The new receiver.
 */
receiver: ReceiverName, } | { "type": "group", 
/**
 * People.
 */
group: number, } | { "type": "language", 
/**
 * The new language.
 */
language: Language, } | { "type": "leaveOut", 
/**
 * True when they leave.
 */
leaves: boolean, } | { "type": "key", 
/**
 * Which one.
 */
key: CopyKeyChoice, } | { "type": "kind", 
/**
 * The kind.
 */
kind: DestinationKind, } | { "type": "methods", 
/**
 * The columns.
 */
columns: Array<MethodInput>, };

/**
 * How the save of a copy ended.
 */
export type CopyEnd = { "type": "saved", } | { "type": "waits", } | { "type": "blocked", 
/**
 * What.
 */
blocks: Array<BlockView>, } | { "type": "worse", } | { "type": "original", } | { "type": "shared", } | { "type": "failed", 
/**
 * Why.
 */
problem: Problem, };

/**
 * A copy, with the decisions that the person saw.
 */
export type CopyIdInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The copy.
 */
copy: string, };

/**
 * A project of the list, and a name for its copy.
 */
export type CopyInput = { 
/**
 * The name of its folder.
 */
key: string, 
/**
 * The name of the copy.
 */
name: string, };

/**
 * The secret that a copy gets.
 */
export type CopyKeyChoice = { "type": "new", } | { "type": "once", } | { "type": "same", 
/**
 * The other copy.
 */
copy: string, };

/**
 * The secret of a copy.
 */
export type CopyKeyView = { "type": "kept", 
/**
 * Copies that were written with it.
 */
copies: number, 
/**
 * The names of the other copies of the project that use it.
 */
shared: Array<string>, } | { "type": "once", } | { "type": "missing", };

/**
 * A place for a copy.
 */
export type CopyPlaceInput = { 
/**
 * The copy.
 */
copy: string, 
/**
 * The file or the folder.
 */
path: string, };

/**
 * A server for a copy.
 */
export type CopyServerInput = { 
/**
 * The copy.
 */
copy: string, 
/**
 * The server.
 */
server: ServerInput, };

/**
 * The settings of a copy.
 */
export type CopyView = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Who receives it.
 */
receiver: ReceiverName, 
/**
 * The smallest group.
 */
group: number, 
/**
 * The group that the app offers for this receiver.
 */
offered: number, 
/**
 * The language of invented values.
 */
language: Language, 
/**
 * True when the people of small groups are not in the copy.
 */
leavesOut: boolean, 
/**
 * Its secret.
 */
key: CopyKeyView, 
/**
 * What it makes.
 */
kind: DestinationKind, 
/**
 * The file, the folder or the server. Nothing when a server is not chosen yet.
 */
place: string | null, 
/**
 * The server, when it goes to one.
 */
server: ServerView | null, 
/**
 * True when a person saved it before.
 */
accepted: boolean, };

/**
 * Where the rows of a table ended. The parts are together the rows that were read.
 */
export type Count = { 
/**
 * All rows.
 */
read: number, 
/**
 * Rows of the files that are in the result.
 */
saved: number, 
/**
 * Rows that became one with another row.
 */
joined: number, 
/**
 * Rows that wait for a person.
 */
setAside: number, 
/**
 * Rows that are not wanted.
 */
removed: number, 
/**
 * Rows of the result. One row of a file can become several, and several can become one.
 */
rows: number, 
/**
 * Rows of the result that no file has: their key was needed by another table.
 */
added: number, };

/**
 * How a date is written.
 */
export type DateFormat = "yearFirst" | "dayFirst" | "monthFirst" | "named" | "serial";

/**
 * The days of a schedule.
 */
export type DaysView = { "type": "every" } | { "type": "week", 
/**
 * The day.
 */
day: WeekdayView, } | { "type": "month", 
/**
 * The day.
 */
day: number, };

/**
 * Something that a run needs from a person.
 */
export type DecisionView = { "type": "questions", 
/**
 * How many.
 */
count: number, } | { "type": "file", 
/**
 * The file.
 */
source: string, 
/**
 * Why.
 */
problem: Problem, } | { "type": "server", 
/**
 * The source.
 */
source: string, 
/**
 * Why.
 */
problem: Problem, } | { "type": "letters", 
/**
 * The file.
 */
source: string, 
/**
 * True when some letters are damaged.
 */
damaged: boolean, } | { "type": "noTable", 
/**
 * The table of the file.
 */
area: string, } | { "type": "unclear", 
/**
 * The table of the file.
 */
area: string, } | { "type": "noColumns", 
/**
 * The table of the file.
 */
area: string, 
/**
 * The names of the columns.
 */
columns: Array<string>, 
/**
 * A new column that can be one of the missing ones. Only a person can say it.
 */
same: SameView | null, 
/**
 * True when a person can accept that the file does not have them.
 */
canMiss: boolean, } | { "type": "newColumns", 
/**
 * The table of the file.
 */
area: string, 
/**
 * The headers of the new columns.
 */
columns: Array<string>, 
/**
 * The header of a column that becomes rows.
 */
beside: string, 
/**
 * Some values of the first new one.
 */
examples: Array<string>, } | { "type": "fewRows", 
/**
 * The table of the file.
 */
area: string, 
/**
 * The rows of the last time.
 */
before: number, 
/**
 * The rows now.
 */
now: number, } | { "type": "rowsOutside", 
/**
 * The table of the file.
 */
area: string, 
/**
 * The rows of the last time.
 */
before: number, 
/**
 * The rows now.
 */
now: number, } | { "type": "moreTables", 
/**
 * The table of the file that the project has.
 */
area: string, 
/**
 * The tables of the last time.
 */
before: number, 
/**
 * The tables now.
 */
now: number, } | { "type": "moreSheets", 
/**
 * The file, or the folder.
 */
source: string, 
/**
 * Their names.
 */
names: Array<string>, } | { "type": "noFit", 
/**
 * The table of the file. `null` when the rows of several files are in question.
 */
area: string | null, 
/**
 * The table of the project.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * The rows of the last time.
 */
before: PortionView, 
/**
 * The rows now.
 */
now: PortionView, 
/**
 * Some of the values, when the step is about one value.
 */
examples: Array<string>, 
/**
 * What "yes" does with these values from now on. `null` when no type reads all of them in only one way.
 */
more: MoreView | null, } | { "type": "fewSaved", 
/**
 * The table of the file. `null` when the rows of several files are in question.
 */
area: string | null, 
/**
 * The table of the project.
 */
table: string, 
/**
 * What arrived the last time.
 */
before: PortionView, 
/**
 * What arrives now.
 */
now: PortionView, } | { "type": "noPartner", 
/**
 * The table of the rows.
 */
table: string, 
/**
 * The relation.
 */
relation: string, 
/**
 * How many.
 */
rows: number, 
/**
 * Some of the values that the other table does not have.
 */
examples: Array<string>, } | { "type": "fewPartners", 
/**
 * The table of the file. `null` when the rows of several files are in question.
 */
area: string | null, 
/**
 * The table of the rows.
 */
table: string, 
/**
 * The relation.
 */
relation: string, 
/**
 * Rows without a partner the last time.
 */
before: PortionView, 
/**
 * Rows without a partner now.
 */
now: PortionView, 
/**
 * Some of the values that the other table does not have.
 */
examples: Array<string>, } | { "type": "otherWay", 
/**
 * The table of the file.
 */
area: string, 
/**
 * The table of the project.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * True when the column can be read the other way from now on.
 */
canTurn: boolean, } | { "type": "otherLook", 
/**
 * The table of the file.
 */
area: string, 
/**
 * The table of the project.
 */
table: string, 
/**
 * The names of the columns.
 */
columns: Array<string>, 
/**
 * What is different.
 */
why: LookView, 
/**
 * True when the column can be read the other way from now on.
 */
canTurn: boolean, } | { "type": "rows", 
/**
 * The table of the file.
 */
area: string, 
/**
 * What the rows can be.
 */
doubts: Array<AreaDoubt>, } | { "type": "inFolder", 
/**
 * The folder.
 */
source: string, 
/**
 * The name of the file.
 */
name: string, 
/**
 * True when no run used a file with this name before.
 */
isNew: boolean, 
/**
 * True when the run can go on without the file.
 */
canLeaveOut: boolean, 
/**
 * True when the run can go on with the file as it is.
 */
canAccept: boolean, 
/**
 * The question.
 */
why: DecisionView, } | { "type": "filesGone", 
/**
 * The folder.
 */
source: string, 
/**
 * Their names.
 */
names: Array<string>, } | { "type": "misfits", 
/**
 * The table.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * Rows with such a value.
 */
rows: number, } | { "type": "rule", 
/**
 * The table.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * Rows that do not pass.
 */
rows: number, } | { "type": "key", 
/**
 * The table.
 */
table: string, 
/**
 * How many.
 */
rows: number, } | { "type": "notUnique", 
/**
 * The table of the step.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * Rows of the other table with the key of another one.
 */
rows: number, } | { "type": "several", 
/**
 * The table of the step.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * How many.
 */
rows: number, } | { "type": "conflicts", 
/**
 * The table of the step.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * The columns of the key, in the table of the step.
 */
key: Array<string>, 
/**
 * Rows that say something else.
 */
rows: number, 
/**
 * Rows without a value that another row of the key has.
 */
filled: number, } | { "type": "resultTooLarge", 
/**
 * The table of the step.
 */
table: string, 
/**
 * The step.
 */
step: string, } | { "type": "longNumbers", 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, 
/**
 * Other columns with the same change.
 */
more: number, } | { "type": "structure", 
/**
 * The table, or nothing when the database has other tables.
 */
table: string | null, 
/**
 * A column with longer numbers than the database can keep exact.
 */
longer: string | null, } | { "type": "otherValues", 
/**
 * The table.
 */
table: string, 
/**
 * How many rows.
 */
rows: number, 
/**
 * One cell of each of the first ones.
 */
examples: Array<DifferenceView>, } | { "type": "blankValues", 
/**
 * The table.
 */
table: string, 
/**
 * How many rows.
 */
rows: number, 
/**
 * The first of these cells.
 */
examples: Array<DifferenceView>, } | { "type": "overwrites", 
/**
 * The table.
 */
table: string, 
/**
 * How many rows.
 */
rows: number, } | { "type": "rowsThere", 
/**
 * The table.
 */
table: string, 
/**
 * The file, or its folder.
 */
source: string, 
/**
 * The name of the file in its folder.
 */
name: string | null, 
/**
 * The rows that the file gives.
 */
rows: number, 
/**
 * How many of them the database has.
 */
there: number, 
/**
 * True when the file was saved before, and it gave other rows then.
 */
wasLoaded: boolean, 
/**
 * True when a person can add all of them, also the ones that are there.
 */
canRepeat: boolean, } | { "type": "needsKey", 
/**
 * The table.
 */
table: string, } | { "type": "others", 
/**
 * These things.
 */
things: Array<OtherView>, } | { "type": "nameTaken", 
/**
 * The name.
 */
name: string, } | { "type": "inTheWay", 
/**
 * These things.
 */
things: Array<OtherView>, } | { "type": "rowsInUse", 
/**
 * The name of the table of other people.
 */
name: string, 
/**
 * Its rows, when the user of the connection can read them.
 */
rows: number | null, } | { "type": "zeroByte", 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, } | { "type": "notInExcel", 
/**
 * The table.
 */
table: string, 
/**
 * Why not.
 */
why: ExcelLimit, 
/**
 * The column with a text that is too long.
 */
column: string | null, } | { "type": "strangeFile", 
/**
 * Its name.
 */
name: string, } | { "type": "destination", 
/**
 * True when this project wrote it, and somebody changed it after that.
 */
changed: boolean, 
/**
 * True when only the tables of this project change.
 */
othersStay: boolean, };

/**
 * What a run makes.
 */
export type DestinationKind = "sqlite" | "excel" | "csv" | "parquet" | "postgres";

/**
 * Why a database cannot be saved.
 */
export type DestinationProblem = "no_folder" | "not_a_database" | "occupied" | "in_use" | "changed" | "denied" | "is_source" | "write";

/**
 * The page that says what the saved tables are.
 */
export type DictionaryView = { "type": "written", 
/**
 * The name of its file.
 */
name: string, 
/**
 * Its folder, when it is not with the tables because they are on a server.
 */
folder: string | null, } | { "type": "failed", };

/**
 * A cell that is not the same in the database and in the files.
 */
export type DifferenceView = { 
/**
 * The values that name its row.
 */
key: Array<NamedCell>, 
/**
 * The column of the cell.
 */
column: string, 
/**
 * Its value in the database.
 */
database: string | null, 
/**
 * Its value in the files.
 */
files: string | null, };

/**
 * A command without an answer.
 */
export type Done = Record<symbol, never>;

/**
 * A file that is not in the project yet.
 */
export type DraftCard = { 
/**
 * Its number.
 */
id: number, 
/**
 * The name of the file.
 */
name: string, 
/**
 * True when the app still works on it.
 */
busy: boolean, 
/**
 * Why it cannot be used.
 */
problem: Problem | null, };

/**
 * What a person says about a file.
 */
export type DraftChange = { "type": "again", } | { "type": "text", 
/**
 * The letters.
 */
encoding: Encoding, 
/**
 * The separator, or nothing when each row has one value.
 */
separator: string | null, } | { "type": "start", 
/**
 * The sheet.
 */
sheet: string | null, 
/**
 * The place.
 */
start: TableStart, } | { "type": "answer", 
/**
 * The place of the table in the draft.
 */
table: number, 
/**
 * The question.
 */
doubt: AreaDoubt, 
/**
 * What happens with the rows. Questions about something else do not use it.
 */
choice: RowChoice, } | { "type": "file", 
/**
 * Its name.
 */
name: string, 
/**
 * True to use it.
 */
uses: boolean, };

/**
 * A change of how a file is read.
 */
export type DraftChangeInput = { 
/**
 * The draft.
 */
draft: number, 
/**
 * The change.
 */
change: DraftChange, };

/**
 * A column that was found in a file.
 */
export type DraftColumnView = { 
/**
 * Its header.
 */
name: string, 
/**
 * Its place in the file, from 0.
 */
place: number, 
/**
 * The type that the app proposes.
 */
reading: Reading, 
/**
 * Some of its values.
 */
examples: Array<string>, 
/**
 * What the app asks about it.
 */
asks: Array<ColumnAsk>, 
/**
 * What a person should know about it.
 */
notices: Array<ColumnNotice>, };

/**
 * What happens with a file of a folder.
 */
export type DraftFileState = { "type": "used" } | { "type": "repeats", 
/**
 * The name of the other file.
 */
name: string, } | { "type": "already", 
/**
 * The name of the source.
 */
name: string, } | { "type": "out" } | { "type": "unreadable", 
/**
 * The reason.
 */
why: FileProblem, } | { "type": "otherKind" } | { "type": "letters" } | { "type": "noTable" } | { "type": "unclear" } | { "type": "otherWay", 
/**
 * The columns.
 */
columns: Array<string>, };

/**
 * A file of a folder.
 */
export type DraftFileView = { 
/**
 * Its name.
 */
name: string, 
/**
 * What happens with it.
 */
state: DraftFileState, 
/**
 * The rows of its tables.
 */
rows: number, 
/**
 * Rows with text that belong to no table.
 */
outside: number, 
/**
 * Tables that nobody takes.
 */
others: number, 
/**
 * Columns that it does not have.
 */
lacks: Array<string>, 
/**
 * Columns that only this file has. Nobody takes them.
 */
more: Array<string>, };

/**
 * The files of a folder that is not in the project yet.
 */
export type DraftFolderView = { 
/**
 * The files that the app can read.
 */
files: Array<DraftFileView>, 
/**
 * How many files have another ending.
 */
others: number, 
/**
 * How many files have a name that the app cannot write.
 */
unnamed: number, 
/**
 * The name of the file that the columns come from.
 */
model: string | null, 
/**
 * The name of the column with the name of the file, when the project has one.
 */
column: string | null, 
/**
 * True when the names of the files say something about the rows, such as a month.
 */
telling: boolean, };

/**
 * A draft.
 */
export type DraftId = { 
/**
 * Its number.
 */
draft: number, };

/**
 * A table that was found in a file.
 */
export type DraftTableView = { 
/**
 * Its sheet.
 */
sheet: string | null, 
/**
 * First and last row of the header.
 */
header: [number, number] | null, 
/**
 * First and last row of the data.
 */
rows: [number, number], 
/**
 * The number of its rows.
 */
count: number, 
/**
 * Its columns.
 */
columns: Array<DraftColumnView>, 
/**
 * What the app asks about how it is read.
 */
open: Array<AreaDoubt>, 
/**
 * The decisions about its rows.
 */
choices: RowChoices, 
/**
 * Rows that the spreadsheet hides.
 */
hiddenRows: number, 
/**
 * Totals and repeated headers, which are always removed.
 */
totals: number, 
/**
 * Rows that look like totals.
 */
doubtfulTotals: number, 
/**
 * Rows with only one cell.
 */
singleCells: number, 
/**
 * Tables of the project with similar columns, the best one first.
 */
similar: Array<SimilarTable>, };

/**
 * A file before it is in the project.
 */
export type DraftView = { 
/**
 * Its number.
 */
id: number, 
/**
 * The name of the file.
 */
name: string, 
/**
 * True when the app still works on it.
 */
busy: boolean, 
/**
 * Why it cannot be used.
 */
problem: Problem | null, 
/**
 * The file of the project that it reads again, and whose place it takes.
 */
again: string | null, 
/**
 * The name of a file of the project with the same content.
 */
already: string | null, 
/**
 * How it is read.
 */
format: Format | null, 
/**
 * Its sheets. A text file has one without a name.
 */
sheets: Array<SheetView>, 
/**
 * The tables that were found.
 */
tables: Array<DraftTableView>, 
/**
 * The tables that the app would add, with their names.
 */
proposed: Array<ChosenTable>, 
/**
 * What a database has and nobody reads.
 */
leftOut: Array<LeftOutView>, 
/**
 * The files, when it is a folder.
 */
folder: DraftFolderView | null, };

/**
 * The letters of a text file.
 */
export type Encoding = "utf8" | "utf16Le" | "utf16Be" | "windows1252" | "windows1250" | "dos850" | "macintosh";

/**
 * The values that prove how a column is written.
 */
export type Evidence = { "type": "dayFirst", 
/**
 * How many.
 */
rows: number, } | { "type": "monthFirst", 
/**
 * How many.
 */
rows: number, } | { "type": "bothOrders", 
/**
 * Dates that need the day first.
 */
day: number, 
/**
 * Dates that need the month first.
 */
month: number, } | { "type": "twoWays", 
/**
 * How many.
 */
rows: number, } | { "type": "point", 
/**
 * How many.
 */
rows: number, } | { "type": "comma", 
/**
 * How many.
 */
rows: number, } | { "type": "bothMarks", 
/**
 * Numbers that need the point.
 */
point: number, 
/**
 * Numbers that need the comma.
 */
comma: number, } | { "type": "groups", 
/**
 * How many.
 */
rows: number, } | { "type": "leadingZeros", 
/**
 * How many.
 */
rows: number, };

/**
 * A name for a project, and the language of its example files.
 */
export type ExampleInput = { 
/**
 * The name.
 */
name: string, 
/**
 * The language.
 */
language: Language, };

/**
 * What a workbook cannot have.
 */
export type ExcelLimit = "name" | "sameName" | "rows" | "columns" | "cell";

/**
 * An export.
 */
export type ExportPipelineInput = { 
/**
 * The folder. Without it, the folder of the last export.
 */
path: string | null, 
/**
 * The language of the person. A new folder speaks it.
 */
language: Language, 
/**
 * Which recipe stays, when both changed.
 */
keep: PipelineSide | null, };

/**
 * Something that some values of a column have.
 */
export type Feature = "negative" | "timed" | "afternoon" | "accented";

/**
 * What a new row says about the rows of its group.
 */
export type FigureInput = { 
/**
 * What it says.
 */
what: Summary, 
/**
 * The column that it speaks about. Only a number of rows has none.
 */
column: string | null, 
/**
 * The name of the new column.
 */
name: string, };

/**
 * A file that a person chose.
 */
export type FilePath = { 
/**
 * Its place.
 */
path: string, };

/**
 * Files to add.
 */
export type FilePaths = { 
/**
 * Their places.
 */
paths: Array<string>, };

/**
 * What is wrong with a source file.
 */
export type FileProblem = "unreadable" | "gone" | "locked" | "changed" | "no_table" | "broken" | "too_large" | "too_many" | "password" | "unsupported";

/**
 * A file of a folder of the project.
 */
export type FileView = { 
/**
 * Its name.
 */
name: string, 
/**
 * The rows of its tables.
 */
rows: number, 
/**
 * True when the project leaves it out.
 */
out: boolean, };

/**
 * A run of the folder.
 */
export type FolderRunView = { 
/**
 * The protected copy that the run made, or nothing for the database.
 */
copy: string | null, 
/**
 * The run.
 */
run: RunView, };

/**
 * How a file is read.
 */
export type Format = { "type": "text", 
/**
 * Its letters.
 */
encoding: Encoding, 
/**
 * The separator, or nothing when each row has one value.
 */
separator: string | null, } | { "type": "book", } | { "type": "database", } | { "type": "json", };

/**
 * What is wrong with a formula.
 */
export type FormulaFault = { "type": "empty" } | { "type": "sign" } | { "type": "unfinished" } | { "type": "missing" } | { "type": "open" } | { "type": "unexpected" } | { "type": "comma" } | { "type": "unknownFunction" } | { "type": "unknownColumn" } | { "type": "unclear" } | { "type": "parts", 
/**
 * The least.
 */
least: number, 
/**
 * The most.
 */
most: number, } | { "type": "type", 
/**
 * What it must be.
 */
needs: FormulaNeed, 
/**
 * What it is, or nothing for a missing value.
 */
has: ColumnKind | null, } | { "type": "digits" } | { "type": "tooLarge" };

/**
 * What a part of a formula must be.
 */
export type FormulaNeed = { "type": "number" } | { "type": "whole" } | { "type": "text" } | { "type": "day" } | { "type": "truth" } | { "type": "order" } | { "type": "written" } | { "type": "same", 
/**
 * The type.
 */
kind: ColumnKind, };

/**
 * Rows that a tried step takes.
 */
export type GoneRows = { 
/**
 * Rows that it removes.
 */
removed: number, 
/**
 * Rows that would wait for a person.
 */
setAside: number, };

/**
 * What a column seems to say.
 */
export type GuessView = { 
/**
 * The class.
 */
class: ClassName, 
/**
 * The kind of identifier.
 */
identifier: IdentifierName | null, 
/**
 * Why.
 */
reason: ReasonName, 
/**
 * What the app offers to do.
 */
method: MethodName, };

/**
 * A calculation that the rows show.
 */
export type GuessedLink = { 
/**
 * The calculation.
 */
link: LinkName, 
/**
 * The rows where it is true.
 */
right: number, 
/**
 * The rows that were looked at.
 */
of: number, };

/**
 * A program of the person that talks to a language model with the account of the person.
 */
export type HelperAgent = "claude" | "codex" | "antigravity" | "other";

/**
 * An answer of a model about a table.
 */
export type HelperAnswerInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The table.
 */
table: string, 
/**
 * What the person asked. A value in a step must be in these words.
 */
words: string, 
/**
 * The answer, as the model wrote it.
 */
answer: string, };

/**
 * What an answer proposes. Nothing of it is a decision.
 */
export type HelperAnswerView = { 
/**
 * The steps in their order. Empty when the answer is refused, and when the model found no step.
 */
steps: Array<HelperStep>, 
/**
 * Why the answer is refused.
 */
refused: HelperRefusal | null, 
/**
 * The step that is the reason, counted from one, when the reason is one step.
 */
step: number | null, };

/**
 * A request to the model of the way.
 */
export type HelperAskInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The table.
 */
table: string, 
/**
 * What the person asked.
 */
words: string, 
/**
 * False to send no name of a column.
 */
names: boolean, 
/**
 * The text that the person saw. Only this text is sent, and only when it is still the text of the table.
 */
shown: string, };

/**
 * The form of the request that a service understands.
 */
export type HelperForm = "anthropic" | "openAi";

/**
 * A key for the service of the way.
 */
export type HelperKeyInput = { 
/**
 * The key, or nothing to forget the one that this computer keeps.
 */
key: string | null, };

/**
 * Why a model gave no answer. It never has a text of the service.
 */
export type HelperProblem = "off" | "address" | "notLocal" | "model" | "noKey" | "unreachable" | "slow" | "key" | "notFound" | "limit" | "busy" | "refused" | "answer" | "declined" | "cutShort" | "command" | "noProgram" | "script" | "signedOut" | "failed" | "tools";

/**
 * Why an answer is not used. No part of the answer is in it.
 */
export type HelperRefusal = "notJson" | "notSteps" | "tooMany" | "unknownStep" | "notAllowed" | "badName" | "badValue" | "doesNotFit";

/**
 * One step of an answer that passed every check.
 */
export type HelperStep = { 
/**
 * The step as a person would write it when every step before it is accepted. It only says what waits.
 */
seen: StepInput, 
/**
 * The step as the model wrote it. It still names the columns of earlier steps, because a column only gets its
 * id when the person accepts the step that makes it.
 */
text: string, };

/**
 * A proposed step that a person wants to look at now.
 */
export type HelperStepInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The table.
 */
table: string, 
/**
 * What the person asked. A value in the step must be in these words.
 */
words: string, 
/**
 * The step as the model wrote it.
 */
text: string, };

/**
 * A proposed step for the table as it is now, or why it cannot open.
 */
export type HelperStepView = { 
/**
 * The step as a person would write it.
 */
step: StepInput | null, 
/**
 * Why the step cannot open. A step that needs a column of a step that the person did not accept does not fit.
 */
refused: HelperRefusal | null, };

/**
 * What a person wants to ask about a table.
 */
export type HelperTextInput = { 
/**
 * The table.
 */
table: string, 
/**
 * What the person asks, in their words.
 */
words: string, 
/**
 * False when the names of the columns stay on the computer.
 */
names: boolean, };

/**
 * The exact text that a model would get.
 */
export type HelperTextView = { 
/**
 * False while the app still looks at the columns.
 */
ready: boolean, 
/**
 * The text.
 */
text: string, 
/**
 * The names of columns that look like a value, and that the text does not have for this reason.
 */
hidden: number, 
/**
 * The columns that the text does not describe, because the table has too many.
 */
leftOut: number, };

/**
 * How the app reaches a language model.
 */
export type HelperWay = { "type": "off" } | { "type": "paste" } | { "type": "service", 
/**
 * The form of the request.
 */
form: HelperForm, 
/**
 * The address of the service.
 */
address: string, 
/**
 * The name of the model.
 */
model: string, } | { "type": "local", 
/**
 * The address of the server.
 */
address: string, 
/**
 * The name of the model.
 */
model: string, } | { "type": "program", 
/**
 * The program.
 */
agent: HelperAgent, 
/**
 * The name or the complete path of the program. Empty for the usual name of a known program.
 */
command: string, 
/**
 * What starts another program as an agent. The known programs need none.
 */
arguments: Array<string>, 
/**
 * The name of the model, or empty for the one that the program chooses.
 */
model: string, };

/**
 * The way, as the settings show it.
 */
export type HelperWayView = { 
/**
 * The way.
 */
way: HelperWay, 
/**
 * True when this computer keeps a key for the address of the way.
 */
hasKey: boolean, 
/**
 * The address of the service of Anthropic.
 */
anthropic: string, 
/**
 * The address of the service of OpenAI.
 */
openAi: string, 
/**
 * The address where a server on this computer usually listens.
 */
local: string, 
/**
 * The known programs that this computer has.
 */
programs: Array<HelperAgent>, 
/**
 * Why the program of the way cannot start, when the way is a program.
 */
missing: HelperProblem | null, };

/**
 * The kind of an identifier.
 */
export type IdentifierName = "curp" | "rfc" | "nss" | "clabe" | "iban" | "card" | "email" | "phone" | "ip" | "coordinates" | "name" | "firstName" | "surname" | "company" | "address" | "code";

/**
 * The row that stays when more than one says the same.
 */
export type Kept = { "type": "first", } | { "type": "last", } | { "type": "largest", 
/**
 * The column of the value.
 */
column: string, } | { "type": "smallest", 
/**
 * The column of the value.
 */
column: string, };

/**
 * What names each row of a table.
 */
export type KeyChoice = { "type": "columns", 
/**
 * The columns.
 */
columns: Array<string>, } | { "type": "generated", 
/**
 * The name of its column.
 */
name: string, };

/**
 * A key.
 */
export type KeyView = { "type": "columns", 
/**
 * The columns.
 */
columns: Array<string>, } | { "type": "generated", 
/**
 * The name of its column, when it is decided.
 */
name: string | null, };

/**
 * A value of a column that becomes a column.
 */
export type LabelInput = { 
/**
 * The value, as the program writes it.
 */
text: string, 
/**
 * The name of the new column.
 */
name: string, };

/**
 * The language of the interface.
 */
export type Language = "en" | "es";

/**
 * A part of a database that nobody reads.
 */
export type LeftOutView = { 
/**
 * The table.
 */
table: string, 
/**
 * The column, or nothing when it is the complete table.
 */
column: string | null, 
/**
 * Why.
 */
why: WhyOut, };

/**
 * The licenses, as the settings show them.
 */
export type LicensesView = { 
/**
 * The text of the licenses. A program that was not installed from a package has none.
 */
text: string | null, };

/**
 * A number that is calculated from others of its row.
 */
export type LinkName = { 
/**
 * The result.
 */
result: string, 
/**
 * Where it comes from.
 */
parts: Array<string>, 
/**
 * True for a product, false for a sum.
 */
product: boolean, };

/**
 * How the values of a column are written now, and were not before.
 */
export type LookView = { "type": "written", 
/**
 * The form of the last time, for example `A00000`.
 */
before: string, 
/**
 * A value of the file.
 */
example: string, } | { "type": "zeros", 
/**
 * True when they had zeros before.
 */
areGone: boolean, 
/**
 * A value of the file.
 */
example: string, } | { "type": "noMark", 
/**
 * A value of the file.
 */
example: string, } | { "type": "dates", 
/**
 * In how many months the dates are now.
 */
now: number, 
/**
 * In how many months they are with the day and the month the other way round.
 */
turned: number, } | { "type": "years", 
/**
 * The first and the last year until now, without a few strange ones.
 */
before: [number, number], 
/**
 * The first and the last year of the file.
 */
now: [number, number], } | { "type": "size", 
/**
 * True when they are larger now.
 */
isLarger: boolean, 
/**
 * A value of the file, as it is saved.
 */
example: string, } | { "type": "words", 
/**
 * A value of the file.
 */
example: string, } | { "type": "empty" } | { "type": "lost", 
/**
 * What it is.
 */
feature: Feature, } | { "type": "broken", 
/**
 * A value of the file.
 */
example: string, } | { "type": "rewritten", 
/**
 * A value of the file.
 */
example: string, };

/**
 * A column that a tried step makes.
 */
export type MadeColumn = { 
/**
 * The column.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * The type that the app proposes.
 */
to: Reading, 
/**
 * True when the app is not sure and will ask.
 */
open: boolean, };

/**
 * The names of the columns that the app makes for the lists of a file.
 */
export type MadeNames = { 
/**
 * What names a row.
 */
id: string, 
/**
 * The place of a row in its list.
 */
place: string, 
/**
 * A value that is alone in a list.
 */
value: string, };

/**
 * The mark between a number and its decimals.
 */
export type Mark = "point" | "comma";

/**
 * A column of the table and the one of the other table that says the same.
 */
export type MatchInput = { 
/**
 * The column of the table.
 */
own: string, 
/**
 * The column of the other table.
 */
other: string, };

/**
 * What a copy does with a column.
 */
export type MethodInput = { 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, 
/**
 * The method.
 */
method: MethodName, };

/**
 * What a copy does with a column.
 */
export type MethodName = { "type": "keep", } | { "type": "remove", } | { "type": "token", } | { "type": "invented", } | { "type": "period", 
/**
 * The time.
 */
to: PeriodName, } | { "type": "range", 
/**
 * The size of a group.
 */
size: string, 
/**
 * Lower numbers become this one.
 */
least: string | null, 
/**
 * Higher numbers become this one.
 */
most: string | null, } | { "type": "start", 
/**
 * How many.
 */
letters: number, } | { "type": "common", } | { "type": "moveDates", } | { "type": "changeAmounts", } | { "type": "exchange", };

/**
 * What happens with values that do not fit a type.
 */
export type Misfits = "setAside" | "empty" | "stop";

/**
 * The step with the words for a missing value.
 */
export type MissingStep = { 
/**
 * Its id.
 */
id: string, 
/**
 * True while nobody confirmed it.
 */
open: boolean, 
/**
 * The words, or nothing when they are not on this computer.
 */
words: Array<string> | null, };

/**
 * A value that did not fit, and what it becomes when the column reads such values too.
 */
export type MoreView = { 
/**
 * The value in the file.
 */
example: string, 
/**
 * The value in the table, as the engine writes it.
 */
value: string, 
/**
 * The type of the column then.
 */
kind: ColumnKind, };

/**
 * The value of a column that names a row.
 */
export type NamedCell = { 
/**
 * The column.
 */
column: string, 
/**
 * The value.
 */
value: string, };

/**
 * A command without an input.
 */
export type Nothing = Record<symbol, never>;

/**
 * A step that a person opens to change it.
 */
export type OpenStepInput = { 
/**
 * The table.
 */
table: string, 
/**
 * The step.
 */
step: string, 
/**
 * The language for the words of a formula.
 */
language: Language, };

/**
 * The complete cell that a person changes.
 */
export type OpenedCell = { 
/**
 * The text to change, in the form of the column.
 */
text: string, 
/**
 * The text that the steps have there. A repair sends it back, so it never changes another value.
 */
from: string, 
/**
 * How the file stored it.
 */
stored: string, };

/**
 * Another spelling of a value.
 */
export type OtherSpelling = { 
/**
 * The value.
 */
text: string, 
/**
 * The number of its cells.
 */
cells: number, 
/**
 * Why it looks like the main one.
 */
alike: Alike, };

/**
 * Something that other people made in the database and that does not fit the new tables.
 */
export type OtherView = { 
/**
 * What it is.
 */
kind: ThingKind, 
/**
 * Its name.
 */
name: string, 
/**
 * True when it goes away. Otherwise it stays, and does not work as before.
 */
isLost: boolean, };

/**
 * What happens with rows that have other values in the database.
 */
export type OthersChoice = "keep" | "update";

/**
 * A cell of a table.
 */
export type PageCell = { 
/**
 * The value, or the text that does not fit. It is cut when it is very long.
 */
text: string | null, 
/**
 * What it is, or nothing while the app still calculates it.
 */
state: CellState | null, 
/**
 * What it was before the step that a person tries, when the step changes it.
 */
before: CellBefore | null, };

/**
 * A row of a table.
 */
export type PageRow = { 
/**
 * The place of its file in the table, from 0.
 */
part: number, 
/**
 * Its number in the file.
 */
line: number, 
/**
 * The name of its file, when the source is a folder.
 */
file: string | null, 
/**
 * What the step that a person tries does with it.
 */
goes: RowEnd | null, 
/**
 * Its cells.
 */
cells: Array<PageCell>, };

/**
 * A value that changes.
 */
export type PairInput = { 
/**
 * The complete old value.
 */
from: string, 
/**
 * How the file stored it, or nothing for every way.
 */
stored: string | null, 
/**
 * The new value, or nothing to leave the cell empty.
 */
to: string | null, };

/**
 * What happens with rows that refer to a row of another table that is not there.
 */
export type PartnerChoice = "setAside" | "empty" | "add";

/**
 * A column, with what it says about a person and what the copy does with it.
 */
export type PeopleColumn = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Its type.
 */
kind: ColumnKind, 
/**
 * What it says, when a person confirmed it.
 */
about: AboutName | null, 
/**
 * What it seems to say.
 */
guess: GuessView | null, 
/**
 * What the copy does with it. A column without this is not in the copy.
 */
method: MethodName | null, 
/**
 * The ways that fit the column.
 */
ways: Array<WayName>, 
/**
 * The first value, for this screen only.
 */
before: string | null, 
/**
 * The same value in the copy.
 */
after: string | null, };

/**
 * A table, with what is known about its people.
 */
export type PeopleTable = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Its rows, when they were counted.
 */
rows: number | null, 
/**
 * Who the rows are about, when a person said it.
 */
who: WhoName | null, 
/**
 * Who they seem to be about.
 */
guess: WhoName | null, 
/**
 * The tables that a row of this one refers to.
 */
ways: Array<WayToPerson>, 
/**
 * Columns that are calculated from others, when a person confirmed them.
 */
links: Array<LinkName>, 
/**
 * Columns that seem to be.
 */
guessedLinks: Array<GuessedLink>, 
/**
 * Its columns.
 */
columns: Array<PeopleColumn>, };

/**
 * The length of a period.
 */
export type PeriodName = "month" | "quarter" | "year" | "fiveYears" | "tenYears";

/**
 * An answer to the open question of the folder.
 */
export type PipelineAnswerInput = { 
/**
 * The word of the answer, one of the list of the question.
 */
word: string, 
/**
 * The mark of the question that the person saw. Another question does not get this answer.
 */
question: string, 
/**
 * The language of the person.
 */
language: Language, };

/**
 * The language of the sentences.
 */
export type PipelineInput = { 
/**
 * The language of the person.
 */
language: Language, };

/**
 * Which recipe stays, when the folder has an answer and the project changed too.
 */
export type PipelineSide = "folder" | "app";

/**
 * How the folder and the project stand to each other.
 */
export type PipelineState = "none" | "gone" | "problem" | "current" | "behind" | "answered" | "both";

/**
 * The folder that runs the project without the app.
 */
export type PipelineView = { 
/**
 * The folder, as a person writes it.
 */
folder: string | null, 
/**
 * How it stands to the project.
 */
state: PipelineState, 
/**
 * Why the folder cannot be used, or why the last action did not work.
 */
problem: string | null, 
/**
 * What the last answer did.
 */
said: string | null, 
/**
 * The passwords and keys that the settings name.
 */
secrets: Array<SecretView>, 
/**
 * The open question.
 */
question: QuestionView | null, 
/**
 * Where the window for a new folder starts: beside the database when it is a file.
 */
proposed: string, 
/**
 * The answers of the terminal that the project does not have yet.
 */
taken: Array<TakenView>, 
/**
 * The name of the page of instructions in the folder.
 */
page: string | null, 
/**
 * The last runs of the folder, with the newest first. They also happen while the app is closed.
 */
runs: Array<FolderRunView>, };

/**
 * A new place for a file.
 */
export type PlaceInput = { 
/**
 * The file.
 */
source: string, 
/**
 * Its place.
 */
path: string, };

/**
 * Where the tables of a source are now, when they are on a server.
 */
export type PlaceServerInput = { 
/**
 * The source.
 */
source: string, 
/**
 * The server.
 */
server: ServerInput, };

/**
 * A part of some rows.
 */
export type PortionView = { 
/**
 * The rows of the part.
 */
rows: number, 
/**
 * All rows.
 */
of: number, };

/**
 * Why a command did not work. It never has values, names or paths.
 */
export type Problem = { "code": "request" } | { "code": "nothing_open" } | { "code": "stale" } | { "code": "not_there" } | { "code": "damaged" } | { "code": "newer" } | { "code": "changed_outside" } | { "code": "in_use" } | { "code": "disk_full" } | { "code": "folder" } | { "code": "schedule" } | { "code": "does_not_fit" } | { "code": "name_taken" } | { "code": "needs_header" } | { "code": "unclear_table" } | { "code": "needs_values" } | { "code": "bad_value" } | { "code": "file", 
/**
 * Which one.
 */
why: FileProblem, } | { "code": "formula", 
/**
 * Where the wrong part starts, as the interface counts the letters.
 */
from: number, 
/**
 * Where it ends.
 */
to: number, 
/**
 * What is wrong.
 */
why: FormulaFault, } | { "code": "destination", 
/**
 * Why.
 */
why: DestinationProblem, } | { "code": "connection", 
/**
 * Why.
 */
why: ConnectionProblem, } | { "code": "helper", 
/**
 * Why.
 */
why: HelperProblem, } | { "code": "server", 
/**
 * Why.
 */
why: ServerProblem, } | { "code": "too_many" } | { "code": "result_too_large" } | { "code": "several", 
/**
 * The step.
 */
step: string, 
/**
 * How many.
 */
rows: number, } | { "code": "made_by_step" } | { "code": "too_large" } | { "code": "storage" } | { "code": "not_unique", 
/**
 * The step.
 */
step: string, 
/**
 * Rows with the key of another one.
 */
rows: number, } | { "code": "resources" } | { "code": "stopped" } | { "code": "internal" };

/**
 * A project in the list.
 */
export type ProjectCard = { 
/**
 * The name of its folder.
 */
key: string, 
/**
 * Its name.
 */
name: string, 
/**
 * When it was open the last time, in UTC.
 */
opened: string, 
/**
 * True when it is deleted and can come back.
 */
deleted: boolean, 
/**
 * The place of its recipe, when the person chose one.
 */
recipe: string | null, };

/**
 * A project of the list.
 */
export type ProjectKey = { 
/**
 * The name of its folder.
 */
key: string, };

/**
 * A name for a project.
 */
export type ProjectName = { 
/**
 * The name.
 */
name: string, };

/**
 * The open project.
 */
export type ProjectView = { 
/**
 * The name of its folder.
 */
key: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Its state.
 */
status: Status, 
/**
 * True when there is a decision to undo.
 */
canUndo: boolean, 
/**
 * True when an undone decision can come back.
 */
canRedo: boolean, 
/**
 * Its files.
 */
sources: Array<SourceView>, 
/**
 * Its tables.
 */
tables: Array<TableView>, 
/**
 * What a person can decide about the tables of the database.
 */
proposals: Array<ProposalView>, 
/**
 * Files that are not in the project yet.
 */
drafts: Array<DraftCard>, 
/**
 * The step that a person tries.
 */
trial: TrialView | null, 
/**
 * The number of open questions.
 */
questions: number, 
/**
 * Why the last work did not finish.
 */
problem: Problem | null, };

/**
 * What a proposal changes.
 */
export type ProposalKind = { "type": "same", 
/**
 * The table that disappears.
 */
table: string, 
/**
 * The table that takes its rows.
 */
into: string, } | { "type": "split", 
/**
 * The table that has them.
 */
table: string, 
/**
 * The name of the new table.
 */
name: string, 
/**
 * The column that names each thing.
 */
key: string, 
/**
 * The columns that move.
 */
columns: Array<string>, 
/**
 * Different things.
 */
things: number, 
/**
 * Rows that name a thing.
 */
rows: number, 
/**
 * Rows that say something else than most rows of the same thing.
 */
conflicts: number, 
/**
 * Rows that say something about a thing without its name.
 */
withoutKey: number, 
/**
 * Rows without a value that other rows of the same thing have.
 */
filled: number, } | { "type": "relation", 
/**
 * The table that has them.
 */
table: string, 
/**
 * The columns.
 */
columns: Array<string>, 
/**
 * The other table.
 */
to: string, 
/**
 * Different values.
 */
different: number, 
/**
 * Different values that the other table does not have.
 */
withoutPartner: number, 
/**
 * Rows with such a value.
 */
rows: number, 
/**
 * The columns with whole numbers that become texts, because the other side has texts.
 */
texts: Array<TextColumn>, };

/**
 * Something that a person can decide about the tables of the database.
 */
export type ProposalView = { 
/**
 * Its number. It stays the same while the proposal is about the same thing.
 */
number: number, 
/**
 * True when no row says something else, so "Accept all" takes it.
 */
certain: boolean, 
/**
 * What changes.
 */
what: ProposalKind, };

/**
 * An answer to proposals.
 */
export type ProposalsInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The numbers of the proposals.
 */
proposals: Array<number>, };

/**
 * How a connection is protected.
 */
export type ProtectionChoice = "checked" | "unchecked" | "off";

/**
 * The screen of protected copies.
 */
export type ProtectionView = { 
/**
 * The decisions that it shows.
 */
revision: number, 
/**
 * All copies.
 */
copies: Array<CopyCard>, 
/**
 * The copy that the person looks at.
 */
copy: CopyView | null, 
/**
 * The tables of the project.
 */
tables: Array<PeopleTable>, 
/**
 * True when what the rows say is not the one of the present decisions yet.
 */
waits: boolean, 
/**
 * True while the app searches for a better copy.
 */
searches: boolean, 
/**
 * Why the last search did not end.
 */
unfound: Problem | null, 
/**
 * Why the rows could not be read.
 */
problem: Problem | null, 
/**
 * What remains in the copy.
 */
remains: RemainsView | null, 
/**
 * What the last save of the copy said.
 */
end: CopyEnd | null, 
/**
 * True while the copy is written.
 */
saves: boolean, 
/**
 * The last saves of the copy, the newest first.
 */
runs: Array<RunView>, };

/**
 * The open question of the folder. It has names and counts, never a value.
 */
export type QuestionView = { 
/**
 * The protected copy that asked, or nothing for the database.
 */
copy: string | null, 
/**
 * The mark of the question. The answer sends it back.
 */
mark: string, 
/**
 * The question.
 */
text: string, 
/**
 * Its answers. A question without them needs a change of the project, and a new export.
 */
answers: Array<ChoiceView>, };

/**
 * A row of a file as it is.
 */
export type RawRowView = { 
/**
 * Its number in the file.
 */
number: number, 
/**
 * True when the spreadsheet hides it.
 */
hidden: boolean, 
/**
 * Its cells, cut when they are very long.
 */
cells: Array<string>, };

/**
 * Part of a file as it is.
 */
export type RawRowsInput = { 
/**
 * The draft.
 */
draft: number, 
/**
 * The sheet.
 */
sheet: string | null, 
/**
 * The number of the first row.
 */
from: number, };

/**
 * A file of the project that is read again.
 */
export type ReadAgainInput = { 
/**
 * Its id.
 */
source: string, 
/**
 * Columns of the file that a person wants now.
 */
wanted: WantedColumns | null, };

/**
 * The type that a step gives, with the way to read it.
 */
export type Reading = { "type": "text", } | { "type": "integer", 
/**
 * The mark of decimals in the file.
 */
mark: Mark, 
/**
 * The currency or the percent sign that the values can have.
 */
unit: string | null, } | { "type": "decimal", 
/**
 * The mark of decimals in the file.
 */
mark: Mark, 
/**
 * The number of decimals.
 */
scale: number, 
/**
 * The currency or the percent sign that the values can have.
 */
unit: string | null, } | { "type": "date", 
/**
 * The ways to write it, the first one that fits wins.
 */
formats: Array<DateFormat>, 
/**
 * First and last year that two digits can mean.
 */
shortYears: [number, number] | null, } | { "type": "dateTime", 
/**
 * The ways to write it.
 */
formats: Array<DateFormat>, 
/**
 * First and last year that two digits can mean.
 */
shortYears: [number, number] | null, } | { "type": "time", } | { "type": "boolean", 
/**
 * The word for yes, or nothing for the common words.
 */
yes: string | null, 
/**
 * The word for no. Without it, an empty cell means no.
 */
no: string | null, };

/**
 * Why a column seems to be of a class.
 */
export type ReasonName = { "type": "shape", 
/**
 * The share.
 */
percent: number, } | { "type": "name", } | { "type": "key", } | { "type": "file", } | { "type": "allDifferent", } | { "type": "inside", } | { "type": "long", } | { "type": "when", } | { "type": "onePerPerson", } | { "type": "nothing", };

/**
 * Who receives a copy.
 */
export type ReceiverName = "team" | "organization" | "everybody";

/**
 * Two columns that move together, before and after, from -1 to 1.
 */
export type RelatedView = { 
/**
 * One column.
 */
one: ColumnName, 
/**
 * The other one.
 */
other: ColumnName, 
/**
 * How much.
 */
together: [number, number], };

/**
 * Columns of a table whose values are the key of rows in another table.
 */
export type RelationView = { 
/**
 * Its id.
 */
id: string, 
/**
 * The columns.
 */
columns: Array<string>, 
/**
 * The other table.
 */
to: string, 
/**
 * What happens with rows that refer to nothing, when somebody decided it.
 */
withoutPartner: PartnerChoice | null, 
/**
 * What a person can decide about them.
 */
choices: Array<PartnerChoice>, 
/**
 * Rows that refer to nothing, when they are counted with the present decisions.
 */
alone: number | null, 
/**
 * True when it does nothing because one of its parts changed.
 */
broken: boolean, };

/**
 * What remains in a copy.
 */
export type RemainsView = { 
/**
 * The people of the copy.
 */
people: number, 
/**
 * The columns that describe a person.
 */
descriptions: Array<ColumnName>, 
/**
 * People whose description nobody else has.
 */
alone: number, 
/**
 * People in a group that is smaller than the chosen one, with the ones that are alone.
 */
few: number, 
/**
 * The columns with something sensitive.
 */
secrets: Array<ColumnName>, 
/**
 * People whose group says their sensitive value.
 */
sameSecret: number, 
/**
 * The columns with events.
 */
events: Array<ColumnName>, 
/**
 * People with events.
 */
tried: number, 
/**
 * People that one, two and three known events find.
 */
found: [number, number, number], 
/**
 * People that somebody with the original finds.
 */
matched: number, 
/**
 * People that are not in the copy because their group was small.
 */
leftOut: number, 
/**
 * The rows that left with them.
 */
leftRows: number, 
/**
 * What does not let the copy leave.
 */
blocks: Array<BlockView>, 
/**
 * True when more people can be found than a person accepted.
 */
worse: boolean, 
/**
 * How the columns changed.
 */
still: Array<StillView>, 
/**
 * How the numbers move together.
 */
related: Array<RelatedView>, 
/**
 * What the search for a better copy found.
 */
better: BetterView | null, };

/**
 * Another text for a cell. All equal cells of the column change with it, also in the next files.
 */
export type RepairInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The table.
 */
table: string, 
/**
 * The rows that the person looks at.
 */
view: View, 
/**
 * The place of the row in them, from 0.
 */
row: number, 
/**
 * The column.
 */
column: string, 
/**
 * The text that the cell had when the person opened it.
 */
from: string, 
/**
 * How it was stored.
 */
stored: string, 
/**
 * The new text, or nothing for no value.
 */
to: string | null, };

/**
 * What happens with rows that are perhaps not data.
 */
export type RowChoice = "keep" | "remove" | "setAside";

/**
 * The decisions about rows that are perhaps not data.
 */
export type RowChoices = { 
/**
 * Rows that the spreadsheet hides.
 */
hiddenRows: RowChoice, 
/**
 * Rows that look like totals.
 */
doubtfulTotals: RowChoice, 
/**
 * Rows with only one cell.
 */
singleCells: RowChoice, };

/**
 * Where a step puts a row that it takes.
 */
export type RowEnd = "removed" | "setAside";

/**
 * What must be true. Numbers have a point for the decimals and no other marks, and days start with the year.
 */
export type RuleInput = { "type": "notEmpty", 
/**
 * The column.
 */
column: string, } | { "type": "unique", 
/**
 * The columns.
 */
columns: Array<string>, } | { "type": "range", 
/**
 * The column.
 */
column: string, 
/**
 * The smallest good value.
 */
least: string | null, 
/**
 * The largest good value.
 */
most: string | null, } | { "type": "list", 
/**
 * The column.
 */
column: string, 
/**
 * The values.
 */
values: Array<string>, } | { "type": "like", 
/**
 * The column.
 */
column: string, 
/**
 * The examples. Only their shapes stay: `Ab-12` and `Xy-90` are the same example.
 */
shapes: Array<string>, } | { "type": "email", 
/**
 * The column.
 */
column: string, } | { "type": "exists", 
/**
 * The column.
 */
column: string, 
/**
 * The other table.
 */
table: string, 
/**
 * Its column.
 */
there: string, };

/**
 * What a rule looks at.
 */
export type RuleKind = "notEmpty" | "unique" | "range" | "list" | "like" | "email" | "exists";

/**
 * What a run needed, or what was wrong.
 */
export type RunCause = "questions" | "file" | "shape" | "misfits" | "rule" | "key" | "tables" | "destination" | "workbook" | "write" | "server" | "unsure" | "step" | "protection" | "program";

/**
 * How a run ended.
 */
export type RunOutcome = "started" | "saved" | "nothingNew" | "needsDecision" | "failed" | "cancelled";

/**
 * A table of a run.
 */
export type RunTableView = { 
/**
 * Its name then.
 */
name: string, 
/**
 * Where its rows ended.
 */
count: Count, 
/**
 * What changed in a database that was already there, when the run did not replace it.
 */
changed: ChangedView | null, 
/**
 * True when no row could keep the number that it had in the old database.
 */
newNumbers: boolean, 
/**
 * Texts that start with a mark now, so that a spreadsheet does not run them as formulas.
 */
guarded: number, 
/**
 * Columns whose numbers or days went to a workbook as texts, because it would change them.
 */
asText: Array<string>, };

/**
 * One run.
 */
export type RunView = { 
/**
 * When it started, as `2026-01-31T08:00:00Z`.
 */
started: string, 
/**
 * When it ended.
 */
ended: string | null, 
/**
 * How it ended.
 */
outcome: RunOutcome, 
/**
 * Why it did not save.
 */
cause: RunCause | null, 
/**
 * What it made.
 */
kind: DestinationKind, 
/**
 * The file, or the folder of the files.
 */
destination: string, 
/**
 * The names of the sources whose columns came in another order, or with another writing, than before.
 */
otherForm: Array<string>, 
/**
 * What happened with the page that says what the tables are, when the run saved them.
 */
dictionary: DictionaryView | null, 
/**
 * What happened with the page that says what remains in a protected copy.
 */
report: DictionaryView | null, 
/**
 * The tables, when they were counted.
 */
tables: Array<RunTableView>, };

/**
 * A column that is missing, and a new one that has the same kind of values.
 */
export type SameView = { 
/**
 * The header of the missing column.
 */
missing: string, 
/**
 * The header of the new one.
 */
new: string, 
/**
 * A few values of the new one.
 */
examples: Array<string>, 
/**
 * True when the project goes on without the column too.
 */
canMiss: boolean, };

/**
 * A save of a copy. The person saw what remains with this revision, so this also accepts it.
 */
export type SaveCopyInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The copy.
 */
copy: string, 
/**
 * The language of its dictionary and its report.
 */
language: Language, };

/**
 * The start of a run.
 */
export type SaveInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * What the person says to the decision of the last run, or nothing.
 */
answer: AnswerInput | null, 
/**
 * The name of the column that numbers the rows of a table without a key.
 */
number: string, 
/**
 * The language of the dictionary, which is a page beside the tables.
 */
language: Language, };

/**
 * How the project is saved, and what happened before.
 */
export type SavingView = { 
/**
 * What a run makes.
 */
kind: DestinationKind, 
/**
 * The file, or the folder of the files.
 */
place: string, 
/**
 * True when a person chose the place, or a run used it already.
 */
chosen: boolean, 
/**
 * The server, when the tables go to one and a person said which.
 */
server: ServerView | null, 
/**
 * What a run does with a database that is already there.
 */
way: WayChoice, 
/**
 * True when each table has a key or a proposal, so a run can start.
 */
ready: boolean, 
/**
 * The tables of the database.
 */
tables: Array<TableKeyView>, 
/**
 * What the last run needs. The database did not change.
 */
decision: DecisionView | null, 
/**
 * The number of that decision, when a person can accept it, or go on without the file that it is about.
 */
asked: number | null, 
/**
 * Why the last run failed. The database did not change.
 */
problem: Problem | null, 
/**
 * The last runs, with the newest first.
 */
runs: Array<RunView>, };

/**
 * What a person says to a decision.
 */
export type Say = "accept" | "without" | "yes" | "no";

/**
 * How the schedule of the project stands in the system.
 */
export type ScheduleState = "off" | "on" | "lost" | "unavailable";

/**
 * The schedule of the open project.
 */
export type ScheduleView = { 
/**
 * How it stands.
 */
state: ScheduleState, 
/**
 * The start that the person chose. A schedule that is on without it is one that the project does not know,
 * and it can only be removed.
 */
start: StartView | null, 
/**
 * The next start, as `2026-01-31T08:00:00Z`, when the schedule is on and starts at a moment.
 */
next: string | null, 
/**
 * Why the last action did not work.
 */
problem: string | null, };

/**
 * Whose secret it is.
 */
export type SecretOf = "source" | "destination" | "copy";

/**
 * What a run finds where the settings name a secret.
 */
export type SecretState = "ready" | "missing" | "readable" | "wrong" | "other";

/**
 * A password or a key that the folder needs.
 */
export type SecretView = { 
/**
 * Whose secret it is.
 */
of: SecretOf, 
/**
 * The name of the source or of the copy.
 */
name: string | null, 
/**
 * True for the key of a copy, false for a password.
 */
isKey: boolean, 
/**
 * Its file, as the settings name it.
 */
file: string | null, 
/**
 * Its variable of the environment, when the settings name one.
 */
variable: string | null, 
/**
 * What a run finds.
 */
state: SecretState, 
/**
 * True when the app has the secret, and can write it into the file.
 */
canWrite: boolean, };

/**
 * What stands between two parts of a text.
 */
export type Separator = "nothing" | "space" | "comma" | "semicolon" | "dash" | "slash" | "point" | "colon" | "underscore" | "bar" | "line";

/**
 * The server that a person writes in the form.
 */
export type ServerInput = { 
/**
 * The name or the address of the computer.
 */
host: string, 
/**
 * The port.
 */
port: number, 
/**
 * The name of the database.
 */
database: string, 
/**
 * The schema for the tables.
 */
schema: string, 
/**
 * Who connects.
 */
user: string, 
/**
 * How the connection is protected.
 */
protection: ProtectionChoice, 
/**
 * The file with the authority that signed the certificate.
 */
authority: string | null, 
/**
 * The password, or nothing to use the one that this computer keeps.
 */
password: string | null, };

/**
 * What went wrong with a server after the connection. Without `Unsure`, its tables are as they were.
 */
export type ServerProblem = "lost" | "unsure" | "in_use" | "changed" | "denied" | "full" | "too_large" | "other";

/**
 * A schema of a database on a server.
 */
export type ServerView = { 
/**
 * The name or the address of the computer.
 */
host: string, 
/**
 * The port.
 */
port: number, 
/**
 * The name of the database.
 */
database: string, 
/**
 * The schema that has the tables.
 */
schema: string, 
/**
 * Who connects.
 */
user: string, 
/**
 * How the connection is protected.
 */
protection: ProtectionChoice, 
/**
 * The file with the authority that signed the certificate. Without it, the ones of the system count.
 */
authority: string | null, 
/**
 * True when this computer keeps a password for it.
 */
hasPassword: boolean, };

/**
 * A new start for the schedule.
 */
export type SetScheduleInput = { 
/**
 * What starts a run.
 */
start: StartView, 
/**
 * The language of the person.
 */
language: Language, };

/**
 * Texts that are written in the same way.
 */
export type ShapeView = { 
/**
 * `A` for a capital letter, `a` for another letter and `0` for a digit. Other signs are themselves.
 */
shape: string, 
/**
 * The most common text with it.
 */
example: string, 
/**
 * The number of cells.
 */
cells: number, };

/**
 * The shapes of the texts of a column.
 */
export type ShapesView = { 
/**
 * False while the program still reads the values.
 */
ready: boolean, 
/**
 * The shapes. Those with the most cells come first.
 */
shapes: Array<ShapeView>, 
/**
 * True when there are more shapes or values than the program looks at.
 */
more: boolean, };

/**
 * A sheet of a file.
 */
export type SheetView = { 
/**
 * Its name.
 */
name: string | null, 
/**
 * True when the spreadsheet hides it.
 */
hidden: boolean, 
/**
 * Rows with text that belong to no table.
 */
outside: number, 
/**
 * The first ones.
 */
first: Array<RawRowView>, };

/**
 * What the values of a column show.
 */
export type Shown = { 
/**
 * What the app proposed.
 */
proposed: Reading, 
/**
 * Why the values are read in this way.
 */
evidence: Evidence | null, 
/**
 * The best way to read the column as each type.
 */
choices: Array<Reading>, 
/**
 * What the app asks.
 */
asks: Array<ColumnAsk>, 
/**
 * What a person should know.
 */
notices: Array<ColumnNotice>, 
/**
 * Rows with a value.
 */
values: number, 
/**
 * Different values, or nothing when there are too many or several files.
 */
different: number | null, 
/**
 * Letters of the longest value.
 */
longest: number, 
/**
 * The most common values.
 */
common: Array<CommonValue>, };

/**
 * The copy that a person wants to see.
 */
export type ShownCopy = { 
/**
 * Its id. Without one, the first copy.
 */
copy: string | null, };

/**
 * A side of a text.
 */
export type Side = "start" | "end";

/**
 * A table of the project that can take the rows of a new file, or that can go below another table.
 */
export type SimilarTable = { 
/**
 * Its id.
 */
table: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Columns that both have.
 */
same: number, 
/**
 * Columns that only the new rows have. They come at the end of the table that stays.
 */
new: Array<string>, 
/**
 * Columns that only the table that stays has. The new rows have no value there.
 */
gone: Array<string>, 
/**
 * Columns whose dates or numbers are perhaps written in another way.
 */
otherWays: Array<string>, };

/**
 * A file of the project.
 */
export type SourceView = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * Where it is on this computer.
 */
place: string | null, 
/**
 * Its server, when its tables are on one.
 */
server: ServerView | null, 
/**
 * How it is read.
 */
format: Format, 
/**
 * Its files, when it is a folder.
 */
files: Array<FileView> | null, 
/**
 * Its tables.
 */
areas: Array<AreaView>, };

/**
 * Values that look like the same thing.
 */
export type SpellingGroup = { 
/**
 * The value that is proposed for all.
 */
main: string, 
/**
 * The number of its cells.
 */
cells: number, 
/**
 * The other values. The surest and most common ones come first.
 */
others: Array<OtherSpelling>, 
/**
 * True for a group that the suggestion of the column counts.
 */
suggested: boolean, };

/**
 * A column whose spellings are compared.
 */
export type SpellingsInput = { 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, };

/**
 * The values of a column that look like the same thing. Nothing changes until a person joins them.
 */
export type SpellingsView = { 
/**
 * False while the program still compares them.
 */
ready: boolean, 
/**
 * The groups. Those with the most cells come first.
 */
groups: Array<SpellingGroup>, 
/**
 * True when there are more groups. They come after a person joined these.
 */
more: boolean, 
/**
 * True when the column has too many values. Then the least common ones were not compared.
 */
leftOut: boolean, };

/**
 * What starts a run without the app.
 */
export type StartView = { "type": "moment", 
/**
 * The moment.
 */
when: WhenView, } | { "type": "newFile" };

/**
 * A small answer that the interface can ask for often.
 */
export type Status = { 
/**
 * It grows with each decision.
 */
revision: number, 
/**
 * It grows with everything that a screen shows.
 */
changes: number, 
/**
 * True when something else will come without a new decision.
 */
busy: boolean, 
/**
 * True when suggestions can still come. Nobody waits for them.
 */
suggests: boolean, 
/**
 * The present work that a person waits for.
 */
work: WorkView | null, };

/**
 * What a step does, with its values.
 */
export type StepAction = { "type": "rename", 
/**
 * The new name.
 */
name: string, } | { "type": "remove", } | { "type": "clean", 
/**
 * Extra spaces go away.
 */
spaces: boolean, 
/**
 * Accents go away.
 */
accents: boolean, 
/**
 * The case of the letters.
 */
case: Case | null, } | { "type": "copy", 
/**
 * The name of the new column.
 */
name: string, } | { "type": "join", 
/**
 * What stands between them.
 */
between: Separator, 
/**
 * The name of the new column.
 */
name: string, } | { "type": "formula", 
/**
 * The name of the new column.
 */
name: string, } | { "type": "cut", 
/**
 * What stands between the parts.
 */
at: Separator, 
/**
 * Where the count of the parts starts.
 */
from: Side, 
/**
 * The names of the new columns.
 */
to: Array<string>, } | { "type": "fill", } | { "type": "missing", 
/**
 * The words, or nothing when they are not on this computer.
 */
words: Array<string> | null, } | { "type": "replace", 
/**
 * How many, or nothing when they are not on this computer.
 */
values: number | null, } | { "type": "setType", 
/**
 * The type.
 */
to: Reading, 
/**
 * What happens with values that do not fit.
 */
misfits: Misfits, } | { "type": "filter", 
/**
 * True when the rows that fit stay.
 */
keep: boolean, 
/**
 * True when one of the conditions is enough.
 */
any: boolean, 
/**
 * The conditions, or nothing when they are not on this computer or have lists inside of lists.
 */
conditions: Array<ConditionInput> | null, } | { "type": "duplicates", 
/**
 * True when every column must be the same.
 */
all: boolean, 
/**
 * The row that stays. Its column is the last one of the step.
 */
keep: Kept, } | { "type": "lookup", 
/**
 * The other table.
 */
table: string, 
/**
 * Its name.
 */
from: string, 
/**
 * The names of the new columns.
 */
to: Array<string>, } | { "type": "unpivot", 
/**
 * The name of the new column with their names.
 */
label: string, 
/**
 * The name of the new column with their values.
 */
value: string, } | { "type": "group", 
/**
 * The names of the new columns.
 */
to: Array<string>, } | { "type": "pivot", 
/**
 * The names of the new columns.
 */
to: Array<string>, } | { "type": "rule", 
/**
 * What the rule looks at.
 */
what: RuleKind, 
/**
 * The rule, or nothing when its values are not on this computer.
 */
rule: RuleInput | null, 
/**
 * The name of the other table, for a rule that looks there.
 */
from: string | null, 
/**
 * What happens when it is not true.
 */
otherwise: Misfits, } | { "type": "split", 
/**
 * The table.
 */
into: string, };

/**
 * Why a step cannot work.
 */
export type StepFault = "noColumn" | "type" | "nothingLeft" | "sameName" | "filled" | "noValues" | "value" | "other";

/**
 * A step as a person writes it.
 */
export type StepInput = { "type": "remove", 
/**
 * The columns.
 */
columns: Array<string>, } | { "type": "clean", 
/**
 * The columns.
 */
columns: Array<string>, 
/**
 * Extra spaces go away.
 */
spaces: boolean, 
/**
 * Accents go away.
 */
accents: boolean, 
/**
 * The case of the letters.
 */
case: Case | null, } | { "type": "copy", 
/**
 * The column.
 */
column: string, 
/**
 * The name of the new column.
 */
name: string, } | { "type": "join", 
/**
 * The columns, in the order of the text.
 */
columns: Array<string>, 
/**
 * What stands between them.
 */
between: Separator, 
/**
 * The name of the new column.
 */
name: string, } | { "type": "formula", 
/**
 * The formula, with the words of the language and the names of the columns before the step.
 */
text: string, 
/**
 * The language of its words.
 */
language: Language, 
/**
 * The name of the new column.
 */
name: string, } | { "type": "cut", 
/**
 * The column.
 */
column: string, 
/**
 * What stands between the parts.
 */
at: Separator, 
/**
 * Where the count of the parts starts.
 */
from: Side, 
/**
 * The names of the new columns.
 */
names: Array<string>, } | { "type": "fill", 
/**
 * The columns.
 */
columns: Array<string>, } | { "type": "replace", 
/**
 * The column.
 */
column: string, 
/**
 * The old and the new values.
 */
pairs: Array<PairInput>, } | { "type": "filter", 
/**
 * True when the rows that fit stay, and false when they go.
 */
keep: boolean, 
/**
 * True when one of the conditions is enough.
 */
any: boolean, 
/**
 * The conditions.
 */
conditions: Array<ConditionInput>, } | { "type": "duplicates", 
/**
 * True when every column must be the same.
 */
all: boolean, 
/**
 * The columns that must be the same, when not all of them count.
 */
columns: Array<string>, 
/**
 * The row that stays.
 */
keep: Kept, } | { "type": "lookup", 
/**
 * The other table.
 */
table: string, 
/**
 * The columns that must say the same.
 */
pairs: Array<MatchInput>, 
/**
 * The columns that come.
 */
take: Array<TakenInput>, } | { "type": "unpivot", 
/**
 * The columns that become rows.
 */
columns: Array<string>, 
/**
 * The name of the new column with their names.
 */
label: string, 
/**
 * The name of the new column with their values.
 */
value: string, 
/**
 * True when a cell without a value becomes no row.
 */
leaveOut: boolean, } | { "type": "group", 
/**
 * The columns that must say the same.
 */
columns: Array<string>, 
/**
 * What the new row says about them.
 */
figures: Array<FigureInput>, } | { "type": "pivot", 
/**
 * The columns that must say the same in a new row.
 */
columns: Array<string>, 
/**
 * The column with the values that become columns.
 */
label: string, 
/**
 * The column with the cells of the new columns.
 */
value: string, 
/**
 * The new columns.
 */
to: Array<LabelInput>, 
/**
 * What a new cell says when more than one row has a value for it. Without this, such rows are a question.
 */
several: Summary | null, } | { "type": "rule", 
/**
 * What.
 */
rule: RuleInput, 
/**
 * What happens when it is not.
 */
otherwise: Misfits, };

/**
 * A step of a table.
 */
export type StepView = { 
/**
 * Its id.
 */
id: string, 
/**
 * True when it rests.
 */
off: boolean, 
/**
 * True when it is a guess that waits for an answer.
 */
open: boolean, 
/**
 * Why it cannot work, when something before it changed. It does nothing then.
 */
broken: StepFault | null, 
/**
 * What it does.
 */
action: StepAction, 
/**
 * The columns that it is about.
 */
columns: Array<string>, 
/**
 * The names of these columns before the step.
 */
names: Array<string>, 
/**
 * The rows that it took, when they are counted.
 */
took: number, 
/**
 * The rows that got nothing from the other table, when they are counted.
 */
alone: AloneRows | null, };

/**
 * A column before and after.
 */
export type StillView = { 
/**
 * The column.
 */
column: ColumnName, 
/**
 * The different values of the original and of the copy.
 */
different: [number, number], 
/**
 * The averages.
 */
average: [number, number] | null, };

/**
 * The cells of a column by their kind.
 */
export type Strip = { 
/**
 * Values of the type.
 */
fits: number, 
/**
 * Values that do not fit.
 */
doesNotFit: number, 
/**
 * Cells without a value.
 */
missing: number, };

/**
 * The kinds of suggestions.
 */
export type SuggestionKind = "spaces" | "empty" | "periods" | "fill" | "spellings" | "copies" | "repeated";

/**
 * A step that a person can add to clean a table. It comes from evidence, and it never applies itself.
 */
export type SuggestionView = { "type": "spaces" } & ColumnsAndCells | { "type": "fill" } & ColumnsAndCells | { "type": "empty", 
/**
 * The columns.
 */
columns: Array<string>, } | { "type": "periods", 
/**
 * The columns.
 */
columns: Array<string>, } | { "type": "spellings", 
/**
 * The column.
 */
column: string, 
/**
 * Names with more than one spelling.
 */
names: number, } | { "type": "copies", 
/**
 * Rows that go away.
 */
rows: number, } | { "type": "repeated", 
/**
 * The key.
 */
columns: Array<string>, 
/**
 * Rows that go away.
 */
rows: number, 
/**
 * The only date of the table, which can say what row is the newest.
 */
date: string | null, };

/**
 * What a value says about the rows of a group.
 */
export type Summary = "count" | "sum" | "average" | "smallest" | "largest" | "first" | "last";

/**
 * A table of the project.
 */
export type TableInput = { 
/**
 * The table.
 */
table: string, };

/**
 * What names each row of a table.
 */
export type TableKeyView = { 
/**
 * The table.
 */
table: string, 
/**
 * The key, or nothing while the app looks for one.
 */
key: KeyView | null, 
/**
 * True when the key is a decision, and false when it is a proposal.
 */
chosen: boolean, 
/**
 * Rows with the key of an earlier row, when they are counted.
 */
repeated: number | null, 
/**
 * Why nobody can count them.
 */
problem: Problem | null, 
/**
 * True when a step puts rows of several files together. A run can only add to the table with columns as its key.
 */
joins: boolean, 
/**
 * What happens with rows that have other values in the database, when a person decided it.
 */
others: OthersChoice | null, 
/**
 * What happens with a value of the database when the cell of the files is empty, when a person decided it.
 */
blanks: BlanksChoice | null, };

/**
 * Some rows of a table.
 */
export type TablePage = { 
/**
 * All rows of the view, or nothing when they are not ready.
 */
total: number | null, 
/**
 * False when the rows are of the decisions before the last one, and the new ones are on the way.
 */
settled: boolean, 
/**
 * The rows.
 */
rows: Array<PageRow>, };

/**
 * Which cells the screen needs.
 */
export type TablePageInput = { 
/**
 * The revision that the screen shows.
 */
revision: number, 
/**
 * The table.
 */
table: string, 
/**
 * Which of its rows.
 */
view: View, 
/**
 * The first row, from 0.
 */
row: number, 
/**
 * Number of rows.
 */
rows: number, 
/**
 * The first column, from 0.
 */
column: number, 
/**
 * Number of columns.
 */
columns: number, };

/**
 * Where a table of a file starts.
 */
export type TableStart = { 
/**
 * The first row of the header, or of the data without a header.
 */
row: number, 
/**
 * Rows of the header, at most two.
 */
headerRows: number, };

/**
 * A table of the project.
 */
export type TableView = { 
/**
 * Its id.
 */
id: string, 
/**
 * Its name.
 */
name: string, 
/**
 * What it means, in the words of the person.
 */
meaning: string, 
/**
 * The tables of files that it has.
 */
areas: Array<string>, 
/**
 * The tables where a step of this one can look.
 */
reads: Array<string>, 
/**
 * Its columns at the end.
 */
columns: Array<ColumnView>, 
/**
 * Its steps.
 */
steps: Array<StepView>, 
/**
 * The tables that its rows refer to.
 */
relations: Array<RelationView>, 
/**
 * What a person can clean next.
 */
suggestions: Array<SuggestionView>, 
/**
 * Its rows, when they are counted with the present decisions.
 */
count: Count | null, 
/**
 * The rows that are not in the result.
 */
taken: Array<Taken>, 
/**
 * Why it cannot be prepared.
 */
problem: Problem | null, };

/**
 * Rows that something took.
 */
export type Taken = { 
/**
 * Who.
 */
by: Taker, 
/**
 * True when they wait for a person, and false when they are removed.
 */
waits: boolean, 
/**
 * How many.
 */
rows: number, };

/**
 * A column that comes from another table.
 */
export type TakenInput = { 
/**
 * The column there.
 */
column: string, 
/**
 * Its name here.
 */
name: string, };

/**
 * An answer of the terminal that changed the recipe of the folder.
 */
export type TakenView = { 
/**
 * The question.
 */
text: string, 
/**
 * What the person said.
 */
answer: string, };

/**
 * Who took a row out of the result.
 */
export type Taker = { "type": "reading", 
/**
 * Removed or set aside.
 */
choice: RowChoice, } | { "type": "step", 
/**
 * The step.
 */
step: string, } | { "type": "tie", 
/**
 * The step.
 */
step: string, } | { "type": "noKey", 
/**
 * The step.
 */
step: string, } | { "type": "required", 
/**
 * The column.
 */
column: string, } | { "type": "noPartner", 
/**
 * The relation.
 */
relation: string, };

/**
 * A column that becomes a text.
 */
export type TextColumn = { 
/**
 * Its table.
 */
table: string, 
/**
 * The column.
 */
column: string, };

/**
 * What a thing of other people in a database is.
 */
export type ThingKind = "table" | "view" | "index" | "trigger" | "policy" | "other";

/**
 * The number of a trial.
 */
export type TrialNumber = { 
/**
 * The number.
 */
number: number, };

/**
 * The step that a person tries.
 */
export type TrialView = { 
/**
 * It names the trial, so an answer is never about another one.
 */
number: number, 
/**
 * The table.
 */
table: string, 
/**
 * The step that changes, or nothing for a new one.
 */
step: string | null, 
/**
 * What it does.
 */
action: StepAction, 
/**
 * The new columns, when their values are known.
 */
made: Array<MadeColumn>, 
/**
 * The cells that change in each column, when they are counted.
 */
changed: Array<ChangedColumn> | null, 
/**
 * The rows that the step takes, when they are counted.
 */
gone: GoneRows | null, 
/**
 * The rows that get nothing from the other table, when they are counted.
 */
alone: AloneRows | null, 
/**
 * Where the rows of the table would end, when they are counted.
 */
count: Count | null, 
/**
 * Other steps that would not work any more.
 */
breaks: Array<string>, 
/**
 * True when it can become a decision.
 */
ready: boolean, 
/**
 * Why it cannot be shown.
 */
problem: Problem | null, };

/**
 * A step that a person wants to see before it is a decision.
 */
export type TryStepInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The table.
 */
table: string, 
/**
 * The step that changes, or nothing for a new one.
 */
step: string | null, 
/**
 * What it does.
 */
to: StepInput, };

/**
 * A text that a person writes for a cell.
 */
export type TryTextInput = { 
/**
 * The table.
 */
table: string, 
/**
 * The column.
 */
column: string, 
/**
 * The text.
 */
text: string, };

/**
 * The step that gives a column its type.
 */
export type TypeStep = { 
/**
 * Its id.
 */
id: string, 
/**
 * True while nobody confirmed it.
 */
open: boolean, 
/**
 * The type.
 */
to: Reading, 
/**
 * What happens with values that do not fit.
 */
misfits: Misfits, };

/**
 * A table that can go below another one.
 */
export type UnionView = { 
/**
 * The table, and how its columns go with the other one.
 */
other: SimilarTable, 
/**
 * Its steps that disappear with it.
 */
steps: Array<string>, };

/**
 * The tables that can go below one table.
 */
export type UnionsView = { 
/**
 * False while the app still reads the files of a table.
 */
ready: boolean, 
/**
 * The tables, the best one first.
 */
tables: Array<UnionView>, };

/**
 * Two tables that become one.
 */
export type UniteInput = { 
/**
 * The revision that the person saw.
 */
revision: number, 
/**
 * The table that disappears.
 */
table: string, 
/**
 * The table that takes its rows.
 */
into: string, };

/**
 * A column at a place of a table.
 */
export type ValuesInput = { 
/**
 * The table.
 */
table: string, 
/**
 * The step that needs the values. The rows are the ones before it, or those of the result for a new step.
 */
step: string | null, 
/**
 * The column.
 */
column: string, };

/**
 * The different values of a column.
 */
export type ValuesView = { 
/**
 * False while the program still reads them.
 */
ready: boolean, 
/**
 * The values, in the order of their type. Texts are in the order of the files.
 */
values: Array<string>, 
/**
 * True when there are too many. Then these are only the first ones.
 */
more: boolean, };

/**
 * Which rows a person looks at.
 */
export type View = { "type": "all", } | { "type": "after", 
/**
 * The step.
 */
step: string, } | { "type": "alone", 
/**
 * The step.
 */
step: string, } | { "type": "sameKey", } | { "type": "taken", 
/**
 * Who took them.
 */
by: Taker, } | { "type": "cells", 
/**
 * The column.
 */
column: string, 
/**
 * The kind.
 */
kind: CellKind, } | { "type": "trial", 
/**
 * The number of the trial.
 */
number: number, 
/**
 * True for only the rows that it changes.
 */
touched: boolean, };

/**
 * Rows of a table.
 */
export type ViewInput = { 
/**
 * The table.
 */
table: string, 
/**
 * Which of its rows.
 */
view: View, };

/**
 * Columns of a file that no table has yet.
 */
export type WantedColumns = { 
/**
 * The table of the file.
 */
area: string, 
/**
 * Their headers.
 */
headers: Array<string>, };

/**
 * What a run does with a database that is already there.
 */
export type WayChoice = "replace" | "add" | "update";

/**
 * A way to change a column.
 */
export type WayName = "keep" | "remove" | "token" | "invented" | "period" | "range" | "start" | "common" | "moveDates" | "changeAmounts" | "exchange";

/**
 * A relation that can lead to the person.
 */
export type WayToPerson = { 
/**
 * The relation.
 */
relation: string, 
/**
 * The name of the table there.
 */
table: string, };

/**
 * A day of the week.
 */
export type WeekdayView = "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday";

/**
 * The moment when a run starts, in the time of the computer.
 */
export type WhenView = { 
/**
 * The days.
 */
days: DaysView, 
/**
 * The hour, from 0 to 23.
 */
hour: number, 
/**
 * The minute, from 0 to 59.
 */
minute: number, };

/**
 * Who the rows of a table are about.
 */
export type WhoName = { "type": "column", 
/**
 * The column.
 */
column: string, } | { "type": "through", 
/**
 * The relation.
 */
relation: string, } | { "type": "nobody", };

/**
 * Why a part of a database is not read.
 */
export type WhyOut = "view" | "virtual" | "empty" | "content" | "unreadable" | "lists" | "denied" | "hidden";

/**
 * Where long work is.
 */
export type WorkState = "reading" | "preparing" | "checking" | "saving" | "finished" | "needsDecision" | "failed" | "cancelled";

/**
 * Long work.
 */
export type WorkView = { 
/**
 * Where it is.
 */
state: WorkState, 
/**
 * The draft that it is about, or nothing when it is about the tables or the database.
 */
draft: number | null, 
/**
 * True when it saves the database or a protected copy. A new decision does not stop it.
 */
saving: boolean, 
/**
 * How much is done, in the unit of the state.
 */
done: number, 
/**
 * How much there is, or 0 when nobody knows.
 */
all: number, };

/** The functions of a formula, with their word in each language. */
export const FUNCTIONS = {
  if: { en: "IF", es: "SI" },
  and: { en: "AND", es: "Y" },
  or: { en: "OR", es: "O" },
  not: { en: "NOT", es: "NO" },
  isBlank: { en: "ISBLANK", es: "ESBLANCO" },
  ifBlank: { en: "IFBLANK", es: "SI.BLANCO" },
  round: { en: "ROUND", es: "REDONDEAR" },
  abs: { en: "ABS", es: "ABS" },
  mod: { en: "MOD", es: "RESIDUO" },
  sum: { en: "SUM", es: "SUMA" },
  average: { en: "AVERAGE", es: "PROMEDIO" },
  min: { en: "MIN", es: "MIN" },
  max: { en: "MAX", es: "MAX" },
  left: { en: "LEFT", es: "IZQUIERDA" },
  right: { en: "RIGHT", es: "DERECHA" },
  middle: { en: "MID", es: "EXTRAE" },
  length: { en: "LEN", es: "LARGO" },
  upper: { en: "UPPER", es: "MAYUSC" },
  lower: { en: "LOWER", es: "MINUSC" },
  proper: { en: "PROPER", es: "NOMPROPIO" },
  trim: { en: "TRIM", es: "ESPACIOS" },
  substitute: { en: "SUBSTITUTE", es: "SUSTITUIR" },
  contains: { en: "CONTAINS", es: "CONTIENE" },
  year: { en: "YEAR", es: "AÑO" },
  month: { en: "MONTH", es: "MES" },
  day: { en: "DAY", es: "DIA" },
  weekday: { en: "WEEKDAY", es: "DIASEM" },
  date: { en: "DATE", es: "FECHA" },
} as const;

/** Every command, with its input and its output. */
export interface Commands {
  /** Lists the projects of this computer. */
  projects: { input: Nothing; output: Array<ProjectCard> };
  /** Creates a project and opens it. */
  create_project: { input: ProjectName; output: ProjectView };
  /** Creates a project with the example files and opens it. */
  example: { input: ExampleInput; output: ProjectView };
  /** Opens a project of the list. */
  open_project: { input: ProjectKey; output: ProjectView };
  /** Opens a recipe file that a person chose. */
  open_recipe_file: { input: FilePath; output: ProjectView };
  /** Makes a copy of a project and opens it. */
  copy_project: { input: CopyInput; output: ProjectView };
  /** Takes a project out of the list. It can come back for 30 days. */
  delete_project: { input: ProjectKey; output: Done };
  /** Brings a deleted project back. */
  restore_project: { input: ProjectKey; output: Done };
  /** Closes the open project. */
  close_project: { input: Nothing; output: Done };
  /** Shows the open project. */
  project: { input: Nothing; output: ProjectView };
  /** Says what changed and what the app is doing. It is small, so the interface asks often. */
  status: { input: Nothing; output: Status };
  /** Starts to read files. Each one is a draft until a person adds it. */
  read_files: { input: FilePaths; output: Array<number> };
  /** Looks if the tables of a server can be read, before there is a project for them. It keeps nothing. */
  try_server: { input: ServerInput; output: Done };
  /** Starts to read the tables of a server, when it can be used. They are a draft until a person adds them. */
  read_server: { input: ServerInput; output: number };
  /** Shows a draft. */
  draft: { input: DraftId; output: DraftView };
  /** Shows rows of the file of a draft as they are, or nothing when the app has to read them first. */
  raw_rows: { input: RawRowsInput; output: Array<RawRowView> | null };
  /** Changes how the file of a draft is read. */
  change_draft: { input: DraftChangeInput; output: ProjectView };
  /** Adds tables of a draft to the project. */
  add_draft: { input: AddDraftInput; output: ProjectView };
  /** Reads a file of the project another time, as a draft that can take its place. */
  read_again: { input: ReadAgainInput; output: number };
  /** Forgets a draft. */
  drop_draft: { input: DraftId; output: ProjectView };
  /** Says where a file of the project is now. */
  place_source: { input: PlaceInput; output: ProjectView };
  /** Says which server has the tables of a source now, when it can be used. */
  place_server: { input: PlaceServerInput; output: ProjectView };
  /** Makes a decision. */
  change: { input: ChangeInput; output: ProjectView };
  /** Reads a cell to change it. */
  cell: { input: CellInput; output: OpenedCell };
  /** Changes the text of a cell, and of all equal cells of its column. */
  repair: { input: RepairInput; output: ProjectView };
  /** Says what a text becomes in a column, before it replaces a cell. */
  try_text: { input: TryTextInput; output: PageCell };
  /** Gives a step as a person writes it, to change it. */
  step: { input: OpenStepInput; output: StepInput };
  /** Shows what a step would do, before it is a decision. */
  try_step: { input: TryStepInput; output: ProjectView };
  /** Forgets the step that a person tries. */
  drop_trial: { input: TrialNumber; output: ProjectView };
  /** Lists the columns that a tried step can use. They are the ones before it. */
  trial_columns: { input: TrialNumber; output: Array<ColumnHead> };
  /** Makes the tried step a decision. */
  accept_trial: { input: TrialNumber; output: ProjectView };
  /** Lists the tables whose rows can go below the rows of a table. */
  unions: { input: TableInput; output: UnionsView };
  /** Puts the rows of one table below the rows of another one. The first table disappears. */
  unite: { input: UniteInput; output: ProjectView };
  /** Accepts proposals about the tables of the database. Several at once only when no row says something else. */
  accept_proposals: { input: ProposalsInput; output: ProjectView };
  /** Keeps the tables as they are. The proposals do not come back. */
  refuse_proposals: { input: ProposalsInput; output: ProjectView };
  /** Takes the last decision back. */
  undo: { input: Nothing; output: ProjectView };
  /** Makes the decision again that was taken back. */
  redo: { input: Nothing; output: ProjectView };
  /** Writes the exact text that a language model would get about a table. It has no value of the table. */
  helper_text: { input: HelperTextInput; output: HelperTextView };
  /** Reads the answer of a language model about a table. Its steps are only proposals, and nothing changes. */
  read_helper_answer: { input: HelperAnswerInput; output: HelperAnswerView };
  /** Makes one proposed step ready to open for the table as it is now. Nothing changes. */
  helper_step: { input: HelperStepInput; output: HelperStepView };
  /** Says how this computer reaches a language model. Without a decision it does not. */
  helper_way: { input: Nothing; output: HelperWayView };
  /** Chooses how this computer reaches a language model. */
  set_helper_way: { input: HelperWay; output: HelperWayView };
  /** Keeps or forgets the key of the service of the way. */
  set_helper_key: { input: HelperKeyInput; output: HelperWayView };
  /** Sends the text that the person saw to the model of the way, and reads its answer as proposed steps. */
  ask_helper: { input: HelperAskInput; output: HelperAnswerView };
  /** Gives the licenses of the packages inside the app, when the app was installed from a package. */
  licenses: { input: Nothing; output: LicensesView };
  /** Stops the present work. */
  stop: { input: Nothing; output: ProjectView };
  /** Prepares the tables again, after a problem or a stop. */
  prepare: { input: Nothing; output: ProjectView };
  /** Shows how the project is saved, and the last runs. */
  saving: { input: Nothing; output: SavingView };
  /** Chooses the file of the database. */
  save_to: { input: FilePath; output: SavingView };
  /** Chooses the server for the tables, when it can be used. */
  use_server: { input: ServerInput; output: SavingView };
  /** Saves the project into its database. */
  save: { input: SaveInput; output: SavingView };
  /** Shows who the rows are about, the protected copies, and what remains in one of them. */
  protection: { input: ShownCopy; output: ProtectionView };
  /** Adds a protected copy. No column is in it before a person confirms it. */
  add_copy: { input: AddCopyInput; output: ProtectionView };
  /** Changes a protected copy. */
  change_copy: { input: ChangeCopyInput; output: ProtectionView };
  /** Takes a protected copy out of the project. The files that it made stay. */
  drop_copy: { input: CopyIdInput; output: ProtectionView };
  /** Confirms who the rows are about and what the columns say. */
  confirm: { input: ConfirmInput; output: ProtectionView };
  /** Searches for the smallest loss that leaves nobody in a small group. */
  search_better: { input: CopyIdInput; output: ProtectionView };
  /** Uses the changes that the search found. */
  accept_better: { input: AcceptWayInput; output: ProtectionView };
  /** Chooses the file or the folder of a protected copy. */
  copy_to: { input: CopyPlaceInput; output: ProtectionView };
  /** Chooses the server of a protected copy, when it can be used. */
  copy_to_server: { input: CopyServerInput; output: ProtectionView };
  /** Accepts what remains in a protected copy, and writes it. */
  save_copy: { input: SaveCopyInput; output: ProtectionView };
  /** Reads again what the rows say about people, after a problem or a stop. */
  look_again: { input: Nothing; output: ProtectionView };
  /** Lists the columns of a view. */
  columns: { input: ViewInput; output: Array<ColumnHead> };
  /** Reads some cells of a view. */
  table_page: { input: TablePageInput; output: TablePage };
  /** Gives cells of a view as text with tabs, for another program. */
  copy_cells: { input: CopyCellsInput; output: string };
  /** Lists the different values of a column before a step. */
  values: { input: ValuesInput; output: ValuesView };
  /** Lists the ways in which the texts of a column are written, before a step. */
  shapes: { input: ValuesInput; output: ShapesView };
  /** Finds the values of a column that look like the same thing. */
  spellings: { input: SpellingsInput; output: SpellingsView };
  /** Says everything about a column. */
  column: { input: ColumnInput; output: ColumnDetail };
  /** Shows the folder that runs the project without the app. */
  pipeline: { input: PipelineInput; output: PipelineView };
  /** Writes the folder that runs the project without the app, or renews it. */
  export_pipeline: { input: ExportPipelineInput; output: PipelineView };
  /** Writes the passwords and keys that the app has into the folder. */
  put_pipeline_secrets: { input: PipelineInput; output: PipelineView };
  /** Answers the open question of the folder. */
  answer_pipeline: { input: PipelineAnswerInput; output: PipelineView };
  /** Shows the schedule of the project, as the system has it. */
  schedule: { input: PipelineInput; output: ScheduleView };
  /** Installs the schedule of the project for this user. */
  set_schedule: { input: SetScheduleInput; output: ScheduleView };
  /** Removes the schedule of the project completely. */
  remove_schedule: { input: PipelineInput; output: ScheduleView };
  /** Shows the local API of the folder: its address, what it serves, and how many tokens it has. */
  local_api: { input: PipelineInput; output: ApiView };
  /** Makes a token for the local API. It is visible one time. */
  new_api_token: { input: ApiTokenInput; output: ApiView };
  /** Removes all tokens of the local API. */
  remove_api_tokens: { input: PipelineInput; output: ApiView };
}
