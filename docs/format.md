# The sheet file format

What a Kition Sheet document holds. The object types, their fields and the shapes of their values
are generated from the kit's schema (`crates/kdm/kdm-model/model/schema.json`); the other sections
are written by hand. The layers this page builds on are in kition-base's
`docs/platform/data-architecture.md`.

## The file and its entries

A workbook is an Excel workbook, `.xlsx` (and `.xlsm`, `.xltx`, `.xltm`): a new workbook is one,
and the `.xlsx` is read into the model and written from it. An `.xlsx` embeds no KDM state and
carries no Kition identity: no document id and no user id of the host. `.xlsb`, `.ods`, `.csv` and the other formats `kit.json` lists are read only.

The kit's own file, `.ksheet`, is written only when a person asks for it (File > Save as Kition
Sheet) and by Kition One. It is the Kition document file of `KitModel` M25 to M27:

- media type `application/vnd.kition.sheet+zip`, `meta.json` format `kition.sheet`, kit `kit.sheet`;
- a ZIP whose first entry is the stored `mimetype`, then `meta.json` (format, kit, KDM and schema
  versions, the document id) and `content.json`, the KDM state's content in the shape this page
  describes; other entries with safe names are kept byte for byte. The kit adds one entry, and only
  for a workbook in manual calculation: `results.json`, below;
- refused as `not-a-sheet` (no `mimetype` naming this media type, or a `meta.json` naming another
  format), `newer-version` (a newer format version) or `damaged`.

`content.json` holds the state and no history: no formula results (they are calculated again on
open), no picture bytes (asset references), no view state (active sheet, zoom, selection, scroll),
no record of row and column moves (`axisChanges`, `axisHistory`, which the live KDM state keeps to
order collaborators' changes), and no deleted row or column that nothing names.

In manual calculation a formula shows its last result until the person calculates, so nothing in
`content.json` gives it. `results.json` has these results, by sheet and cell, and the SHA-256 of the
`content.json` that they are of:

```json
{"content": "9f86d0…", "sheets": {"Pay": {"B1": 125, "B2": {"error": "#N/A"}}}}
```

They stay as the file opens. Beside another content they are left out, and the formulas are calculated.

## The kit's own value types

Every value the kit stores beside the shared types is described under its field below, and the
shapes that recur are defined once under Definitions (`CellFormat`, `Anchor`, `LineInfo`,
`Threshold`, ...). What those tables do not say:

- **Line tokens and positions.** A row or column is a `Row` or `Column` object; a position names lines
  by object id: `r,c` a cell, `r;r,c;c` a range (`*` for a whole axis), `r` a line, with `#n` for
  a line by index below the stored ones (a page break at row 500,000). An object's anchor names its
  cell as `[row, column]` line tokens.
- **Formulas in id form.** A formula, a validation's or a conditional format's operand, a chart's
  `{"ref": ...}` and a link to a place in the workbook store each reference as
  `⟦@<sheet>|<kind>|<lines>⟧` (kinds `c` cell, `r` range, `R` rows, `C` columns), naming the sheet
  and every line by object id, so inserting rows changes no stored formula. A cell's `input` is one
  string: `=` and a formula, a number, `TRUE`/`FALSE`, an error, or text behind a `'`.
- **Cell keys.** A sheet's `cells` and `hyperlinks` maps are keyed `<rowObject>:<columnObject>`;
  its `shapes` and `charts` maps `drawing:<id>`. The workbook's `styles` are keyed by a hash of the
  format; cells, rows and columns name their format by that key.
- **A style's value.** A `Style` object's `value` is a `TableStyle` when it holds `name` (the
  object's `kind` is `table`), and a `CellFormat` otherwise (`kind` left out or `cell`).
- **A cell format**: the minimal file below holds the default one, in the workbook's `styles`.

## Units

The units of `KitModel` M29, and the spreadsheet's own:

- Lengths are points: an object's anchor offsets and size, a row's height and a column's width
  (`info.size`, `defaultRowHeight`, `defaultColWidth`), page margins, the workbook window, a form
  control's corner offsets, a shape's pen width and effects. A column's width is a length, not a
  number of characters.
- Angles are degrees, clockwise (a shape's `rot`).
- Ratios are fractions, 1 being 100%: the print scale, the window's tab share, a colour's tint,
  a run's `baseline`.
- Kept in the spreadsheet's own terms: a cell's indent is a level (`indentLevel`); its text
  rotation is degrees from -90 to 90, stacked text being `textDirection: "stacked"`; a conditional format's percent and percentile
  thresholds are 0 to 100 (the operand the rule is written with); outline levels are 0 to 7.

## Kept members

Members the kit keeps for the `.xlsx` and writes back unchanged; an editor or an agent never reads
them:

- `Workbook.props`: `kept` (package parts and relationships the kit does not model, each part's
  bytes an asset reference), `extensions` (extension elements of the workbook and style parts),
  `fileVersion`, `view` (the workbook window).
- `Workbook.theme.raw` (the theme part as written, while the parsed members still say what it
  says) and `Workbook.properties.customXml` (the custom properties part).
- `Sheet.props`: `kept` (the sheet part's elements and relationships; the cells that the elements
  name are range tokens), `diagrams` (smart graphics, their parts as asset references) and
  `formControls`.
- `Image.props.blipExt`; `Sheet.autoFilter.extra` (attributes of other namespaces).
- A shape's `textKept`, `styleRefs`, `adjustKept`, `gradientKept`, `strokeGradientKept`; a chart's
  `kept`.

A colour is stored as the shared colour only (`kdm.Color`): a file's spelling of it (a legacy
palette index, a tint finer than a thousandth) is not kept, so such a colour is written back as the
colour it is.

## What can be linked to

A link to a sheet document names, in its `view`, the `sheet` (by name) and the `cell` (an A1
address or range). The objects an agent addresses have tool ids: `sheet:<id>`, `cell:<address>`,
`name:<key>`, `drawing:<id>` (images, shapes, charts, groups), `table:<key>`, `pivot:<key>`,
`style:<key>`, `thread:<id>`, `comment:<id>`, `row:<key>`, `column:<key>`.

## Round trip

- **`.xlsx`**: read into the model are the cells (values, formulas, rich text, pictures in cells),
  formats, rows and columns, merges, conditional formats, validations, tables, filters, pivot
  tables, sparklines, comments and links, defined names, images, shapes, charts, ink, the theme
  and the document properties. Parts and elements the kit does not model are kept and written
  back as they were (see Kept members). Formula results are not stored: the workbook is calculated
  again on open, and the file written gets the newly calculated values.
- **`.xlsb`, `.ods`**: read into the model; saved as `.xlsx`.
- **`.csv`, `.tsv`**: one sheet of values and formulas; writing one writes the active sheet only,
  without formats.
- **`.ksheet`**: the content as it is, the same document id and object ids; entries the kit does not
  know are written back as they were.

<!-- kition-format:begin (generated by kition-base tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.sheet`, schema version 1). The root type is `Workbook`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Workbook`

tool id `` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `axisFacts` | ref | `AxisFacts` | optional, read-only, owns |
| `cellStyleDefinitions` | map | members `*` | read-only |
| `cellStyles` | json | array of object: `name`, `style` | optional, The named cell styles, in the file's order. |
| `customLists` | json | array of array of string | optional, The custom sort and fill lists, each a list of its words in order. |
| `key` | string |  | optional, read-only |
| `names` | list | `Name` |  |
| `properties` | json | [`office.DocProps`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officedocprops); members `customXml` | optional, "document properties" |
| `props` | json | members `dateSystem`, `calc`, `protectedStructure`, `palette`, `cellStyleInfo`, `view`, `fileVersion`, `tableStyles` and 4 more | optional, The workbook's settings and what the file keeps. |
| `sheets` | list | `Sheet` |  |
| `styleObjects` | list | `Style` | read-only |
| `styles` | map | members `*` |  |
| `theme` | json | [`office.Theme`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetheme); members `raw` | optional |

`Workbook.cellStyleDefinitions` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | A SHA-256 of the named style's definition, keyed by the SHA-256 of its lower-case name: a digest the kit compares, never read as a style. |

`Workbook.cellStyles[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required | The style's name. |
| `style` | [`CellFormat`](#cellformat) |  | required |  |

`Workbook.properties` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `customXml` | string |  |  | The custom properties part as the file wrote it, kept while `custom` still says what it says. |

`Workbook.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `dateSystem` | one of `1900`, `1904` |  | required | The date system: days counted from 1900 or from 1904. |
| `calc` | object: `mode`, `iterative`, `maxIterations`, `maxChange`, `precisionAsDisplayed`, `fullCalcOnLoad` |  | required |  |
| `protectedStructure` | boolean |  | required | Sheets cannot be added, moved or deleted. |
| `palette` | object: `indexed`, `recent` |  |  | The file's own colours. |
| `cellStyleInfo` | object of object: `builtin`, `level`, `customBuiltin`, `hidden`, `excludes` |  |  | What the file says of each named cell style, by name. |
| `view` | object: `x`, `y`, `width`, `height`, `tabsWidth`, `firstVisibleSheet`, `visibility`, `minimized` and 4 more |  |  | The workbook window as the file gave it. |
| `fileVersion` | object: `appName`, `lastEdited`, `lowestEdited`, `rupBuild`, `codeName` |  |  | The versions of the application that wrote the file, as written. |
| `tableStyles` | object: `defaultTable`, `defaultPivot`, `styles` |  |  | The table and pivot table styles the file defines. |
| `extensions` | object: `workbook`, `styles` |  |  | Extension elements kept as written (XML). |
| `kept` | object: `parts`, `package`, `workbook`, `workbookXml`, `codeName` |  |  | Parts of the file the kit does not model, written back as they were. |
| `persons` | array of object: `displayName`, `id`, `userId`, `providerId` |  |  | The persons of the threaded comments as the file listed them, each with its user and provider ids. A person known only by the name a comment gives is not listed. |
| `defaultStyle` | string |  |  | The `styles` key of the file's own Normal style; left out: the kit's default. |

`Workbook.props.calc` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mode` | one of `automatic`, `automaticExceptTables`, `manual` |  | required |  |
| `iterative` | boolean |  | required | Circular references are iterated. |
| `maxIterations` | integer (≥ 0) |  | required |  |
| `maxChange` | number (≥ 0) |  | required |  |
| `precisionAsDisplayed` | boolean |  | required |  |
| `fullCalcOnLoad` | boolean |  |  | The file asked for every formula to be recalculated when it is opened. |

`Workbook.props.palette` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `indexed` | array of `#RRGGBB` |  |  | The legacy indexed colours replacing the built-in ones. |
| `recent` | array of object: `color` |  |  | Recently used colours. |

`Workbook.props.cellStyleInfo` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `builtin`, `level`, `customBuiltin`, `hidden`, `excludes` |  | required |  |

`Workbook.props.view` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number | points |  |  |
| `y` | number | points |  |  |
| `width` | number (≥ 0) | points |  |  |
| `height` | number (≥ 0) | points |  |  |
| `tabsWidth` | number (≥ 0, ≤ 1) | fraction |  | The share of the window the sheet tabs take. |
| `firstVisibleSheet` | integer (≥ 0) |  |  | The first sheet tab shown. |
| `visibility` | one of `visible`, `hidden`, `veryHidden` |  |  |  |
| `minimized` | boolean |  |  |  |
| `showHorizontalScroll` | boolean |  |  |  |
| `showVerticalScroll` | boolean |  |  |  |
| `showSheetTabs` | boolean |  |  |  |
| `autoFilterDateGrouping` | boolean |  |  |  |

`Workbook.props.fileVersion` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `appName` | string |  |  |  |
| `lastEdited` | string |  |  |  |
| `lowestEdited` | string |  |  |  |
| `rupBuild` | string |  |  |  |
| `codeName` | string |  |  |  |

`Workbook.props.tableStyles` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `defaultTable` | string |  |  |  |
| `defaultPivot` | string |  |  |  |
| `styles` | array of [`TableStyle`](#tablestyle) |  |  |  |

`Workbook.props.extensions` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `workbook` | array of string |  |  |  |
| `styles` | array of string |  |  |  |

`Workbook.props.kept` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `parts` | array of [`KeptPart`](#keptpart) |  |  |  |
| `package` | array of [`KeptRel`](#keptrel) |  |  |  |
| `workbook` | array of [`KeptRel`](#keptrel) |  |  |  |
| `workbookXml` | array of string |  |  |  |
| `codeName` | string |  |  |  |

`Workbook.props.persons[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `displayName` | string |  | required |  |
| `id` | string |  | required | The person's id in the file, which threaded comments name. |
| `userId` | string |  |  |  |
| `providerId` | string |  |  | Who knows the person by `userId`; `None`: known by name. |

`Workbook.styles` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `order`, `style` |  | required | A cell format, keyed by a hash of its content. |

`Workbook.styles.*` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `order` | integer (≥ 0) |  | required | Its place in the style table. |
| `style` | [`CellFormat`](#cellformat) |  | required |  |

`Workbook.theme` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `raw` | string |  |  | The theme part as the file wrote it. |

### `AxisChange`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `change` | json | [`LineChange`](#linechange) | optional, read-only |

### `AxisFacts`

tool id `axis:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | read-only |

### `Cell`

tool id `cell:` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `array` | string |  | optional |
| `by` | string |  | optional, read-only |
| `input` | string |  | optional, "cell entry" |
| `key` | string |  | optional, read-only |
| `label` | string |  | optional, read-only |
| `picture` | json | [`kdm.AssetRef`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmassetref); members `altText` | optional |
| `style` | string |  | optional |
| `text` | text | rich text (marks below) | "cell text" |

`Cell.picture` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `altText` | string |  | required | The picture's alternative text. |

`Cell.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `baseline` | after | number | fraction |
| `bold` | after | boolean |  |
| `charset` | after | integer (≥ 0) |  |
| `color` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |
| `extra` | after | object: `outline`, `shadow`, `condense`, `extend` |  |
| `fontClass` | after | integer (≥ 0) |  |
| `fontFamily` | after | string |  |
| `fontSize` | after | number | points |
| `italic` | after | boolean |  |
| `strikethrough` | after | one of `none`, `single`, `double` |  |
| `themeFont` | after | one of `major`, `minor` |  |
| `underline` | after | one of `none`, `single`, `double`, `singleAccounting`, `doubleAccounting` |  |

### `Chart`

tool id `drawing:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `frame` | json | [`Anchor`](#anchor) | optional, position, "chart anchor" |
| `key` | integer |  | optional, read-only |
| `parts` | map | entries are the members of [`office.Chart`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officechart); entries `id` | The chart, one entry per member of the shared chart, and its drawing id. |
| `sheet` | ref | `Sheet` | position |
| `z` | number |  | optional, position |

`Chart.parts` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required | The chart's drawing id on its sheet. |

### `Column`

tool id `column:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `gone` | boolean |  | optional, position |
| `index` | integer |  | optional, read-only, position |
| `info` | json | [`LineInfo`](#lineinfo); members `width` | optional, "column settings" |
| `key` | string |  | optional, read-only |

`Column.info` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number (≥ 0, ≤ 1350) | points |  | The column's width; left out: the sheet's default. |

### `Comment`

tool id `comment:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `author` | string |  | "author's principal" |
| `body` | text | plain text | "comment text" |
| `created` | string |  | optional, "when it was written" |
| `mentions` | json | array of object: `person`, `id`, `start`, `length` | optional, The people the comment mentions. |
| `name` | string |  | optional, "author's name" |
| `person` | string |  | optional, "writer's person in the file", The writer's id in the workbook's persons; left out: the person the writer's name makes. |
| `uid` | string |  | optional, "id in the file", The comment's id in the threaded comments part (a note's `xr:uid`); left out: one is made when the file is written. |
| `written` | string |  | optional, "when the file says it was written", The threaded comment's time as the file gives it (`dT`, `xsd:dateTime`); left out: none is written. |

`Comment.mentions[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `person` | string |  | required | The person mentioned, by their id in the workbook's persons. |
| `id` | string |  | required | The mention's id. |
| `start` | integer (≥ 0) |  | required | The first character of the text that names them. |
| `length` | integer (≥ 0) |  | required | How many characters name them. |

### `CommentThread`

tool id `thread:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor) | "where the thread is" |
| `comments` | list | `Comment` |  |
| `hidden` | boolean |  | optional, "shown only on hover", Left out: hidden. |
| `kind` | enum | one of `note`, `thread` | optional, "note or thread" |
| `note` | text | rich text (marks below) | "note as the file's runs", A note's text as the file's runs, with the writer's name line a note starts with; empty: the first comment's body as one plain run. |
| `range` | json | [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor) | optional, "the cells it is about", A thread about a range of cells, not only its own: the range as five ids (`ids`: the sheet, then the range's top row, left column, bottom row and right column objects); left out: its cell alone. |
| `resolved` | boolean |  | optional, "resolved" |
| `shape` | json | members `anchor`, `style`, `fill`, `stroke` | optional, A note's box; left out: the default box beside the cell. |

`CommentThread.note` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `baseline` | after | number | fraction |
| `bold` | after | boolean |  |
| `charset` | after | integer (≥ 0) |  |
| `color` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |
| `extra` | after | object: `outline`, `shadow`, `condense`, `extend` |  |
| `fontClass` | after | integer (≥ 0) |  |
| `fontFamily` | after | string |  |
| `fontSize` | after | number | points |
| `italic` | after | boolean |  |
| `strikethrough` | after | one of `none`, `single`, `double` |  |
| `themeFont` | after | one of `major`, `minor` |  |
| `underline` | after | one of `none`, `single`, `double`, `singleAccounting`, `doubleAccounting` |  |

`CommentThread.shape` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `anchor` | array of integer |  | required | The legacy drawing's anchor: left column, offset, top row, offset, right column, offset, bottom row, offset (pixels), the columns and rows counted from the note's cell. |
| `style` | string |  | required | The box's place and size as the legacy drawing's style. |
| `fill` | string |  | required | The box's fill colour as the legacy drawing writes it. |
| `stroke` | string |  |  | The box's border colour as the legacy drawing writes it; left out: none given. |

### `ConditionalFormat`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `priority` | integer |  |  |
| `ranges` | json | array of [`RangeToken`](#rangetoken) | The ranges the format applies to. |
| `rule` | json | object tagged by `kind`: `cellValue`, `expression`, `containsText`, `notContainsText`, `beginsWith`, `endsWith`, `blanks`, `noBlanks`, `errors`, `noErrors`, `duplicate`, `unique` and 6 more | The rule, told by `kind`; its formulas in id form. |
| `stopIfTrue` | boolean |  |  |

`ConditionalFormat.rule` variants:

Told apart by `kind`:
- `cellValue`: `operator`: one of `between`, `notBetween`, `equal`, `notEqual`, `greaterThan`, `lessThan`, `greaterThanOrEqual`, `lessThanOrEqual`; `value`: string; `secondValue`: string (optional); `style`: [`CellFormat`](#cellformat)
- `expression`: `formula`: string; `style`: [`CellFormat`](#cellformat)
- `containsText`: `text`: string; `style`: [`CellFormat`](#cellformat)
- `notContainsText`: `text`: string; `style`: [`CellFormat`](#cellformat)
- `beginsWith`: `text`: string; `style`: [`CellFormat`](#cellformat)
- `endsWith`: `text`: string; `style`: [`CellFormat`](#cellformat)
- `blanks`: `style`: [`CellFormat`](#cellformat)
- `noBlanks`: `style`: [`CellFormat`](#cellformat)
- `errors`: `style`: [`CellFormat`](#cellformat)
- `noErrors`: `style`: [`CellFormat`](#cellformat)
- `duplicate`: `style`: [`CellFormat`](#cellformat)
- `unique`: `style`: [`CellFormat`](#cellformat)
- `top`: `bottom`: boolean; `percent`: boolean; `count`: number (≥ 0); `style`: [`CellFormat`](#cellformat)
- `aboveAverage`: `below`: boolean; `equal`: boolean; `standardDeviations`: integer (≥ 0); `style`: [`CellFormat`](#cellformat)
- `timePeriod`: `period`: string; `style`: [`CellFormat`](#cellformat)
- `colorScale`: `stops`: array of object: `threshold`, `color`
- `dataBar`: `min`: [`Threshold`](#threshold); `max`: [`Threshold`](#threshold); `color`: [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) (optional); `gradient`: boolean; `showValue`: boolean
- `iconSet`: `set`: string; `thresholds`: array of [`Threshold`](#threshold); `reverse`: boolean; `showValue`: boolean

`ConditionalFormat.rule.stops[]` members (variant `colorScale`):

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `threshold` | [`Threshold`](#threshold) |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | Left out: automatic. |

### `Group`

read-only (kept as read); tool id `drawing:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `id` | integer |  | read-only, The group's drawing id (`drawing:<id>`). |
| `members` | json | array of string | read-only, The drawings the group holds. |
| `sheet` | ref | `Sheet` | read-only, position |

### `Image`

tool id `drawing:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `asset` | json | [`kdm.AssetRef`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmassetref) | optional |
| `frame` | json | [`Anchor`](#anchor) | optional, position, "picture anchor" |
| `id` | integer |  | optional, read-only, The drawing id, unique in the workbook (`drawing:<id>`): the object's one id. |
| `props` | json | members `mime`, `altText`, `blipExt`, `crop`, `adjust` | optional |

`Image.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `mime` | string |  | required |  |
| `altText` | string |  | required |  |
| `blipExt` | string |  |  | The picture's extension elements, kept as written. |
| `crop` | [`office.Crop`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officecrop) |  |  |  |
| `adjust` | [`office.Picture.Adjust`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepictureadjust) |  |  |  |

### `Merge`

read-only (kept as read).

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `range` | string |  | read-only |

### `Name`

tool id `name:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `formula` | string |  | "formula" |
| `key` | string |  | optional, read-only |
| `name` | string |  | "defined name" |
| `props` | json | members `comment`, `hidden` | optional |
| `scope` | ref | `Sheet` | optional |

`Name.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `comment` | string |  | required |  |
| `hidden` | boolean |  | required |  |

### `Pivot`

read-only (kept as read); tool id `pivot:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `at` | string |  | read-only, The top-left cell of the pivot table's body. |
| `key` | string |  | read-only |
| `lastRange` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `props` | json | members `rows`, `columns`, `values`, `filters`, `layout`, `grandTotalsRows`, `grandTotalsColumns`, `subtotals` and 3 more | read-only |
| `source` | string |  | read-only |

`Pivot.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rows` | array of [`PivotField`](#pivotfield) |  | required |  |
| `columns` | array of [`PivotField`](#pivotfield) |  | required |  |
| `values` | array of object: `sourceColumn`, `function`, `name`, `showAs`, `numberFormat` |  | required |  |
| `filters` | array of object: `sourceColumn`, `selected` |  | required |  |
| `layout` | one of `compact`, `outline`, `tabular` |  | required |  |
| `grandTotalsRows` | boolean |  | required |  |
| `grandTotalsColumns` | boolean |  | required |  |
| `subtotals` | boolean |  | required |  |
| `subtotalsTop` | boolean |  | required |  |
| `style` | string |  | required |  |
| `showHeaders` | boolean |  | required |  |

`Pivot.props.values[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `sourceColumn` | string |  | required |  |
| `function` | one of `sum`, `count`, `average`, `max`, `min`, `product`, `countNumbers`, `stdDev`, `stdDevP`, `var`, `varP` |  | required |  |
| `name` | string |  | required |  |
| `showAs` | one of `normal`, `percentOfGrandTotal`, `percentOfColumnTotal`, `percentOfRowTotal`, `runningTotal`, `rank` |  | required |  |
| `numberFormat` | string |  |  |  |

`Pivot.props.filters[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `sourceColumn` | string |  | required |  |
| `selected` | array of string |  |  | The items shown; left out: all. |

### `Row`

tool id `row:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `gone` | boolean |  | optional, position |
| `index` | integer |  | optional, read-only, position |
| `info` | json | [`LineInfo`](#lineinfo); members `height`, `filtered` | optional, "row settings" |
| `key` | string |  | optional, read-only |

`Row.info` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `height` | number (≥ 0, ≤ 409.5) | points |  | The row's height; left out: the sheet's default. |
| `filtered` | boolean |  |  | A filter hid the row, not a person: SUBTOTAL leaves it out with every function number. Only with `hidden`. |

### `Shape`

tool id `drawing:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `adjustKept` | json | array of object: `name`, `fmla` | optional, Geometry guides as the file wrote them. |
| `connection` | json | members `start`, `end` | optional, The shapes a connector joins. |
| `effects` | json | [`office.Effects`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeeffects) | optional, Left out: none. |
| `fill` | json | [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill) | optional, Left out: not filled. |
| `frame` | json | [`Anchor`](#anchor); members `rotation`, `flipH`, `flipV` | optional, position, "drawing anchor" |
| `geometry` | json | [`office.Geometry`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officegeometry) | optional, Its outline. Left out: a rectangle. |
| `gradientKept` | json | [`GradientKept`](#gradientkept) | optional |
| `groups` | json | array of integer (≥ 0) | optional, The groups it is in, outermost first, by drawing id. |
| `id` | integer |  | optional, read-only, The drawing id, unique in the workbook (`drawing:<id>`): the object's one id. |
| `ink` | json | array of [`office.InkStroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeinkstroke) | optional, An ink shape's strokes. |
| `kind` | enum | one of `shape`, `textBox`, `icon`, `ink` | optional, Left out: shape. |
| `paragraphs` | json | array of [`office.Paragraph`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeparagraph) | optional, Each paragraph's properties (office.Paragraph without runs), in order. Left out: none set. |
| `sheet` | ref | `Sheet` | position |
| `stroke` | json | [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke) | optional, Its outline's pen. Left out: none set. |
| `strokeGradientKept` | json | [`GradientKept`](#gradientkept) | optional |
| `styleRefs` | string |  | optional, The shape's style references XML, as written. |
| `text` | text | rich text (marks below) |  |
| `textFrame` | json | [`office.TextBody`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbody) | optional, The text's frame (TextBody without paragraphs). Left out: none set. |
| `textKept` | string |  | optional, The file's text body XML, kept while it still reads as the text. |
| `z` | number |  | optional, position |

`Shape.adjustKept[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `fmla` | string |  | required |  |

`Shape.connection` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `start` | [`ConnectionEnd`](#connectionend) |  |  |  |
| `end` | [`ConnectionEnd`](#connectionend) |  |  |  |

`Shape.frame` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rotation` | number (≥ 0, ≤ 360) | degrees | required | Turn clockwise about the centre. |
| `flipH` | boolean |  | required | Mirrored left to right. |
| `flipV` | boolean |  | required | Mirrored top to bottom. |

`Shape.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `baseline` | after | number | fraction |
| `bold` | after | boolean |  |
| `caps` | after | one of `none`, `small`, `all` |  |
| `color` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |
| `effects` | after | [`office.Effects`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeeffects) |  |
| `field` | none | string |  |
| `fill` | after | [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill) |  |
| `fontFamily` | after | string |  |
| `fontFamilyComplexScript` | after | string |  |
| `fontFamilyEastAsian` | after | string |  |
| `fontFamilySymbol` | after | string |  |
| `fontSize` | after | number | points |
| `format` | none | string |  |
| `highlight` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |
| `italic` | after | boolean |  |
| `kerningFrom` | after | number | points |
| `language` | after | string |  |
| `link` | none | [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink) |  |
| `proofing` | after | boolean |  |
| `spacing` | after | number | points |
| `strikethrough` | after | one of `none`, `single`, `double` |  |
| `stroke` | after | [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke) |  |
| `themeFont` | after | one of `major`, `minor`, `majorEastAsian`, `minorEastAsian`, `majorComplexScript`, `minorComplexScript` |  |
| `themeFontComplexScript` | after | one of `major`, `minor`, `majorLatin`, `minorLatin`, `majorEastAsian`, `minorEastAsian` |  |
| `themeFontEastAsian` | after | one of `major`, `minor`, `majorLatin`, `minorLatin`, `majorComplexScript`, `minorComplexScript` |  |
| `underline` | after | one of `none`, `single`, `words`, `double`, `thick`, `dotted`, `dottedThick`, `dashed`, `dashedThick`, `longDashed`, `longDashedThick`, `dotDash` and 6 more |  |
| `underlineColor` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |

### `Sheet`

tool id `sheet:` + `sheetId`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `autoFilter` | json | members `range`, `criteria`, `extra` | optional |
| `axisChanges` | list | `AxisChange` | read-only |
| `axisHistory` | json | array of [`LineChange`](#linechange) | optional, read-only, Every row and column insert and delete, in order, as the `AxisChange` objects of `axisChanges` hold them. |
| `cells` | map | members `*`; entries name `Cell` objects | owns |
| `charts` | map | members `*` | read-only, owns |
| `columns` | list | `Column` |  |
| `conditionalFormats` | list | `ConditionalFormat` |  |
| `constraints` | map | members `*` |  |
| `groups` | list | `Group` | read-only |
| `hyperlinks` | map | members `*` |  |
| `images` | list | `Image` |  |
| `merges` | list | `Merge` | read-only |
| `name` | string |  | "sheet name" |
| `pivots` | list | `Pivot` | read-only |
| `props` | json | members `defaultColumnWidth`, `defaultRowHeight`, `hidden`, `lockedHidden`, `showGridlines`, `showHeadings`, `showFormulas`, `showZeros` and 12 more | optional, "sheet settings", The sheet's settings and what the file keeps. |
| `rows` | list | `Row` |  |
| `shapes` | map | members `*` | read-only, owns |
| `sheetId` | integer |  | optional, read-only |
| `sparklines` | list | `Sparkline` | read-only |
| `tables` | list | `Table` |  |
| `validations` | list | `Validation` |  |

`Sheet.autoFilter` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `range` | [`RangeToken`](#rangetoken) |  | required |  |
| `criteria` | array of [`FilterColumn`](#filtercolumn) |  | required | The filter's criteria by column. |
| `extra` | array of object: `name`, `ns`, `value` |  |  | Attributes of other namespaces, kept as written. |

`Sheet.autoFilter.extra[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `ns` | string |  | required |  |
| `value` | string |  | required |  |

`Sheet.cells` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Cell` object's id. Keys are `<rowObject>:<columnObject>`. |

`Sheet.charts` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Chart` object's id. Keys are `drawing:<id>`. |

`Sheet.constraints` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | A SHA-256 of the merges, tables and validations covering the block of cells its key names: what concurrent edits are checked against, never read as content. |

`Sheet.hyperlinks` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `link`, `display`, `written` |  | required |  |

`Sheet.hyperlinks.*` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `link` | [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink) |  | required | Where the cell's link goes: `{kind: "url", url}` out of the workbook, `{kind: "place", sheet: "sheet:<id>", range?}` in it (the range in id form, following the rows and columns inserted before it). |
| `display` | string |  |  | The link's text as the file gave it. Left out: the cell's text. |
| `written` | string |  |  | A place in the workbook as written, read when its sheet is gone. |

`Sheet.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `defaultColumnWidth` | number (≥ 0, ≤ 1350) | points | required | The width of a column without its own. |
| `defaultRowHeight` | number (≥ 0, ≤ 409.5) | points | required | The height of a row without its own. |
| `hidden` | boolean |  | required | The sheet's tab is hidden. |
| `lockedHidden` | boolean |  |  | Hidden, and shown again only by a command, not from the tabs' menu. Left out: false. |
| `showGridlines` | boolean |  | required |  |
| `showHeadings` | boolean |  | required |  |
| `showFormulas` | boolean |  | required |  |
| `showZeros` | boolean |  | required |  |
| `rightToLeft` | boolean |  | required |  |
| `print` | object: `orientation`, `paper`, `margins`, `headerDistance`, `footerDistance`, `printArea`, `otherPrintAreas`, `titleRows` and 11 more |  | required |  |
| `farRows` | array of object: `index`, `info` |  |  | The rows below the stored ones that have settings, by index. |
| `farColumns` | array of object: `index`, `info` |  |  | The columns below the stored ones that have settings, by index. |
| `freeze` | object: `rows`, `columns` |  |  | The frozen rows and columns. |
| `tabColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | Left out: none. |
| `protection` | object: `passwordHash`, `selectLocked`, `selectUnlocked`, `formatCells`, `formatColumns`, `formatRows`, `insertColumns`, `insertRows` and 4 more |  |  | Sheet protection: what stays allowed. |
| `outlineLevels` | object: `rows`, `columns` |  |  | The outline levels shown. |
| `gridlineColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | Left out: the default. |
| `kept` | object: `rels`, `xml`, `controls`, `printerSettings`, `codeName` |  |  | The sheet part's elements that the kit does not model. |
| `diagrams` | array of [`Anchor`](#anchor) object: `id`, `name`, `parts`, `drawingParts` with `id`, `name`, `parts`, `drawingParts` |  |  |  |
| `formControls` | array of object: `vml`, `shapeType`, `control`, `props`, `shapeId`, `kind`, `from`, `to` and 2 more |  |  |  |

`Sheet.props.print` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `orientation` | one of `portrait`, `landscape` |  | required |  |
| `paper` | string |  | required | The paper size, a lower-case word: `a4`, `letter`, `legal`, `a3`, … |
| `margins` | object: `left`, `top`, `right`, `bottom` |  | required | The page's four margins. |
| `headerDistance` | number | points | required | From the page's top edge to the header. |
| `footerDistance` | number | points | required | From the page's bottom edge to the footer. |
| `printArea` | [`RangeToken`](#rangetoken) |  |  |  |
| `otherPrintAreas` | array of [`RangeToken`](#rangetoken) |  |  | The other blocks of a print area of several; they print after `printArea`, each on pages of its own. |
| `titleRows` | object: `first`, `last` |  |  | The rows repeated on every page. |
| `titleColumns` | object: `first`, `last` |  |  | The columns repeated on every page. |
| `scale` | number (≥ 0) | fraction | required | The print scale. |
| `fitTo` | object: `width`, `height` |  |  | Fit to so many pages wide and tall (0: as many as it takes). |
| `gridlines` | boolean |  | required |  |
| `headings` | boolean |  | required |  |
| `centerHorizontally` | boolean |  | required |  |
| `centerVertically` | boolean |  | required |  |
| `header` | string |  | required |  |
| `footer` | string |  | required |  |
| `rowBreaks` | array of [`LineToken`](#linetoken) |  | required | Page breaks before these rows. |
| `columnBreaks` | array of [`LineToken`](#linetoken) |  | required | Page breaks before these columns. |

`Sheet.props.farRows[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `index` | integer (≥ 0) |  | required | The line's index. |
| `info` | [`LineInfo`](#lineinfo) object: `height`, `filtered` with `height`, `filtered` |  | required |  |

`Sheet.props.farColumns[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `index` | integer (≥ 0) |  | required | The line's index. |
| `info` | [`LineInfo`](#lineinfo) object: `width` with `width` |  | required |  |

`Sheet.props.freeze` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rows` | integer (≥ 0) |  | required |  |
| `columns` | integer (≥ 0) |  | required |  |

`Sheet.props.protection` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `passwordHash` | string |  |  | The password's hash, as a decimal string. |
| `selectLocked` | boolean |  | required |  |
| `selectUnlocked` | boolean |  | required |  |
| `formatCells` | boolean |  | required |  |
| `formatColumns` | boolean |  | required |  |
| `formatRows` | boolean |  | required |  |
| `insertColumns` | boolean |  | required |  |
| `insertRows` | boolean |  | required |  |
| `deleteColumns` | boolean |  | required |  |
| `deleteRows` | boolean |  | required |  |
| `sort` | boolean |  | required |  |
| `autoFilter` | boolean |  | required |  |

`Sheet.props.outlineLevels` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rows` | integer (≥ 0) |  | required |  |
| `columns` | integer (≥ 0) |  | required |  |

`Sheet.props.kept` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rels` | array of [`KeptRel`](#keptrel) |  |  |  |
| `xml` | array of string |  |  | The elements as written, but the cells that `protectedRanges`, `scenarios`, `sortState`, `dataConsolidate`, `cellWatches` and `ignoredErrors` name are range tokens, and another sheet that they name is `⟦its object id⟧`. |
| `controls` | array of string |  |  |  |
| `printerSettings` | string |  |  |  |
| `codeName` | string |  |  |  |

`Sheet.props.diagrams[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required |  |
| `name` | string |  |  |  |
| `parts` | array of [`DiagramPart`](#diagrampart) |  | required |  |
| `drawingParts` | array of [`DiagramPart`](#diagrampart) |  |  |  |

`Sheet.props.formControls[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `vml` | string |  | required | Its VML shape, as written. |
| `shapeType` | string |  |  |  |
| `control` | string |  |  |  |
| `props` | string |  |  |  |
| `shapeId` | integer (≥ 0) |  | required |  |
| `kind` | string |  | required | The control's type in lower camel case (`checkbox`, `groupBox`). |
| `from` | object: `cell`, `dx`, `dy` |  | required |  |
| `to` | object: `cell`, `dx`, `dy` |  | required |  |
| `checked` | boolean |  | required |  |
| `text` | string |  | required |  |

`Sheet.shapes` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | The `Shape` object's id. Keys are `drawing:<id>`. |

### `Sparkline`

read-only (kept as read).

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `cell` | string |  | read-only |
| `props` | json | members `kind`, `color`, `markers` | read-only |
| `source` | string |  | read-only |

`Sparkline.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `line`, `column`, `winLoss` |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | Left out: automatic. |
| `markers` | boolean |  | required |  |

### `Style`

read-only (kept as read); tool id `style:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | read-only |
| `kind` | string |  | optional, read-only |
| `name` | string |  | optional, read-only |
| `value` | json | object that is one of `name` | read-only, The style's definition: a table style, which holds its `name`, or a cell format. |

`Style.value` variants:

Told apart by the one member it holds:
- `name`: [`TableStyle`](#tablestyle)
- none of them: [`CellFormat`](#cellformat)

### `Table`

tool id `table:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `columns` | list | `TableColumn` | read-only |
| `key` | string |  | read-only |
| `name` | string |  |  |
| `props` | json | members `headerRow`, `totalRow`, `style`, `bandedRows`, `bandedColumns`, `firstColumn`, `lastColumn`, `filterButton` and 1 more |  |
| `range` | string |  |  |

`Table.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `headerRow` | boolean |  | required |  |
| `totalRow` | boolean |  | required |  |
| `style` | string |  | required | The table style's name. |
| `bandedRows` | boolean |  | required |  |
| `bandedColumns` | boolean |  | required |  |
| `firstColumn` | boolean |  | required |  |
| `lastColumn` | boolean |  | required |  |
| `filterButton` | boolean |  | required |  |
| `criteria` | array of [`FilterColumn`](#filtercolumn) |  |  | The table's filter criteria by column. |

### `TableColumn`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `name` | string |  | "column name" |
| `props` | json | members `totals`, `totalsLabel`, `formula` |  |

`TableColumn.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `totals` | one of `none`, `average`, `count`, `countNums`, `max`, `min`, `sum`, `stdDev`, `var`, `custom` |  | required |  |
| `totalsLabel` | string |  |  | The totals row's label, or its formula in id form for `custom`. |
| `formula` | string |  |  | The calculated column's formula in id form. |

### `Validation`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `ranges` | json | array of [`RangeToken`](#rangetoken) | The ranges the validation applies to. |
| `rule` | json | members `kind`, `operator`, `value`, `secondValue`, `ignoreBlank`, `dropdown`, `inputTitle`, `inputMessage` and 5 more |  |

`Validation.rule` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `any`, `whole`, `decimal`, `list`, `date`, `time`, `textLength`, `custom` |  | required |  |
| `operator` | one of `between`, `notBetween`, `equal`, `notEqual`, `greaterThan`, `lessThan`, `greaterThanOrEqual`, `lessThanOrEqual` |  | required |  |
| `value` | string |  | required | The value, list or formula the rule compares with, formulas in id form. |
| `secondValue` | string |  |  | The other end of `between` and `notBetween`, formulas in id form. |
| `ignoreBlank` | boolean |  | required |  |
| `dropdown` | boolean |  | required |  |
| `inputTitle` | string |  | required |  |
| `inputMessage` | string |  | required |  |
| `showInput` | boolean |  | required |  |
| `errorTitle` | string |  | required |  |
| `errorMessage` | string |  | required |  |
| `errorStyle` | one of `stop`, `warning`, `information` |  | required |  |
| `showError` | boolean |  | required |  |

## Definitions

The value shapes the schema defines once and names by `type` (KitModel M31):

### `Alignment`

A cell format's alignment.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `horizontal` | one of `general`, `left`, `center`, `right`, `fill`, `justify`, `centerAcross`, `distributed` |  | required |  |
| `vertical` | one of `top`, `center`, `bottom`, `justify`, `distributed` |  | required |  |
| `wrap` | boolean |  | required |  |
| `shrink` | boolean |  | required |  |
| `indentLevel` | integer (≥ 0) |  | required | Indent levels. |
| `rotation` | integer (≥ -90, ≤ 90) |  | required | Text rotation in degrees, clockwise. |
| `textDirection` | one of `stacked` |  |  | `stacked`: one letter under another. Left out: along the rotation. |

### `Anchor`

Where an object sits: the cell it starts in by line tokens with its offset, its size and how it follows the cells.

Also has every member of [`Placement`](#placement).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `from` | object: `cell`, `dx`, `dy` |  | required | The cell the object starts in and its offset there. |

`Anchor.from` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `cell` | object: `row`, `column` |  | required | The top-left cell by its row and column line tokens. |
| `dx` | number | points | required | Offset from the cell's left edge. |
| `dy` | number | points | required | Offset from the cell's top edge. |

### `BorderLine`

One edge of a cell's border.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | one of `none`, `thin`, `medium`, `thick`, `dashed`, `dotted`, `double`, `hair`, `mediumDashed`, `dashDot`, `mediumDashDot`, `dashDotDot` and 2 more |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | Left out: automatic. |

### `Borders`

A cell format's borders.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `left` | [`BorderLine`](#borderline) |  | required |  |
| `right` | [`BorderLine`](#borderline) |  | required |  |
| `top` | [`BorderLine`](#borderline) |  | required |  |
| `bottom` | [`BorderLine`](#borderline) |  | required |  |
| `diagonalDown` | [`BorderLine`](#borderline) |  | required | From the top-left corner to the bottom-right. |
| `diagonalUp` | [`BorderLine`](#borderline) |  | required | From the bottom-left corner to the top-right. |
| `vertical` | [`BorderLine`](#borderline) |  |  | Between the cells of a range (a table style's or a conditional format's); left out: none. |
| `horizontal` | [`BorderLine`](#borderline) |  |  | Between the cells of a range; left out: none. |

### `CellFormat`

A cell format: font, fill, borders, alignment, number format and protection. Cells, rows and columns name one by its key in the workbook's `styles`.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `font` | [`Font`](#font) |  | required |  |
| `fill` | [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill) |  | required | The cell's fill: none, a colour, or a pattern (`percent50`, `percent12`, `percent6`, `darkHorizontal`, …). |
| `borders` | [`Borders`](#borders) |  | required |  |
| `align` | [`Alignment`](#alignment) |  | required |  |
| `numberFormat` | string |  | required | The number format code (`0.0%`, `General`). |
| `protection` | object: `locked`, `hidden` |  | required |  |
| `checkbox` | boolean |  |  | The cell shows a check box. |

`CellFormat.protection` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `locked` | boolean |  | required |  |
| `hidden` | boolean |  | required | The formula is hidden when the sheet is protected. |

### `CellRef`

A cell by index.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `row` | integer (≥ 0) |  | required | Row index from 0. |
| `column` | integer (≥ 0) |  | required | Column index from 0. |

### `ConnectionEnd`

One end of a connector.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required | The shape's drawing id. |
| `site` | integer (≥ 0) |  | required | Its connection site. |

### `DiagramPart`

One part of a smart graphic, its bytes as an asset reference.

Also has every member of [`kdm.AssetRef`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmassetref).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `role` | string |  | required | What the part is to the graphic (`data`, `layout`, `quickStyle`, `colors`, `drawing`). |
| `relationshipType` | string |  | required | Its relationship type. |
| `ext` | string |  | required | Its file extension. |

### `FilterColumn`

One column's filter criterion.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `column` | integer (≥ 0) |  | required | The column's offset in the range. |
| `criterion` | object tagged by `kind`: `values`, `custom`, `top`, `average`, `fillColor`, `fontColor`, `dates`, `timePeriod` |  | required | What the column's filter shows, told by `kind`. |

`FilterColumn.criterion` variants:

Told apart by `kind`:
- `values`: `values`: array of string; `blanks`: boolean
- `custom`: `operator`: string; `value`: string; `secondOperator`: string (optional); `secondValue`: string (optional); `and`: boolean
- `top`: `bottom`: boolean; `percent`: boolean; `count`: number (≥ 0)
- `average`: `above`: boolean
- `fillColor`: `color`: [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) (optional)
- `fontColor`: `color`: [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) (optional)
- `dates`: `dates`: array of string; `values`: array of string; `blanks`: boolean
- `timePeriod`: `period`: one of `yesterday`, `today`, `tomorrow`, `lastWeek`, `thisWeek`, `nextWeek`, `lastMonth`, `thisMonth`, `nextMonth`, `lastQuarter`, `thisQuarter`, `nextQuarter` and 20 more

### `Font`

A cell format's font.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `fontFamily` | string |  | required | The typeface. |
| `fontSize` | number (≥ 0) | points | required | The size. |
| `bold` | boolean |  | required |  |
| `italic` | boolean |  | required |  |
| `underline` | one of `none`, `single`, `double`, `singleAccounting`, `doubleAccounting` |  | required |  |
| `strikethrough` | one of `none`, `single` |  | required |  |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | Left out: automatic. |
| `baseline` | number | fraction |  | Raised (0.3, superscript) or lowered (-0.25, subscript) text; left out: on the baseline. |
| `charset` | integer (≥ 0) |  |  | The font's character set, as the file gives it. |
| `themeFont` | one of `major`, `minor` |  |  | The theme font it follows; left out: none. |

### `GradientKept`

Which gradient attributes the file left out, so it is written back the same.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rotWithShapeAbsent` | boolean |  |  |  |
| `scaledAbsent` | boolean |  |  |  |

### `KeptPart`

A package part kept as the file had it: its bytes as an asset reference, its part name in `name`.

Also has every member of [`kdm.AssetRef`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmassetref).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rels` | array of [`KeptRel`](#keptrel) |  |  | The part's own relationships. |

### `KeptRel`

A package relationship kept as the file had it.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | string |  | required | The relationship id. |
| `relationshipType` | string |  | required | The relationship type. |
| `target` | string |  | required | The target part or address. |
| `external` | boolean |  |  | The target is outside the package. |

### `LineChange`

One row or column insert or delete.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | string |  | required | The `AxisChange` object's id. |
| `axis` | one of `rows`, `columns` |  | required |  |
| `count` | integer (≥ 0) |  | required |  |
| `kind` | one of `insert`, `delete` |  | required |  |
| `spans` | array of object: `source`, `start`, `end` |  | required | The lines it inserted before or deleted. |

`LineChange.spans[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `source` | string |  | required | The original axis (empty) or the insertion that made the lines, by id. |
| `start` | integer (≥ 0) |  | required |  |
| `end` | integer (≥ 0) |  | required |  |

### `LineInfo`

A row's or column's settings; the line's size is a row's `height` or a column's `width`, beside them.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `hidden` | boolean |  | required |  |
| `outlineLevel` | integer (≥ 0, ≤ 7) |  | required | Outline level, 0 to 7. |
| `collapsed` | boolean |  | required | Its outline group is collapsed. |
| `style` | string |  |  | The line's style, a key of the workbook's `styles`. |
| `sizeSet` | boolean |  | required | The size was set, not fitted to the content. |

### `LineToken`

A row or column token: the line's object id, or `#` and an index below the stored lines.

Value: string.

### `PivotField`

A pivot table's row or column field.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `sourceColumn` | string |  | required | The source column's header. |
| `sort` | one of `asc`, `desc`, `none` |  | required |  |
| `dateGrouping` | one of `none`, `years`, `quarters`, `months`, `days` |  | required |  |
| `collapsedItems` | array of string |  | required |  |

### `Placement`

An object's size and how it follows the cells; `Anchor` adds the cell it starts in (`from`).

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number (≥ 0) | points | required | Width. |
| `height` | number (≥ 0) | points | required | Height. |
| `mode` | one of `moveAndSize`, `moveOnly`, `absolute` |  | required | How the object follows the cells under it. |
| `oneCell` | boolean |  |  | Anchored to one cell (`oneCellAnchor`); left out: two cells. |

### `RangeToken`

A range token: `r;r,c;c` by line tokens (`*` for a whole axis), or `r,c` for one cell.

Value: string.

### `TableStyle`

A table or pivot table style the file defines: the format of each part of a table.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required | The style's name. |
| `table` | boolean |  |  | It can format a table. |
| `pivot` | boolean |  |  | It can format a pivot table. |
| `uid` | string |  |  |  |
| `elements` | array of object: `kind`, `size`, `style` |  |  |  |

`TableStyle.elements[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | string |  | required | The part of a table it formats (`wholeTable`, `headerRow`, ...). |
| `size` | integer (≥ 0) |  |  | The stripe size. |
| `style` | [`CellFormat`](#cellformat) |  | required |  |

### `Threshold`

A conditional format's threshold: the lowest or highest value, a number, a percent, a percentile, or a formula.

Value: object tagged by `kind`: `min`, `max`, `number`, `percent`, `percentile`, `formula`.

Told apart by `kind`:

- `min`: object
- `max`: object
- `number`: `value`: number
- `percent`: `value`: number (≥ 0, ≤ 1)
- `percentile`: `value`: number (≥ 0, ≤ 1)
- `formula`: `value`: string

## Shared types

The shared types this format stores, defined in kition-base:

- [`kdm.AssetRef`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmassetref)
- [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor)
- [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`office.Chart`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officechart)
- [`office.Crop`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officecrop)
- [`office.DocProps`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officedocprops)
- [`office.Effects`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeeffects)
- [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill)
- [`office.Geometry`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officegeometry)
- [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink)
- [`office.InkStroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeinkstroke)
- [`office.Paragraph`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeparagraph)
- [`office.Picture.Adjust`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepictureadjust)
- [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke)
- [`office.TextBody`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbody)
- [`office.Theme`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetheme)

## Not yet described

The schema describes every value.

<!-- kition-format:end -->

## A minimal file

`content.json` of a new workbook with the number 42 in A1, as the kit stores it; the kit mints new
ids for every workbook (a test checks that this is what it stores, its ids aside):

```json
{
  "docId": "01a24ac7-430f-77b7-bae4-f54c434ba4ef",
  "kdm": 1,
  "kit": "kit.sheet",
  "objects": {
    "01a24ac7-4311-744f-a524-f1bcddfa752f": {
      "$type": "Style",
      "key": "75291d02a51e1ae1290f9423",
      "value": {
        "align": {"horizontal": "general", "indentLevel": 0, "rotation": 0, "shrink": false, "vertical": "bottom", "wrap": false},
        "borders": {
          "bottom": {"style": "none"},
          "diagonalDown": {"style": "none"},
          "diagonalUp": {"style": "none"},
          "left": {"style": "none"},
          "right": {"style": "none"},
          "top": {"style": "none"}
        },
        "fill": {"none": true},
        "font": {
          "bold": false,
          "italic": false,
          "fontFamily": "Calibri",
          "fontSize": 11,
          "strikethrough": "none",
          "underline": "none"
        },
        "numberFormat": "General",
        "protection": {"hidden": false, "locked": true}
      }
    },
    "axis-facts": {"$type": "AxisFacts", "key": "all"},
    "c14iG96prDKzCSCwGM": {"$type": "Cell", "address": "1!A1", "input": "42.0", "label": "sheet:1!A1"},
    "pa6dc5524449ad5e8b45aca3d33fc2ca3": {"$type": "Column", "index": 0, "key": "pa6dc5524449ad5e8b45aca3d33fc2ca3"},
    "pf8269bf6b732f75b598ea5f3c0b5c7d7": {"$type": "Row", "index": 0, "key": "pf8269bf6b732f75b598ea5f3c0b5c7d7"},
    "sheet:1": {
      "$type": "Sheet",
      "cells": {"pf8269bf6b732f75b598ea5f3c0b5c7d7:pa6dc5524449ad5e8b45aca3d33fc2ca3": "c14iG96prDKzCSCwGM"},
      "columns": ["pa6dc5524449ad5e8b45aca3d33fc2ca3"],
      "name": "Sheet1",
      "props": {
        "defaultColumnWidth": 51.75,
        "defaultRowHeight": 14.25,
        "farColumns": [],
        "farRows": [],
        "hidden": false,
        "print": {
          "centerHorizontally": false,
          "centerVertically": false,
          "columnBreaks": [],
          "footer": "",
          "footerDistance": 21.6,
          "gridlines": false,
          "header": "",
          "headerDistance": 21.6,
          "headings": false,
          "margins": { "bottom": 54, "left": 50.4, "right": 50.4, "top": 54 },
          "orientation": "portrait",
          "paper": "a4",
          "rowBreaks": [],
          "scale": 1
        },
        "rightToLeft": false,
        "showFormulas": false,
        "showGridlines": true,
        "showHeadings": true,
        "showZeros": true
      },
      "rows": ["pf8269bf6b732f75b598ea5f3c0b5c7d7"],
      "sheetId": 1
    },
    "workbook": {
      "$type": "Workbook",
      "axisFacts": "axis-facts",
      "cellStyles": [],
      "customLists": [],
      "key": "workbook",
      "properties": {},
      "props": {
        "calc": {
          "iterative": false,
          "maxChange": 0.001,
          "maxIterations": 100,
          "mode": "automatic",
          "precisionAsDisplayed": false
        },
        "dateSystem": "1900",
        "protectedStructure": false
      },
      "sheets": ["sheet:1"],
      "styleObjects": ["01a24ac7-4311-744f-a524-f1bcddfa752f"],
      "styles": {
        "75291d02a51e1ae1290f9423": {
          "order": 0,
          "style": {
            "align": {"horizontal": "general", "indentLevel": 0, "rotation": 0, "shrink": false, "vertical": "bottom", "wrap": false},
            "borders": {
              "bottom": {"style": "none"},
              "diagonalDown": {"style": "none"},
              "diagonalUp": {"style": "none"},
              "left": {"style": "none"},
              "right": {"style": "none"},
              "top": {"style": "none"}
            },
            "fill": {"none": true},
            "font": {
              "bold": false,
              "italic": false,
              "fontFamily": "Calibri",
              "fontSize": 11,
              "strikethrough": "none",
              "underline": "none"
            },
            "numberFormat": "General",
            "protection": {"hidden": false, "locked": true}
          }
        }
      },
      "theme": {
        "colors": {
          "accent1": {"rgb": "#156082"},
          "accent2": {"rgb": "#E97132"},
          "accent3": {"rgb": "#196B24"},
          "accent4": {"rgb": "#0F9ED5"},
          "accent5": {"rgb": "#A02B93"},
          "accent6": {"rgb": "#4EA72E"},
          "dark1": {"rgb": "#000000"},
          "dark2": {"rgb": "#0E2841"},
          "followedHyperlink": {"rgb": "#96607D"},
          "hyperlink": {"rgb": "#467886"},
          "light1": {"rgb": "#FFFFFF"},
          "light2": {"rgb": "#E8E8E8"}
        },
        "fonts": {"major": {"latin": "Calibri"}, "minor": {"latin": "Calibri"}},
        "name": "Classic"
      }
    }
  },
  "schemaVersion": 1
}
```

- `workbook` is the root: its sheets in order, its settings (`props`), the theme, and every cell
  format in `styles`, keyed by a hash of the format. `styleObjects` lists the `Style` objects that
  give each format a tool id (`style:<key>`); they repeat the format and are derived from `styles`.
- `axis-facts` is the kit's holder of derived row and column facts; it holds no content.
- `sheet:1` lists its rows and columns, maps the cell at its row and column objects to the `Cell`
  object, and holds its settings in `props`.
- The `Cell` holds the input `42.0` (a number in its shortest exact form); a text value would be
  its `text` field, a formula `=` and the formula in id form. `address` gives the cell its tool
  id (`cell:1!A1`) and `label` the name it is shown by.
