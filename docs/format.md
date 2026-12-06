# The sheet file format

What a Kition Sheet document holds. The object types, their fields and the shapes of their values
are generated from the kit's schema (`crates/kdm/kdm-model/model/schema.json`); the other sections
are written by hand. The layers this page builds on are in kition-sdk's
`docs/platform/data-architecture.md`.

## The file and its entries

A workbook is an Excel workbook, `.xlsx` (and `.xlsm`, `.xltx`, `.xltm`): a new workbook is one,
and the `.xlsx` is read into the model and written from it. An `.xlsx` embeds no replica; it
carries the document's id in a custom XML part (`urn:kition:sheet:1`), so the file reopens as the
same document. `.xlsb`, `.ods`, `.csv` and the other formats `kit.json` lists are read only.

The kit's own file, `.ksheet`, is written only when a person asks for it (File > Save as Kition
Sheet) and by Kition One. It is the Kition document file of `KitModel` M25 to M27:

- media type `application/vnd.kition.sheet+zip`, `meta.json` format `kition.sheet`, kit `kit.sheet`;
- a ZIP whose first entry is the stored `mimetype`, then `meta.json` (format, kit, KDM and schema
  versions, the document id) and `content.json`, the replica's content in the shape this page
  describes; other entries with safe names are kept byte for byte. The kit adds no entry;
- refused as `not-a-sheet` (no `mimetype` naming this media type, or a `meta.json` naming another
  format), `newer-version` (a newer format version) or `damaged`.

`content.json` holds the state and no history: no formula results (they are calculated again on
open), no picture bytes (asset references), no view state (active sheet, zoom, selection, scroll),
no record of row and column moves (`axisChanges`, `axisHistory`, which the live replica keeps to
order collaborators' changes), and no deleted row or column that nothing names.

## The kit's own value types

Every value the kit stores beside the shared types is described under its field below. The forms
that recur:

- **Line tokens and positions.** A row or column is a `Row` or `Col` object; a position names lines
  by object id: `r,c` a cell, `r;r,c;c` a range (`*` for a whole axis), `r` a line, with `#n` for
  a line by index below the stored ones (a page break at row 500,000). An object's anchor names its
  cell as `[row, column]` line tokens.
- **Formulas in id form.** A formula, a validation's or a conditional format's operand, a chart's
  `{"ref": ...}` and a link to a place in the workbook store each reference as
  `⟦@<sheet>|<kind>|<lines>⟧` (kinds `c` cell, `r` range, `R` rows, `C` columns), naming the sheet
  and every line by object id, so inserting rows changes no stored formula. A cell's `input` is one
  string: `=` and a formula, a number, `TRUE`/`FALSE`, an error, or text behind a `'`.
- **Cell keys.** A sheet's `cells` and `hyperlinks` maps are keyed `<rowObject>:<columnObject>`;
  its `shapes` and `charts` maps `drawing:<id>`.
- **A cell format** (`Workbook.styles`): `{"font", "fill", "borders", "align", "numFmt",
  "protection", "checkbox"?}`, for example
  `{"font": {"name": "Calibri", "size": 11, "bold": true, "italic": false, "underline": "none",
  "strike": false, "vert": "baseline"}, "fill": {"pattern": "solid", "fg": {"rgb": "#C8DCFF"}},
  ...}`. Cells, rows and columns name their format by its key in `styles`.
- **Unions as objects with `kind`.** A conditional format's rule (`{"kind": "cellIs", "op":
  "greater", "a": "...", "style": {...}}`), a threshold (`{"kind": "percent", "value": 50}`), a
  filter criterion (`{"kind": "values", "values": ["Apples"], "blanks": false}`).

## Units

The units of `KitModel` M29, and the spreadsheet's own:

- Lengths are points: an object's anchor offsets and size, a row's height and a column's width
  (`info.size`, `defaultRowHeight`, `defaultColWidth`), page margins, the workbook window, a form
  control's corner offsets, a shape's pen width and effects. A column's width is a length, not a
  number of characters.
- Angles are degrees, clockwise (a shape's `rot`).
- Ratios are fractions, 1 being 100%: the print scale, the window's tab share, a colour's tint,
  a run's `baseline`.
- Kept in the spreadsheet's own terms: a cell's indent is a level; its text rotation is degrees
  from -90 to 90, or 255 for stacked text; a conditional format's percent and percentile
  thresholds are 0 to 100 (the operand the rule is written with); outline levels are 0 to 7.

## Kept members

Members the kit keeps for the `.xlsx` and writes back unchanged; an editor or an agent never reads
them:

- `Workbook.props`: `kept` (package parts and relationships the kit does not model, each part's
  bytes an asset reference), `extensions` (extension elements of the workbook and style parts),
  `fileVersion`, `view` (the workbook window), `palette.recent[].kept`.
- `Workbook.theme.raw` (the theme part as written, while the parsed members still say what it
  says) and `Workbook.properties.customXml` (the custom properties part).
- `Sheet.props`: `kept` (the sheet part's elements and relationships), `diagrams` (smart graphics,
  their parts as asset references) and `formControls`.
- `Image.props.blipExt`; `Sheet.autofilter.extra` (attributes of other namespaces).
- A shape's `textKept`, `styleRefs`, `adjustKept`, `gradientKept`, `lineGradientKept`; a chart's
  `kept`.
- A cell text run's `colorKept` mark (the file's spelling of its colour, only where the shared
  colour does not give it back).

## What can be linked to

A link to a sheet document names, in its `view`, the `sheet` (by name) and the `cell` (an A1
address or range). The objects an agent addresses have tool ids: `sheet:<id>`, `cell:<address>`,
`name:<key>`, `drawing:<id>` (images, shapes, charts, groups), `table:<key>`, `pivot:<key>`,
`style:<key>`, `comment:<address>`, `row:<key>`, `col:<key>`.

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
- **`.ksheet`**: the content as it is, the same document id and object ids.

<!-- kition-format:begin (generated by kition-sdk tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.sheet`, schema version 1). The root type is `Workbook`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `Workbook`

tool id `` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `axisFacts` | ref | `AxisFacts` | optional, read-only, owns |
| `cellStyleDefinitions` | map | members `*` | read-only |
| `cellStyles` | json | **not described** | optional |
| `customLists` | json | **not described** | optional |
| `key` | string |  | optional, read-only |
| `names` | list | `Name` |  |
| `properties` | json | [`office.DocProps`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officedocprops); members `customXml` | optional, "document properties" |
| `props` | json | members `dateSystem`, `calc`, `protectedStructure`, `palette`, `cellStyleInfo`, `view`, `fileVersion`, `tableStyles` and 3 more | optional |
| `sheets` | list | `Sheet` |  |
| `styleObjects` | list | `Style` | read-only |
| `styles` | map | members `*` |  |
| `theme` | json | [`office.Theme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetheme); members `raw` | optional |

`Workbook.cellStyleDefinitions` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required | A SHA-256 of the named style's definition, keyed by the SHA-256 of its lower-case name: a digest the kit compares, never read as a style. |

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
| `view` | object: `x`, `y`, `width`, `height`, `tabRatio`, `firstSheet`, `visibility`, `minimized` and 4 more |  |  | The workbook window as the file gave it. |
| `fileVersion` | object: `appName`, `lastEdited`, `lowestEdited`, `rupBuild`, `codeName` |  |  | The versions of the application that wrote the file, as written. |
| `tableStyles` | object: `defaultTable`, `defaultPivot`, `styles` |  |  | The table and pivot table styles the file defines. |
| `extensions` | object: `workbook`, `styles` |  |  | Extension elements kept as written (XML). |
| `kept` | object: `parts`, `package`, `workbook`, `workbookXml`, `codeName` |  |  | Parts of the file the kit does not model, written back as they were. |
| `defaultStyle` | string |  |  | The `styles` key of the file's own Normal style; left out: the kit's default. |

`Workbook.styles` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `order`, `style` |  | required | A cell format, keyed by a hash of its content. |

`Workbook.theme` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `raw` | string |  |  | The theme part as the file wrote it. |

### `AxisChange`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `change` | json | members `id`, `axis`, `count`, `kind`, `spans` | optional, read-only |

`AxisChange.change` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | string |  | required | The `AxisChange` object's id. |
| `axis` | one of `rows`, `columns` |  | required |  |
| `count` | integer (≥ 0) |  | required |  |
| `kind` | one of `insert`, `delete` |  | required |  |
| `spans` | array of object: `source`, `start`, `end` |  | required | The lines it inserted before or deleted. |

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
| `picture` | json | [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref); members `alt` | optional |
| `style` | string |  | optional |
| `text` | text | rich text (marks below) | "cell text" |

`Cell.picture` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `alt` | string |  | required | The picture's alternative text. |

`Cell.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `baseline` | after | number | fraction |
| `bold` | after | boolean |  |
| `charset` | after | integer (≥ 0) |  |
| `color` | after | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |
| `colorKept` | after | object: `auto`, `rgb`, `theme`, `indexed`, `tint` |  |
| `extra` | after | object: `outline`, `shadow`, `condense`, `extend` |  |
| `family` | after | integer (≥ 0) |  |
| `font` | after | string |  |
| `italic` | after | boolean |  |
| `scheme` | after | string |  |
| `size` | after | number | points |
| `strike` | after | one of `none`, `single`, `double` |  |
| `underline` | after | boolean |  |
| `underlineAccounting` | after | boolean |  |
| `underlineStyle` | after | one of `words`, `dbl`, `heavy`, `dotted`, `dottedHeavy`, `dash`, `dashHeavy`, `dashLong`, `dashLongHeavy`, `dotDash`, `dotDashHeavy`, `dotDotDash` and 4 more |  |

### `Chart`

tool id `drawing:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `frame` | json | members `anchor` | optional, position, "chart anchor" |
| `key` | integer |  | optional, read-only |
| `parts` | map | entries `id`, `axes`, `blanksAs`, `bubbleScale`, `byRows`, `categories`, `categoryFormat`, `chartArea` and 41 more; members `style` |  |
| `sheet` | ref | `Sheet` | position |
| `z` | number |  | optional, position |

`Chart.frame` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `anchor` | object: `cell`, `dx`, `dy`, `width`, `height`, `mode`, `oneCell` |  | required | Where the object sits: its top-left cell and offset, its size. |

`Chart.parts` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required | The chart's drawing id on its sheet. |
| `axes` | array of [`office.Chart.Axis`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxis) |  |  | Every axis, in full, when the file gives them. |
| `blanksAs` | string |  |  | How missing points are drawn: `gap`, `span` or `zero`. |
| `bubbleScale` | number | fraction |  |  |
| `byRows` | boolean |  | `false` | Its series are the source's rows. |
| `categories` | array of string |  | `[]` | The categories of a chart with inline data; always written. |
| `categoryFormat` | string |  |  | The number format of numeric categories. |
| `chartArea` | [`office.Chart.Area`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartarea) |  |  |  |
| `colorScheme` | [`office.Theme.ColorScheme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officethemecolorscheme) |  |  | The colours a theme override gives the chart. |
| `dataLabelPosition` | one of `bestFit`, `b`, `ctr`, `inBase`, `inEnd`, `l`, `outEnd`, `r`, `t` |  |  |  |
| `dataLabels` | boolean |  | `false` | The data labels show the values; always written. |
| `dataTable` | [`office.Chart.DataTable`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartdatatable) |  |  |  |
| `dropLines` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  |  |
| `firstSliceAngle` | number | degrees | `0` | Where a pie starts. |
| `gapWidth` | number | fraction |  | The gap between bars, a fraction of a bar's width. |
| `gridlines` | boolean |  | `false` | The value axis has major gridlines; always written. |
| `hiLowLines` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  |  |
| `holeSize` | number | fraction |  | A doughnut's hole. |
| `kept` | [`office.Chart.Kept`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkept) |  |  | The chart part as read; an editor or an agent never reads it. |
| `kind` | [`office.Chart.Kind`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkind) |  | `"column"` | The chart's type; always written. |
| `labels` | [`office.Chart.LabelFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartlabelformat) |  |  |  |
| `legend` | one of `top`, `bottom`, `left`, `right`, `topRight` |  |  | Where the legend is; left out: no legend. |
| `legendDeleted` | array of integer (≥ 0) |  |  | Legend entries deleted, by index. |
| `legendFormat` | [`office.Chart.ElementFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartelementformat) |  |  |  |
| `ofPie` | string |  |  | `pie` or `bar`: a pie of a pie or a bar of a pie. |
| `overlap` | number | fraction |  | Bar overlap, a fraction of a bar's width. |
| `palette` | string |  |  | The colour palette (`colorful1`). |
| `percentStacked` | boolean |  | `false` | Its stacked line and stacked area plots are stacked to 100%. |
| `plotArea` | [`office.Chart.Area`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartarea) |  |  |  |
| `radarStyle` | string |  |  | `standard`, `marker` or `filled`. |
| `roundedCorners` | boolean |  | `false` | The chart area has rounded corners. |
| `scatterStyle` | string |  |  | `marker`, `lineMarker`, `line`, `smooth`, `smoothMarker` or `none`. |
| `secondPieSize` | number | fraction |  |  |
| `series` | array of [`office.Chart.Series`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartseries) |  | `[]` | The series, in order; always written. |
| `seriesLines` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  |  |
| `source` | [`office.Chart.CellRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartcellref) |  |  | The range a chart made from cells came from. |
| `splitPos` | number |  |  |  |
| `splitType` | string |  |  | `auto`, `cust`, `percent`, `pos` or `val`. |
| `text` | [`office.Chart.Text`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecharttext) |  |  | Every text's defaults. |
| `threeD` | boolean |  | `false` | Drawn in 3-D. |
| `title` | string |  |  | The title's text. |
| `titleFormat` | [`office.Chart.ElementFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartelementformat) |  |  |  |
| `upDownBars` | [`office.Chart.UpDownBars`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartupdownbars) |  |  |  |
| `varyColors` | boolean |  | `false` | Each point of a one-series chart takes its own colour. |
| `view3d` | [`office.Chart.View3d`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartview3d) |  |  |  |
| `xAxis` | [`office.Chart.AxisScale`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxisscale) |  |  |  |
| `xTitle` | string |  |  | The category axis title. |
| `yAxis` | [`office.Chart.AxisScale`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxisscale) |  |  |  |
| `yTitle` | string |  |  | The value axis title. |
| `style` | integer (≥ 0, ≤ 4294967295) |  |  | The chart style, 1 to 48. |

### `Col`

tool id `col:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `gone` | boolean |  | optional, position |
| `index` | integer |  | optional, read-only, position |
| `info` | json | members `size`, `hidden`, `outline`, `collapsed`, `style`, `custom` | optional, "column settings" |
| `key` | string |  | optional, read-only |

`Col.info` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `size` | number (≥ 0, ≤ 1350) | points |  | The height of a row or width of a column; left out: the sheet's default. |
| `hidden` | boolean |  | required |  |
| `outline` | integer (≥ 0, ≤ 7) |  | required | Outline level, 0 to 7. |
| `collapsed` | boolean |  | required | Its outline group is collapsed. |
| `style` | string |  |  | The line's style, a key of the workbook's `styles`. |
| `custom` | boolean |  | required | The size was set, not fitted to the content. |

### `Comment`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `author` | string |  | "author's principal" |
| `body` | text | plain text | "comment text" |
| `created` | string |  | "when it was written" |
| `name` | string |  | optional, "author's name" |

### `CommentThread`

tool id `comment:` + `address`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | string |  | optional, read-only |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor) | "where the thread is" |
| `comments` | list | `Comment` |  |
| `kind` | enum | one of `note`, `thread` | optional, "note or thread" |
| `resolved` | boolean |  | optional, "resolved" |
| `visible` | boolean |  | optional, "shown" |

### `CondFormat`

read-only (kept as read).

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `priority` | integer |  | read-only |
| `ranges` | json | **not described** | read-only |
| `rule` | json | members `kind`, `op`, `a`, `b`, `style`, `formula`, `text`, `bottom` and 15 more | read-only |
| `stopIfTrue` | boolean |  | read-only |

`CondFormat.rule` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `cellIs`, `expression`, `containsText`, `notContainsText`, `beginsWith`, `endsWith`, `blanks`, `noBlanks`, `errors`, `noErrors`, `duplicate`, `unique` and 6 more |  | required | The rule's kind; the other members are those of that kind. |
| `op` | one of `between`, `notBetween`, `equal`, `notEqual`, `greater`, `less`, `greaterOrEqual`, `lessOrEqual` |  |  |  |
| `a` | string |  |  | The first value, a formula in id form. |
| `b` | string |  |  | The second value of `between` and `notBetween`. |
| `style` | object: `font`, `fill`, `borders`, `align`, `numFmt`, `protection`, `checkbox` |  |  | The format the rule applies. |
| `formula` | string |  |  | A formula in id form. |
| `text` | string |  |  |  |
| `bottom` | boolean |  |  |  |
| `percent` | boolean |  |  |  |
| `rank` | integer (≥ 0) |  |  |  |
| `below` | boolean |  |  |  |
| `equal` | boolean |  |  |  |
| `stdDev` | integer (≥ 0) |  |  | Standard deviations from the average; 0: none. |
| `period` | string |  |  | `today`, `lastWeek`, ... as the format names them. |
| `stops` | array of object: `threshold`, `color` |  |  |  |
| `min` | object tagged by `kind`: `min`, `max`, `number`, `percent`, `percentile`, `formula` |  |  | A threshold: the lowest or highest value, a number, a percent, a percentile, or a formula. |
| `max` | object tagged by `kind`: `min`, `max`, `number`, `percent`, `percentile`, `formula` |  |  | A threshold: the lowest or highest value, a number, a percent, a percentile, or a formula. |
| `color` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |  | Left out: automatic. |
| `gradient` | boolean |  |  |  |
| `showValue` | boolean |  |  |  |
| `set` | string |  |  | The icon set's name (`3Arrows`). |
| `thresholds` | array of object tagged by `kind`: `min`, `max`, `number`, `percent`, `percentile`, `formula` |  |  |  |
| `reverse` | boolean |  |  |  |

### `Group`

read-only (kept as read); tool id `drawing:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | integer |  | read-only |
| `members` | json | **not described** | read-only |
| `sheet` | ref | `Sheet` | read-only, position |

### `Image`

tool id `drawing:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `asset` | json | [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref) | optional |
| `key` | integer |  | optional, read-only |
| `props` | json | members `id`, `anchor`, `mime`, `alt`, `blipExt`, `crop`, `adjust` | optional |

`Image.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer (≥ 0) |  | required | The drawing id. |
| `anchor` | object: `cell`, `dx`, `dy`, `width`, `height`, `mode`, `oneCell` |  | required | Where the object sits: its top-left cell and offset, its size. |
| `mime` | string |  | required |  |
| `alt` | string |  | required |  |
| `blipExt` | string |  |  | The picture's extension elements, kept as written. |
| `crop` | [`office.Crop`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecrop) |  |  |  |
| `adjust` | [`office.PictureAdjust`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepictureadjust) |  |  |  |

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
| `anchor` | string |  | read-only |
| `key` | string |  | read-only |
| `lastRange` | string |  | optional, read-only |
| `name` | string |  | read-only |
| `props` | json | members `rows`, `columns`, `values`, `filters`, `layout`, `grandTotalsRows`, `grandTotalsCols`, `subtotals` and 3 more | read-only |
| `source` | string |  | read-only |

`Pivot.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `rows` | array of object: `sourceCol`, `sort`, `dateGroup`, `collapsedItems` |  | required |  |
| `columns` | array of object: `sourceCol`, `sort`, `dateGroup`, `collapsedItems` |  | required |  |
| `values` | array of object: `sourceCol`, `func`, `name`, `showAs`, `numberFormat` |  | required |  |
| `filters` | array of object: `sourceCol`, `selected` |  | required |  |
| `layout` | one of `compact`, `outline`, `tabular` |  | required |  |
| `grandTotalsRows` | boolean |  | required |  |
| `grandTotalsCols` | boolean |  | required |  |
| `subtotals` | boolean |  | required |  |
| `subtotalsTop` | boolean |  | required |  |
| `style` | string |  | required |  |
| `showHeaders` | boolean |  | required |  |

### `Row`

tool id `row:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `gone` | boolean |  | optional, position |
| `index` | integer |  | optional, read-only, position |
| `info` | json | members `size`, `hidden`, `outline`, `collapsed`, `style`, `custom` | optional, "row settings" |
| `key` | string |  | optional, read-only |

`Row.info` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `size` | number (≥ 0, ≤ 409.5) | points |  | The height of a row or width of a column; left out: the sheet's default. |
| `hidden` | boolean |  | required |  |
| `outline` | integer (≥ 0, ≤ 7) |  | required | Outline level, 0 to 7. |
| `collapsed` | boolean |  | required | Its outline group is collapsed. |
| `style` | string |  |  | The line's style, a key of the workbook's `styles`. |
| `custom` | boolean |  | required | The size was set, not fitted to the content. |

### `Shape`

tool id `drawing:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `frame` | json | members `anchor`, `rot`, `flipH`, `flipV` | optional, position, "drawing anchor" |
| `key` | integer |  | optional, read-only |
| `look` | map | entries `kind`, `id`, `geom`, `fill`, `line`, `effects`, `ink`, `groups` and 8 more |  |
| `sheet` | ref | `Sheet` | position |
| `text` | text | rich text (marks below) |  |
| `z` | number |  | optional, position |

`Shape.frame` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `anchor` | object: `cell`, `dx`, `dy`, `width`, `height`, `mode`, `oneCell` |  | required | Where the object sits: its top-left cell and offset, its size. |
| `rot` | number (≥ 0, ≤ 360) | degrees | required | Turn clockwise about the centre |
| `flipH` | boolean |  | required | Mirrored left to right. |
| `flipV` | boolean |  | required | Mirrored top to bottom. |

`Shape.look` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `shape`, `textBox`, `icon`, `ink` |  | `"shape"` |  |
| `id` | integer |  | required | The drawing id. |
| `geom` | [`office.Geom`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officegeom) |  |  | Its outline; left out: a plain rectangle |
| `fill` | [`office.Fill`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officefill) |  |  | Left out: not filled |
| `line` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  |  |
| `effects` | [`office.Effects`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeeffects) |  |  |  |
| `ink` | array of [`office.InkStroke`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeinkstroke) |  |  | An ink shape's strokes. |
| `groups` | array of integer (≥ 0) |  |  | The groups it is in, innermost first, by drawing id. |
| `connection` | object: `start`, `end` |  |  | The shapes a connector joins. |
| `textKept` | string |  |  | The file's text body XML, kept while it still reads as the text. |
| `styleRefs` | string |  |  | The shape's style references XML, as written. |
| `adjustKept` | array of object: `name`, `fmla` |  |  | Geometry guides as the file wrote them. |
| `gradientKept` | object: `rotWithShapeAbsent`, `scaledAbsent` |  |  | Which gradient attributes the file left out, so it is written back the same. |
| `lineGradientKept` | object: `rotWithShapeAbsent`, `scaledAbsent` |  |  | Which gradient attributes the file left out, so it is written back the same. |
| `textFrame` | [`office.TextBody`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbody) |  |  | The text's frame (TextBody without paragraphs); left out: none set |
| `paragraphs` | array of [`office.Paragraph`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeparagraph) |  |  | Each paragraph's properties (office.Paragraph without runs), in order; left out: none set |

`Shape.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `altLang` | after | string |  |
| `baseline` | after | number | fraction |
| `bold` | after | boolean |  |
| `caps` | after | one of `none`, `small`, `all` |  |
| `color` | after | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |
| `dirty` | after | boolean |  |
| `effects` | after | [`office.Effects`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeeffects) |  |
| `field` | none | string |  |
| `fill` | after | [`office.Fill`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officefill) |  |
| `font` | after | string |  |
| `fontCs` | after | string |  |
| `fontEa` | after | string |  |
| `fontSym` | after | string |  |
| `highlight` | after | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |
| `italic` | after | boolean |  |
| `kern` | after | number | points |
| `lang` | after | string |  |
| `link` | none | [`office.Hyperlink`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officehyperlink) |  |
| `noProof` | after | boolean |  |
| `outline` | after | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |
| `size` | after | number | points |
| `smtClean` | after | boolean |  |
| `spacing` | after | number | points |
| `strike` | after | one of `none`, `single`, `double` |  |
| `underline` | after | boolean |  |
| `underlineColor` | after | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |
| `underlineStyle` | after | one of `words`, `dbl`, `heavy`, `dotted`, `dottedHeavy`, `dash`, `dashHeavy`, `dashLong`, `dashLongHeavy`, `dotDash`, `dotDashHeavy`, `dotDotDash` and 4 more |  |

### `Sheet`

tool id `sheet:` + `sheetId`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `autofilter` | json | members `range`, `criteria`, `extra` | optional, read-only |
| `axisChanges` | list | `AxisChange` | read-only |
| `axisHistory` | json | **not described** | optional, read-only |
| `cells` | map | members `*`; entries name `Cell` objects | owns |
| `charts` | map | members `*` | read-only, owns |
| `cols` | list | `Col` |  |
| `condFormats` | list | `CondFormat` | read-only |
| `constraints` | map | members `*` | read-only |
| `groups` | list | `Group` | read-only |
| `hyperlinks` | map | members `*` |  |
| `images` | list | `Image` |  |
| `merges` | list | `Merge` | read-only |
| `name` | string |  | "sheet name" |
| `pivots` | list | `Pivot` | read-only |
| `props` | json | members `defaultColWidth`, `defaultRowHeight`, `visibility`, `showGridlines`, `showHeadings`, `showFormulas`, `showZeros`, `rightToLeft` and 11 more | optional, "sheet settings" |
| `rows` | list | `Row` |  |
| `shapes` | map | members `*` | read-only, owns |
| `sheetId` | integer |  | optional, read-only |
| `sparklines` | list | `Sparkline` | read-only |
| `tables` | list | `Table` | read-only |
| `validations` | list | `Validation` | read-only |

`Sheet.autofilter` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `range` | string |  | required | A range token. |
| `criteria` | array of object: `column`, `criterion` |  | required | The filter's criteria by column. |
| `extra` | array of object: `name`, `ns`, `value` |  |  | Attributes of other namespaces, kept as written. |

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
| `*` | object: `target`, `tooltip`, `display`, `external`, `written` |  | required |  |

`Sheet.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `defaultColWidth` | number (≥ 0, ≤ 1350) | points | required | The width of a column without its own. |
| `defaultRowHeight` | number (≥ 0, ≤ 409.5) | points | required | The height of a row without its own. |
| `visibility` | one of `visible`, `hidden`, `veryHidden` |  | required |  |
| `showGridlines` | boolean |  | required |  |
| `showHeadings` | boolean |  | required |  |
| `showFormulas` | boolean |  | required |  |
| `showZeros` | boolean |  | required |  |
| `rightToLeft` | boolean |  | required |  |
| `print` | object: `orientation`, `paper`, `margins`, `printArea`, `titleRows`, `titleCols`, `scale`, `fitTo` and 8 more |  | required |  |
| `farRows` | array of object: `index`, `info` |  |  | The lines below the stored ones that have settings, by index. |
| `farCols` | array of object: `index`, `info` |  |  | The lines below the stored ones that have settings, by index. |
| `freeze` | [integer (≥ 0), integer (≥ 0)] |  |  | Frozen panes, `[rows, columns]`. |
| `tabColor` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |  | Left out: none. |
| `protection` | object: `passwordHash`, `selectLocked`, `selectUnlocked`, `formatCells`, `formatColumns`, `formatRows`, `insertColumns`, `insertRows` and 4 more |  |  | Sheet protection: what stays allowed. |
| `outlineLevels` | [integer (≥ 0), integer (≥ 0)] |  |  | The outline levels shown, `[rows, columns]`. |
| `gridColor` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |  | Left out: the default. |
| `kept` | object: `rels`, `xml`, `controls`, `printerSettings`, `codeName` |  |  | The sheet part's elements the kit does not model, kept as written. |
| `diagrams` | array of object: `id`, `anchor`, `name`, `parts`, `drawingParts` |  |  |  |
| `formControls` | array of object: `vml`, `shapeType`, `control`, `props`, `shapeId`, `kind`, `from`, `to` and 2 more |  |  |  |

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
| `color` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |  | Left out: automatic. |
| `markers` | boolean |  | required |  |

### `Style`

read-only (kept as read); tool id `style:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `key` | string |  | read-only |
| `kind` | string |  | optional, read-only |
| `name` | string |  | optional, read-only |
| `value` | json | members `font`, `fill`, `borders`, `align`, `numFmt`, `protection`, `checkbox`, `name` and 4 more | read-only |

`Style.value` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `font` | object: `name`, `size`, `bold`, `italic`, `underline`, `strike`, `color`, `vert` and 2 more |  |  | A cell format's (the object's `kind` is left out or `cell`). |
| `fill` | object: `pattern`, `fg`, `bg` |  |  | A cell format's (the object's `kind` is left out or `cell`). |
| `borders` | object: `left`, `right`, `top`, `bottom`, `diagDown`, `diagUp`, `vertical`, `horizontal` |  |  | A cell format's (the object's `kind` is left out or `cell`). |
| `align` | object: `h`, `v`, `wrap`, `shrink`, `indent`, `rotation` |  |  | A cell format's (the object's `kind` is left out or `cell`). |
| `numFmt` | string |  |  | The number format code (`0.0%`, `General`). |
| `protection` | object: `locked`, `hidden` |  |  | A cell format's (the object's `kind` is left out or `cell`). |
| `checkbox` | boolean |  |  | The cell shows a check box. |
| `name` | string |  |  | A table style's name. |
| `table` | boolean |  |  | A table style's (the object's `kind` is `table`). |
| `pivot` | boolean |  |  | A table style's (the object's `kind` is `table`). |
| `uid` | string |  |  | A table style's (the object's `kind` is `table`). |
| `elements` | array of object: `kind`, `size`, `style` |  |  | A table style's (the object's `kind` is `table`). |

### `Table`

read-only (kept as read); tool id `table:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `columns` | list | `TableColumn` | read-only |
| `key` | string |  | read-only |
| `name` | string |  | read-only |
| `props` | json | members `headerRow`, `totalsRow`, `style`, `bandedRows`, `bandedCols`, `firstCol`, `lastCol`, `filterButton` and 1 more | read-only |
| `range` | string |  | read-only |

`Table.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `headerRow` | boolean |  | required |  |
| `totalsRow` | boolean |  | required |  |
| `style` | string |  | required | The table style's name. |
| `bandedRows` | boolean |  | required |  |
| `bandedCols` | boolean |  | required |  |
| `firstCol` | boolean |  | required |  |
| `lastCol` | boolean |  | required |  |
| `filterButton` | boolean |  | required |  |
| `criteria` | array of object: `column`, `criterion` |  |  | The filter's criteria by column. |

### `TableColumn`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `name` | string |  | "column name" |
| `props` | json | members `totals`, `totalsLabel`, `formula` | read-only |

`TableColumn.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `totals` | one of `none`, `average`, `count`, `countNums`, `max`, `min`, `sum`, `stdDev`, `var`, `custom` |  | required |  |
| `totalsLabel` | string |  |  | The totals row's label, or its formula in id form for `custom`. |
| `formula` | string |  |  | The calculated column's formula in id form. |

### `Validation`

read-only (kept as read).

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `ranges` | json | **not described** | read-only |
| `rule` | json | members `type`, `operator`, `formula1`, `formula2`, `ignoreBlank`, `dropdown`, `inputTitle`, `inputMessage` and 5 more | read-only |

`Validation.rule` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `type` | one of `any`, `whole`, `decimal`, `list`, `date`, `time`, `textLength`, `custom` |  | required |  |
| `operator` | one of `between`, `notBetween`, `equal`, `notEqual`, `greater`, `less`, `greaterOrEqual`, `lessOrEqual` |  | required |  |
| `formula1` | string |  | required | In id form. |
| `formula2` | string |  |  | In id form. |
| `ignoreBlank` | boolean |  | required |  |
| `dropdown` | boolean |  | required |  |
| `inputTitle` | string |  | required |  |
| `inputMessage` | string |  | required |  |
| `showInput` | boolean |  | required |  |
| `errorTitle` | string |  | required |  |
| `errorMessage` | string |  | required |  |
| `errorStyle` | one of `stop`, `warning`, `information` |  | required |  |
| `showError` | boolean |  | required |  |

## Shared types

The shared types this format stores, defined in kition-sdk:

- [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref)
- [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`office.Chart.Area`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartarea)
- [`office.Chart.Axis`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxis)
- [`office.Chart.AxisScale`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxisscale)
- [`office.Chart.CellRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartcellref)
- [`office.Chart.DataTable`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartdatatable)
- [`office.Chart.ElementFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartelementformat)
- [`office.Chart.Kept`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkept)
- [`office.Chart.Kind`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkind)
- [`office.Chart.LabelFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartlabelformat)
- [`office.Chart.Series`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartseries)
- [`office.Chart.Text`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecharttext)
- [`office.Chart.UpDownBars`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartupdownbars)
- [`office.Chart.View3d`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartview3d)
- [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor)
- [`office.Crop`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecrop)
- [`office.DocProps`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officedocprops)
- [`office.Effects`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeeffects)
- [`office.Fill`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officefill)
- [`office.Geom`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officegeom)
- [`office.Hyperlink`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officehyperlink)
- [`office.InkStroke`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeinkstroke)
- [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline)
- [`office.Paragraph`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeparagraph)
- [`office.PictureAdjust`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepictureadjust)
- [`office.TextBody`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbody)
- [`office.Theme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetheme)
- [`office.Theme.ColorScheme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officethemecolorscheme)

## Not yet described

The schema does not yet describe 6 values (KitModel M31); their shape is the kit's code:

- `CondFormat.ranges`
- `Group.members`
- `Sheet.axisHistory`
- `Validation.ranges`
- `Workbook.cellStyles`
- `Workbook.customLists`

<!-- kition-format:end -->

## A minimal file

`content.json` of a workbook with one sheet and the number 42 in A1 (object ids shortened; the kit
mints its own):

```text
{"kdm":1,"kit":"kit.sheet","docId":"0193a5c4-0000-7000-8000-000000000001","schemaVersion":1,"objects":{
"axis-facts":{"$type":"AxisFacts","key":"all"},
"c1":{"$type":"Col","index":0,"key":"c1"},
"cell1":{"$type":"Cell","input":"42"},
"r1":{"$type":"Row","index":0,"key":"r1"},
"sheet:1":{"$type":"Sheet","cells":{"r1:c1":"cell1"},"cols":["c1"],"name":"Sheet1","props":{"defaultColWidth":51.75,"defaultRowHeight":14.25,"farCols":[],"farRows":[],"print":{...},"rightToLeft":false,"showFormulas":false,"showGridlines":true,"showHeadings":true,"showZeros":true,"visibility":"visible"},"rows":["r1"],"sheetId":1},
"workbook":{"$type":"Workbook","axisFacts":"axis-facts","key":"workbook","props":{"calc":{...},"dateSystem":"1900","protectedStructure":false},"sheets":["sheet:1"],"styles":{"<key>":{"order":0,"style":{...}}},"theme":{...}}
}}
```

- `workbook` is the root: its sheets in order, its registers (`props`, `theme`), and every cell
  format in `styles`.
- `axis-facts` is the kit's holder of derived row and column facts; it holds no content.
- `sheet:1` lists its rows and columns, maps the cell at row `r1` and column `c1` to its `Cell`
  object, and holds its settings in `props` (`{...}`: members left out here).
- `cell1` holds the input `42`; a text value would be its `text` field, a formula `"=..."` in id
  form.
