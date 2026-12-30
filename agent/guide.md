# Sheet kit

The Sheet kit opens, edits and checks Excel workbooks (`.xlsx`) with a spreadsheet's commands and its own formula
engine. An agent can read and write cells and formulas, format, sort and filter ranges, work with
tables, charts and pivot tables, check the workbook for formula errors and broken names, and export
it to PDF, PNG, CSV or HTML, or as an Excel workbook.

<!-- agent-start -->
## Start here

Sheet edits workbooks (`.xlsx`). The one rule: name cells and ranges in A1 (`"B2:D9"`, `"Data!B2"`),
write values and formulas with `range.setValues`, format cells with `format.set` (the `style` that
`cell.get` reads), and name a sheet or a drawing object by the `id` an answer gave (`"sheet:2"`,
`"drawing:5"`). Each thing has one command; the editor's other ways are not offered. Unsure of a
command or a value? Ask: `sheet_commands {"path": …, "query": "format.set"}` lists its members,
`sheet_query {"path": …, "describe": "kdm.Color"}` a value's full form.

### The loop

1. `sheet_create {"path": "Sales.xlsx"}`, or `sheet_inspect` an existing workbook (its sheets' ids).
2. `sheet_run`: write values and formulas, then format; pass the last `revision` as `basis`.
3. Look: `sheet_inspect {"path": …, "preview": true}`.
4. `sheet_check`; fix what it reports with the same commands.
5. `sheet_export {"path": …, "to": "north.csv", "options": {"sheet": "sheet:2"}}`: a CSV, HTML or
   PNG file holds one sheet, the shown one unless `sheet` names another.

### One table

```json
sheet_run {"path": "Sales.xlsx", "steps": [
  {"command": "range.setValues", "params": {"range": "A1", "values": [["Region", "Q1", "Q2", "Total"],
    ["North", 1200, 1350, "=B2+C2"], ["South", 800, 950, "=B3+C3"], ["East", 600, 700, "=B4+C4"]]}},
  {"command": "format.set", "params": {"range": "A1:D1", "style": {"font": {"bold": true,
    "color": {"rgb": "#FFFFFF"}}, "fill": {"color": {"rgb": "#1F4E78"}}}}},
  {"command": "format.set", "params": {"range": "B2:D4", "style": {"numberFormat": "#,##0"}}},
  {"command": "drawing.insert", "params": {"kind": "chart", "range": "A1:C4",
    "chart": {"kind": "column", "title": "Sales by region"}, "frame": {"x": 300, "y": 10, "width": 360, "height": 220}}}
]}
```

The chart step answers `{"id": "drawing:1"}`; `drawing.chart {"ids": ["drawing:1"], …}` changes it
with the members `drawing.describe` reads (`grouping`, `labels`, `axes` by id).

### A template

`sheet_create {"path", "from"}`, one `sheet_inspect`, then the whole workbook in one `sheet_run`:
`content` has the first sheet's values, `formulas` and formats, `otherSheets`, and the cells a
protected sheet takes (`unlocked`). Write the inputs with `range.setValues`, a date as
`"2027-04-18"`: a cell keeps its format, a formula calculates again. Look for sample text left.

### When something is wrong

| You see | Do |
|---|---|
| `no command X; did you mean Y?` | X is the editor's; use Y |
| `` `id` holds 5 ``, `` `ids` holds "5" `` | name the object `"drawing:5"`, as answers and `sheet_inspect` list it |
| `` `sheet` holds the position 0 `` | `"sheet:1"` or the sheet's name |
| a colour refused | `{"rgb": "#1F4E78"}` or `{"theme": "accent1"}` |
| `an address means something only on its sheet` | `"Data!B2"`, or the run's `target: {"id": "sheet:2"}` |
| `chart type X` unsupported | column, bar, line, pie, area, scatter, doughnut or radar |
| a path refused | a file inside the workspace, relative to it: `drawing.insert {kind: "picture", picture: {path}}`, `data.fromTextCsv {path}` |
| `conflict` | read `others`; send again with the new `revision` |
| `sheet.formula-error` | fix the formula or guard it (`=IF(C3=0,"",B3/C3)`) |

### What the checks ask

- Formulas end in a value: no `#DIV/0!`, `#VALUE!`, `#REF!`, no circular references, no broken names.
- No merge hides values; no formula reads one empty cell past the data.
- Every character has a font that draws it.
<!-- /agent-start -->

## Tools

The kit's prefix is `sheet`. Its tools are:

| Tool | Does |
|---|---|
| `sheet_inspect` | The workbook as JSON (each sheet's values, formulas, formats and rules), with a preview |
| `sheet_query` | Reads objects of the workbook's object model by id, or by following fields from the root |
| `sheet_commands` | Finds commands by keywords, each with its parameter schema |
| `sheet_run` | Runs a list of command steps; every change is a command |
| `sheet_check` | What is wrong with the workbook, as diagnostics |
| `sheet_create` | Makes a new `.xlsx` workbook |
| `sheet_export` | Writes the workbook to a new PDF, PNG, CSV or HTML file, or a `.ksheet` as an `.xlsx` |
| `sheet_draft_ready`, `sheet_draft_reopen` | Asks the person to review your draft, or takes it back to edit |

Every tool takes `path`, the workbook's path in the workspace. With `draft: true` your edits go to
your draft of the workbook and leave the file as it is; only the person merges or discards a draft.

The kit writes only the workbook Kition opened for you; files go out with `sheet_export`. Two
commands read a file you name by its path in the workspace (relative to it; a path outside it is
refused): `drawing.insert {"kind": "picture", "picture": {"path": "logo.png", "description":
"Company logo"}, "frame": {"x": 20, "y": 20, "width": 120, "height": 60}}` inserts a picture, and
`data.fromTextCsv {"path": "sales.csv"}` imports CSV into a new sheet (`{"text": …}` imports CSV
text you give). Spelling (`spelling.check`) is not available.

### Export one sheet, or the whole workbook

A CSV, HTML or PNG file holds one sheet: the one the workbook opens on, unless you name another by
the id `sheet_inspect` lists, as in `sheet_export {"path": "Sales.xlsx", "to": "north.csv",
"options": {"sheet": "sheet:2"}}`. `sheet.activate` does not choose it: after every call the
workbook shows the sheet it showed before. A PDF takes `sheet` too, or several sheets by position (`"options": {"pages":
"1-3"}`), and `cells` for a part of the sheet; PNG takes `cells` and `scale` (1 to 4), CSV `bom`.

A `.ksheet` for someone with another spreadsheet: `sheet_export {"path": "Plan.ksheet", "to": "Plan.xlsx"}`
writes the whole workbook, and `"to": "Plan.xltx"` a template of it. The answer's `note` names what
the file does not hold; without one it holds everything.

### Export a workbook in DeepSeek Harness

For a PDF of the saved workbook, call the unified tool
`mcp__kition__kit_export {"path":"Forecast.xlsx","to":"Forecast.pdf","format":"pdf","draft":false}`.
Once the export succeeds, present the exported file with
`present {"files":[{"path":"Forecast.pdf","description":"Forecast as PDF"}]}`.
For a PNG, set `format` to `png` and use `Forecast.png` in both calls.

## One way to do each thing

The editor has many ways to do one thing (a ribbon button for bold, another for a fill colour, a
menu for each freeze); an agent has one, and the others are not in `sheet_commands`. A call to one
of them answers `no command X; did you mean Y?`, naming the command to use:

| To | Use |
|---|---|
| write values and formulas | `range.setValues {range, values}`; a rich text is `{"runs": [{text, font}]}`, an array formula `{"formula": "=…", "array": "C1:C3"}`, as `cell.get` reads them; a text with no font in its runs is the plain string, an empty cell `null` |
| format cells (font, fill, borders, alignment, number format, protection) | `format.set {range, style}` with the members `cell.get` reads: alignment is `style.align`, such as `{"align": {"horizontal": "center"}}` |
| merge cells | `cell.merge {range}` (its answer lists the cells it `cleared` and the merges it `unmerged`), `cell.unmerge {range}` |
| move or copy a block on its sheet with everything on it | `edit.moveCells {from, to}`, `edit.moveCells {from, to, copy: true}` |
| paste only values, formulas or formats, or turn rows into columns | `range.setValues {range, values}` with what `sheet.read` answers, `format.set {range, style}` with the style `cell.get` reads |
| paste cells, also on another sheet | `edit.copy {range}` (or `edit.cut {range}` to move them), then `edit.paste {at}` in the same `sheet_run`: the clipboard is the call's own, empty when it starts and gone when it ends |
| copy a cell down or across | `edit.autoFill {source: "D3", target: "D3:D9", mode: "copy"}`, on the sheet the step's `at` names |
| make, change, move, order, group, delete shapes, text boxes, pictures and charts | `drawing.insert`, `drawing.format`, `drawing.text`, `drawing.chart`, `drawing.transform`, `drawing.arrange`, `drawing.group`, `drawing.delete` |
| a waterfall, histogram, funnel, treemap, sunburst, box and whisker, stock or bubble chart | `chart.insert {range, kind}` (the other types: `drawing.insert`) |
| ink | `drawing.ink {strokes}`, `drawing.erase` |
| freeze panes | `view.freezePanes {sheet, cell}` (`"A2"` freezes the top row) |
| zoom | `view.zoom {sheet, zoom}` |
| page setup (orientation, paper, margins, print area, titles, scale, breaks, header and footer) | `page.pageSetup {sheet, …}` |
| theme colours and fonts | `theme.set` |
| sort | `data.sort {range, keys: [{column: "B", order: "asc"}]}`; with `orientation: "columns"` a key is a row, `{row: 2, order: "asc"}`; `changed: false` in its answer: the cells were in this order already |
| remove duplicates | `data.removeDuplicates {range, columns}` |
| pivot layout, totals, subtotals, style | `pivot.layout {pivot, …}` |
| list functions | `formula.functions {category, search}` |
| find what is wrong | the `sheet_check` tool |

A command acts on what its parameters name, never on the person's selection or active cell: give
`range`, `sheet` or `ids` (or the step's `on`).

## Addressing, ids and coordinates

- **Sheets have ids.** `sheet_inspect` lists every sheet in `details.workbook.sheets`, whatever
  sheet the person has open: `{"id": "sheet:2", "name": "Notes", "index": 1, "hidden": false,
  "used": "A1:D9", "drawings": [{"id": "drawing:5", "kind": "chart", "at": "E2"}]}`. The id stays
  when the sheet is renamed or moved and when the file is saved and opened again; the name and the
  position (`index`, from 0) do not. A command's `sheet` takes the id or the name, never a position.
- **Drawing objects have ids.** Shapes, text boxes, groups, charts and pictures are
  `drawing:<n>`, unique in the workbook and kept through save and reopen. A command that makes one
  answers its id (`drawing.insert` answers `{"id": "drawing:1"}`); commands' `id`, `ids` and
  `chart` take that id, never the bare number, and the id names its sheet.
- **Cells are addressed in A1 notation** on a sheet: `B2`, `A1:D10`, a cell of another sheet
  `Data!B2` (`'My Sheet'!B2` when the name has spaces), whole rows `"2:5"` and columns `"B:D"`,
  which name their sheet alike (`"Data!2:5"`). A call acts on the sheet its place names; one whose
  `sheet` names another is refused.
  Rows count from **1** and columns from **A**. An address is a position: inserting or deleting
  rows or columns moves the cells after them, and their addresses with them. A receipt names the
  rows or columns created or deleted, on which sheet, at which index; read the range again after
  a shift. Object-model cells use positional tool addresses (`cell:1!B7`, with the sheet id), and
  labels such as `Data!B7`: addresses, not identities that follow cell content across a shift.
  A `range` may also be a defined name (`"range": "Rate"`), as a formula writes it: the cells of
  its definition.
- **Defined names** have `name:<id>` tool ids, preserved on rename and save/reopen.
- **Named styles:** a built-in style by its name (`style.apply {range, name: "Good"}`,
  `table.style {table, style: "TableStyleMedium2"}`), a style the workbook defines by its id
  (`style:cell:…`, `style:table:…`, as `sheet_query {"follow": "styleObjects"}` lists them).
- **Tables and pivots** have `table:<sheetId>:<id>` and `pivot:<sheetId>:<id>` ids;
  `pivot.insert` answers the pivot's id. A sheet holds its features as objects: `tables` (each
  `Table` with its `columns`), `pivots`, `merges`, `conditionalFormats`, `validations` and `sparklines`,
  and its filter in `autoFilter`; their ranges name rows and columns by their objects.
- **Comments** are `CommentThread` objects: `anchor`, `kind` (`note` or `thread`), `resolved`,
  `hidden`, `range` (a thread about a range of cells) and `comments` (each with `author`, `name`,
  `body`, `created` and `mentions`). `comment.list` gives them, `{threads}`: a thread's id is
  `thread:…` and a comment's `comment:…`, and the other comment commands take nothing else to name
  them. Start one with `comment.add {anchor: {label: "Sheet1!B4"}, body}`, the cell with its sheet or
  a range (`"Sheet1!B3:D7"`); the selection is not used. A cell holds one thread: answer in the one it
  has with `comment.reply {id, body}`. `comment.add` answers the new thread's id and `comment.reply`
  the reply's own. A comment is written as you: change the text of your own comments only
  (`comment.edit {id, body}`), and answer those of others. `comment.delete {id}` takes a comment, the
  others staying, or a whole thread. A thread whose cells were deleted stays, `orphaned: true`, its
  anchor what they were: `comment.move {id, anchor}` puts it on another cell. To
  mention someone, write `@Name` in `body` and give `mentions: [{person, name, start, length}]`
  (`start`, `length` in UTF-16 units over `@Name`); `comment.edit` replaces them, so give them
  again to keep them. A cell holds a note or a thread; a note takes no
  reply or mentions until `comment.convertNotes {cell}` makes it a thread.
- **Links** are in a sheet's `hyperlinks`, by cell: `{"link": {"kind": "url", "url": "https://…"}}`
  or, to a place in the workbook, `{"link": {"kind": "place", "sheet": "sheet:2", "range": …}}`
  (the range follows rows and columns inserted before it). Add one with `link.insert {cell, target}`.
- **Values** (a cell's `style`, a rule, print settings, the objects' `props`) are written the way
  the file stores them: member names in lower camel case (`numberFormat`, `diagonalDown`), words in
  lower camel case (`"center"`, `"thin"`, `"moveAndSize"`), a value of several shapes with its
  `kind` (`{"kind": "cellValue", …}`), and lengths in points with ratios as fractions (a print scale
  of 100% is `1`). `format.set` takes a style in that form, member for member what `cell.get`
  answers in `style`: `{"font": {"bold": true, "fontFamily": "Calibri", "fontSize": 11, "color":
  {"rgb": "#1F4E78"}}, "fill": {"color": {"rgb": "#DDEBF7"}}, "borders":
  {"bottom": {"style": "thin", "color": {"rgb": "#808080"}}}, "align": {"horizontal": "center",
  "wrap": true}, "numberFormat": "0.0%", "protection": {"locked": false}}`. A fill is the shared
  fill: `{"color": …}`, `{"none": true}` or `{"pattern": {"preset": "percent50", "fg", "bg"}}`;
  raised and lowered text is the font's `baseline` (`0.3`, `-0.25`), an indent `align.indentLevel`. `row.setHeight`'s
  `height`, `column.setWidth`'s `width` and `page.pageSetup`'s margins are points (72 to the inch);
  `sheet_inspect`'s `rowHeights` and `colWidths` are points too.
- **Colours** are colour objects, in stored values and command parameters alike:
  `{"rgb": "#C00000"}` or `{"theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}]}`; never a string.
- **Document properties** are the workbook's `properties` (`title`, `author`, …, `custom`).
- **Shapes** are the shared drawing object: `drawing.describe` answers, member for member, what
  the sheet stores (`kind` `shape`, `textBox` or `ink`; the outline is `geometry`'s preset name or
  custom paths; `fill`, `stroke` and `effects`). `drawing.format` and `drawing.insert` take the
  same JSON, and a shape's `frame` (`x`, `y`, `width`, `height`, `rotation`, `flipH`, `flipV`, in
  points and degrees). A shape's `text` is the shared text object (`paragraphs` with `align` and
  `runs` with `fontFamily`, `fontSize`, `bold`, `italic`, `underline` (a word: `"single"`),
  `color`). A chart is `drawing.insert {kind: "chart", range, chart: {kind, grouping, title,
  legend}}` (`grouping`: `clustered`, `stacked`, `percentStacked`); `drawing.chart` changes what
  `drawing.describe` reads: kind, grouping, title, legend, `labels {value, position}`, `axes`
  (each by its `id`: 1 the category axis, 2 the value axis, 4 the secondary value axis once a
  series is `secondary`; `title`, `min`, `max`, `majorGridlines`), `text` (`fontSize`, `color`,
  `fontFamily`, `bold`) and series colours. A described chart, given `range`, inserts as described.
  A picture reads `{"kind": "picture", "frame": …, "picture": {"media": "kition-asset:…",
  "description": "Logo"}}`; `drawing.insert` takes that back (`picture: {media}` copies a picture
  the workbook holds) or a new image file, `picture: {path, description}`. It moves and resizes
  with `drawing.transform`; `drawing.format {picture: {description}}` changes its text.
- `sheet_inspect` answers the whole workbook in `content`, each value in the form the command that
  writes it takes: the sheet the workbook opens on, and the others in `otherSheets`. A sheet has its
  `id`, `name` and `range`, and:
  - `rows`: each starts with its row number, counted from 1, then the cells' **values**, up to the
    last one there is (all of them in a range you name). A formula cell shows its computed value; a
    date is its text (`"2027-04-18"`).
  - `formulas`: by the cells that hold them. A formula filled over cells is listed once, as the
    first of them has it: `{"D3:D9": "=C3*1.1"}`. To write that, set D3 and `edit.autoFill` the rest.
  - `ranges`: which cells have which `format`; `formats` lists each once, as the `style` of
    `format.set`. Cells in no range have the workbook's default.
  - `merges`, `validations` (as `data.validation` takes them), `tables`, `pivots`, `drawings`, and of
    a protected sheet `unlocked`, the cells that take a value.

  A long sheet or a range with many formulas, merges or validation rules is cut between
  rows or columns. The `more` hint says how to read the rest: `target: {"id":
  "sheet:2", "range": "A101:F180"}` shows that sheet and range without making the sheet active. A
  text past 200 characters ends in `…` and `lengths` has its length by cell: read its `range` for
  all of it before you write it back.
- Diagnostics name their `sheet` and `cell` (or range) in `target`.

## Where a step acts: `target`, `at` and `on`

Nothing a call does depends on, or leaves behind, the sheet or cells the person has active or
selected: name them.

- A `sheet_run` step is `{command, params?, on?, at?}`. The run's `target` is the sheet every
  step acts in; a step's `at.part` overrides it for that step. A sheet is named by its id alone,
  as `sheet_inspect` lists it: `{"id": "sheet:2"}`.
- `on` names what the step acts on: **cells** as A1 ranges (`["B2:D10"]`) **or drawing objects**
  by id (`["drawing:5"]`), never both in one step. It goes into the command's own parameter for it
  (`range`, `ids`, `id` or `chart`); do not give that parameter too. Cells in `on` without a sheet
  need `target` or `at.part` when the workbook has more than one sheet.
- A command given its sheet or range acts there and leaves the active sheet and the selection as
  they were, also when it fails. A sheet you insert (`sheet.insert`) is where the next steps of the
  same run land when they name no sheet, so "insert a sheet, then fill it" works in one run. A later
  call names it by the id `sheet.insert` answered: `"target": {"id": "sheet:2"}`.
- The file saves the person's active sheet and cell, never where the run worked.

## Previews of a named range

`sheet_inspect` with `"preview": true` draws `target`: `{"id": "sheet:2", "range": "A1:H30"}`.
Without a sheet it draws the first sheet, never the active one; without a range, the sheet's used
range, cut to 5000 cells (`preview.capped` says so). The picture has the row numbers and column
letters. `scale` (at most 4) and `maxSize` (the longest side in pixels) set its size. A range of
more than 5000 cells is refused: ask for a smaller one, and read values with `sheet.read`.
A `sheet_check` diagnostic's `target` (`{"part": "sheet:1", "cell": "B7"}`) previews as it is given;
a target with a `path` names a defined name, which has no picture.

## What a call changed, and what others changed

- **Receipts.** A successful `sheet_run` answers `changes`: `created`, `changed`,
  `moved` and `deleted`, naming sheets (`sheet:2`) and drawing objects (`drawing:5`) by the ids
  `sheet_inspect` lists, and `diagnostics: {new, resolved}`. Cell edits name their positional cell
  object; read the range back with `sheet.read` to see the values.
- **Pass the latest `revision` as `basis`.** Every answer of inspect, query and run has a
  short `revision`. Pass the last one as `basis` on your next call: the answer then says what
  others (people, other agents, changes made in the file) changed since, in `others`.
- **A `conflict`** (retryable) means others changed what the write acts on since your `basis`.
  Nothing was run. Read `others` and `conflicts`, decide again, and send the call with the
  `revision` the refusal gives as `basis`. Do not undo others' changes. A write that replaces a
  value holds the value it observed: when someone changed that value since, it is refused
  `changed`; an address whose cell moved is refused `relocated`; a deleted object, `deleted`.
  Some commands hold more than they read (a conservative hold), so a change near them can refuse
  them too: read again and retry.

## Common tasks

- `range.setValues` `{"range": "C1", "values": [[...], ...]}` writes rows starting at the range's
  top-left cell. Values are numbers, strings, booleans and `null`; a string that starts with `=` is
  a formula. Each row is a list, also for one column: `[["a"], ["b"]]`.
- For a values-only copy, a General cell keeps zero-padded digit strings, digit strings longer
  than 15 digits and codes like `"1E3"` (digits on both sides of E or e) as text. Any other digit
  string, like `"12"`, is a number, whatever is written beside it. Send quantities as numbers.
  To keep all text literal, including a date or a single `"12"`, first set the destination to
  text with `format.set` and `{"style":{"numberFormat":"@"}}`. Use `edit.copy` and `edit.paste` in the same run to copy the cells with their formats.
- Write a **formula** when the value depends on other cells (totals, ratios, lookups). Write a
  number only when the person gave a number. A total typed as `300` instead of `=SUM(B2:B4)` stops
  updating.
- `sheet.read` answers values; with `"formulas": true` formulas, with `"formatted": true` the text
  each cell shows.
- `cell.get {cell}` answers one cell's `style`, rich text (`runs`), array formula (`array`),
  comment and link; `range.setValues` takes the runs and the array formula back in that form.

## Example: fix a division by zero the check reports

After `range.setValues {"range": "C3", "values": [[0]]}`, `sheet_check` answers:

```json
{ "diagnostics": [{ "code": "sheet.formula-error", "severity": "error",
  "message": "Data!D3 evaluates to #DIV/0!: =B3/C3", "target": { "part": "sheet:1", "cell": "D3" } }] }
```

Guard the formula instead of deleting it:

```json
sheet_run { "path": "sales.xlsx", "target": { "id": "sheet:1" },
  "steps": [{ "command": "range.setValues", "params": { "range": "D3", "values": [["=IF(C3=0,\"\",B3/C3)"]] } }] }
```

`sheet_check` then finds nothing wrong.

## Example: edit two sheets in one run

```json
sheet_run {
  "path": "budget.xlsx",
  "steps": [
    { "command": "range.setValues", "at": { "part": { "id": "sheet:1" } },
      "params": { "range": "A5", "values": [["Total", "=SUM(B2:B4)"]] } },
    { "command": "format.set", "params": { "range": "Notes!A1:D1", "style": { "font": { "bold": true } } } }
  ]
}
```

Each step lands on its own sheet; nothing else moves.

## Pitfalls

- **Values or formulas:** `content.rows` and a plain `sheet.read` show computed values. Look in the
  sheet's `formulas` before you write over a cell: a value typed there ends its formula.
- **Name the sheet:** a step with no `target`, `at.part`, `sheet` or `Sheet!` range acts on the
  sheet the file opens on (or one the run inserted). Name the sheet when the workbook has more than
  one; `sheet.activate` is never needed to edit another sheet.
- **Positions move:** a sheet's `index` changes when sheets move, and A1 addresses below inserted
  or deleted rows change; ids (`sheet:2`, `drawing:5`) do not.
- **Merges:** a merge keeps only its top-left value and clears the rest: read `cleared` in the answer
  of `cell.merge`. A range that covers only part of merged cells is refused: `cell.unmerge` them
  first, or merge the whole range. A move, copy or paste that would hide a value or formula under a
  merge already at the destination is refused. Use its top-left cell or unmerge it first. Copying
  a whole merged range keeps its original content, including any covered values. Direct writes
  with `range.setValues` can still address a covered cell, so check for merges before writing.

## Checks

`sheet_check` lists what is wrong with the workbook. Each diagnostic has a stable `code`, a
`severity` (`error`, `warning` or `info`), a `message`, a `target` and, for some, a `fix`: a
command step to run as it is. Act on the code, not on the message. A `fix` is a suggestion: run it
only when it is what the person asked for. Every code the kit reports is on the
[checks page](/kits/sheet/checks/).

- `sheet.formula-error` (error): a formula ends in `#DIV/0!`, `#VALUE!` or `#REF!`. `#N/A` is
  reported as a warning, since lookups use it on purpose. Fix the formula or guard it.
- `sheet.circular-reference` (error): a formula refers to itself.
- `sheet.broken-name` (error): a defined name points nowhere (`#REF!`, a deleted sheet). Fix the
  name's formula or delete it.
- `sheet.merge-hides-data` (warning): a merge hides other values. Its `fix` is
  `cell.unmerge` on the sheet and range named by the check, even if another sheet is active.
- `sheet.reference-outside-data` (warning): a formula reads one empty cell beyond the sheet's data,
  often a typo (`Z900` instead of `B9`). Ranges such as `SUM(A1:A1000)` are not reported.
- `sheet.missing-glyph` (warning): a cell's text has characters no font the renderer has draws
  (✓ and ✗ in Carlito); they show as empty boxes. Use other characters or add a font that has them.
- `sheet.font-substituted` (info): cells are set in a font the renderer has no face for, so their
  text takes other widths than with the font itself; the host adds the font (for Calibri, Carlito).
