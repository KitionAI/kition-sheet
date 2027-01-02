# Architecture

How Kition Sheet is built today. Building, testing and the repository's layout are in
[development.md](development.md).

## Workspace and layering

An engine-first Cargo workspace: the engine crates, the in-page editor's engine and the headless
kit. There is no desktop app, CLI or MCP server in it.
Layering is enforced by `cargo xtask layers`. Line counts are Rust lines including tests.

| Layer | Crate | Lines | Job |
|---|---|---|---|
| L0 | `core` | ~1.5k | Cell and range addresses (A1, R1C1, sheet-qualified; 1,048,576 × 16,384), `Value`, `CellError`, value coercion, 1900/1904 date serials, typed-input parsing |
| L0 | `numfmt` | ~2.3k | Excel number-format codes (sections, conditions, colours, dates, elapsed time, fractions, scientific, fill), General, `TEXT()`; en-US only |
| L1 | `formula` | ~2.1k | Tokenizer, parser, AST, printer (A1 and R1C1), reference adjustment for copy, fill and structural edits |
| L1 | `functions` | ~13.6k | The function library: `FnSpec` registry (name, arity, category, scalar args, signature, description) and pure implementations; automatic array lifting |
| L2 | `model` | ~3.8k | Workbook, sheets, copy-on-write cell store (64-row bands behind `Arc`), interned styles, names, tables, CF, validation, comments, charts, shapes, images, sparklines, print settings, protection |
| L2 | `calc` | ~3.3k | Evaluator (references, names, tables, LET/LAMBDA, special forms like OFFSET/INDIRECT/SUBTOTAL) and dependency-graph recalculation with dynamic arrays, spills and cycle detection; single-threaded |
| L2 | `xlsx` | ~22.2k | XLSX read/write (transitional and strict read), CSV/TSV, XLSB and ODS data import, pivot table caches, DrawingML charts and drawings; byte slices only (WASM-safe); lenient reader that reports warnings |
| L2 | `pdf` | ~1.6k | Small PDF 1.7 writer (14 standard fonts, vectors, images) for print and export |
| L3 | `chart` | ~4.3k | Toolkit-free chart layout to drawing primitives, a rasterizer, sparklines |
| L4 | `kdm-model` | ~12.2k | Kition: the workbook as a `kit.sheet` KDM state (kition-base session): schema, full and incremental writes (row/column inserts as list edits of stable line objects, formulas with id-based references), reads, merge repair |
| L5 | `engine` | ~34k | `Session`: open workbooks, selection, history (COW snapshots), clipboard, fill, sort, filter, pivot tables, what-if, print, file I/O (`io.rs`), and the command registry (`cmd/*`) with the Excel ribbon catalog (`catalog.rs`) |
| L6 | `kition-sheet-kit` (`bindings/wasm`) | ~29.6k | Kition's in-page editor engine (Apache-2.0): the workbook as a `KitDocument` with its own cell painting, and the editor's tools as `KitTools` in this crate: the grid's hit tests, selection, typing and the cell editor, the fill handle, moving cells by their border, edge scrolling's held point, the marching ants and every overlay the editor draws. `web/` forwards pointer events, keys and text to them and draws the overlays they answer |
| app | `kition-sheet` | — | The headless kit executable for Kition's agent, on kition-base's `kition-headless` |
| tool | `xtask` | — | `ci`, `parity`, `assets`, `layers`, `wasm`, `version`, `stats` |

## Data flow

1. **Every action is a command.** The kit's editor (`web/`) and the headless kit executable
   (`bindings/headless`) both call `Session::execute(id, params)` through `KitTools`. Commands are
   `CommandSpec { id, label, menu, shortcut, params, enabled, run, journal, undoable }`; ids
   name the object a command acts on and then the action (`format.bold`, `chart.insert`,
   `row.delete`, `cell.set`, `select.set`), never a ribbon tab; where the ribbon shows a command
   is its `menu` path. `Session::execute` catches escaped panics and
   restores the workbook (never-crash guard).
2. **Edits** change the model through copy-on-write bands; undo keeps the previous snapshot.
   The bytes of pictures and of parts kept from a file are one value in all of them (`SharedBytes`).
3. **Recalc** marks dependents of changed cells dirty through the dependency graph (with range
   nodes for range dependents), evaluates in topological order, spills dynamic arrays and reports
   `#SPILL!`/cycles. A chain of cells of any length is worked through on a list, not on the call
   stack (1 MB in a browser). Volatile functions are always dirty.
4. **Rendering**: the kit's editor reads display values (number formats applied in
   `engine/display.rs`) for the visible window only; charts render through `crates/engine/chart`
   primitives.
5. **Files**: `engine/io.rs` sniffs content (XLSX, XLSB, ODS) before trusting the extension and
   dispatches to `crates/formats/xlsx`; imports that lose data return warnings shown to the user.
   Parts of an `.xlsx`/`.xlsm` the reader does not model are kept as written
   (`crates/formats/xlsx/src/kept.rs`, `Workbook::kept`, `Sheet::kept`): every part the reader
   never read that a relationship of the package, the workbook or a worksheet leads to, with its
   content type, its own relationships and the relationships' ids, and the markup naming them
   (`externalReferences`, `oleObjects`, ActiveX `control` elements, a background `picture`, the
   printer settings' `pageSetup r:id`, the code names, extensions naming kept parts). A tab that is
   no worksheet (a chart, dialog or macro sheet) is kept whole and written back among the
   worksheets, with the names scoped to it. The writer's
   own relationship ids avoid the kept ones; a kept part named like one the writer makes moves to
   `<folder>/kept/`. An `.xlsm` is written with its VBA project and the macro-enabled content
   type; an `.xlsx` leaves the VBA project and macro sheets out. Kept parts bound to cell positions (links to
   other workbooks, slicers, timelines, connections, the data model) are not updated when rows or
   columns move, and opening says so. The kept parts travel with the KDM state in the workbook's and
   the sheets' `props`.
   An `.xlsx` carries no Kition identity (document-data A1): no document id is written, and the
   `customXml` part an older build wrote (`<kition xmlns="urn:kition:sheet:1"><docId>`) is not read
   and is dropped on save (`crates/formats/xlsx/src/docid.rs`). Opening a file without its KDM
   state makes a new KDM state. `WorkbookIdentities::document` is only a `.ksheet`'s id. Object ids
   stay in `xl/kition/identities.json`.
   An open workbook keeps the Excel file it was read from beside it, in memory
   (`crates/engine/engine/src/opened.rs`, kition-base `kition_office_core::original`), and is saved over
   it (`crates/formats/xlsx/src/over.rs`): the package is written twice, as the workbook was read and as
   it is, and a part that is the same in both is the file's own, with what the reader does not know of
   it. A workbook nobody changed is saved as the very file. The parts keep the names the file has them
   by (`names.rs`). Cells say their text, their format and their picture by number, so the file's shared
   strings and cell formats stay as they are and new ones go to their ends (`numbers.rs`); where such a
   table cannot go on, Kition writes its own and every sheet with it. A text no cell has any more is
   emptied in the shared strings.
   A sheet that did change, and the workbook part, are merged from the three (kition-base
   `kition_office_core::merge`, with what the elements are in `grammar.rs`): only what differs between
   the two writings is Kition's, cell by cell, and the rest of the sheet is the file's. This holds for
   the cells while the sheet's rows and columns are the ones the file has, which their objects in the
   KDM state say (`SheetSession::line_edits`); once a row went in or out the cells are Kition's, and
   what else names cells and only the file knows (a rule of the newer form, a custom view) follows them
   in the file's text (`grammar::Moves`). Where the lines are not known to have stayed, that is left
   out and `sheet_check` says so; the sheet's other settings are still the file's. A table is merged column by
   column while it has the same columns, and a drawing object by object, by the numbers the file gives
   them. The rules of conditional formats and the notes are the file's one by one: a rule that nobody
   changed keeps its newer form among the extensions (a data bar's border), and a note its box, also
   where their cells moved (`grammar::rules`, `notes.rs`). A chart that changed is Kition's whole.
   Where the parts cannot be merged, Kition's writing of them stands.

## Never crash

People trust Kition Sheet with their numbers, and a crash loses their work, so a crash is fixed
before feature work.

- No `unwrap()`, `expect()`, `panic!`, `unreachable!`, `todo!` or `unimplemented!` outside tests,
  and no `unsafe` (`unsafe_code = "forbid"`). The crate roots carry
  `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]`;
  tests may unwrap (`.clippy.toml`).
- Errors are `Result<T, E>` through the crate's error type and `?`.
- Numbers that come from input (files, formulas, commands, an agent's parameters) are hostile:
  `get()` instead of indexing, checked or saturating arithmetic, capped input-sized allocations
  (huge ranges, `REPT`, `SEQUENCE`, whole-column references), and bounded recursion (formula
  nesting, dependency chains, names that refer to names).
- `Session::execute` catches an escaped panic and restores the workbook. It is a safety net, not
  a licence.
- Every crash fix lands with a regression test; `tests::every_command_survives_empty_params`
  runs every command with empty parameters.

## Shared with the other Office kits

Doc, Sheet and Slide share their drawing objects (shapes and text boxes) through kition-base's
`kition-office-core` crate, which each of them depends on from kition-base's git repository, pinned
by revision in `Cargo.toml`: the preset shape outlines, the `KitDrawing 1.0` commands
(`drawing.*`) and the gestures, with kit-editor's drawing controls in the ribbon. A kit depends on
them and never copies them. Whatever else all three kits hold (equations, smart graphics, charts,
ink, and later the PDF and picture export) belongs in `kition-office-core` too: it moves there
rather than staying a copy in one kit.

## Agent control

Kition's agent drives the engine through `bindings/headless`, a headless executable built on
kition-base's `kition-headless`, over the same `KitTools` contract as the in-page editor
(`bindings/wasm`). There is no separate control channel, MCP server or CLI in this
repository.

The Rust bindings pin the public SDK revision; the web editor consumes its
published packages. Local web checkout links are opt-in with `KITION_LINK=1`.
Typed references, editor-read declarations and per-call premises reach
the shared guard through `bindings/wasm/src/place.rs`. Address windows hold
positional cell and line lookups. Derived facts represent bounded source
dependencies and shared edit consequences; complex paths retain conservative
holds that can reject unrelated edits.

Painter pickup holds the expanded source range. Anchor-mode assignments use a
private scalar fact because the stored frame is positional. Arithmetic formula
sources hold raw values; `CELL` metadata queries additionally hold source formats.
Fitting guards height contributions, with a conservative whole-row guard retained
for multi-cell Bold. Formatting holds its effective style definitions explicitly,
and sort retains complete row metadata. Checkbox delegation preserves named versus
numeric sheet addressing.
Alignment holds source frames and the axis prefixes needed for result-anchor conversion.
Axis content comparisons use the complete historical value, so newly materialized
geometry is compared with its implicit defaults.
Table duplicate removal includes external comparison columns in its source guards.
Image alignment holds where the stored image sits, its `frame`, as a shape's and a chart's.

Logical-axis content regions use a private workbook-lifetime fact holder.
Sheet insertion, deletion and undo do not create or remove that holder. Its
derived contents stay out of public receipts, and derived enumeration preserves
the original sheet and axis order when facts for an object are merged.
Every declared value is answered for every object of its type, `null` where the
object has none. One is left out only past a size limit, which a host takes as not known.
The same holder retains conditional-clear coverage independently of stored sheet
edits, so historical recipients remain visible when public receipts omit private facts.

The canonical model exposes typed owning cell maps and owning drawing indexes.
Public loads translate their references to tool IDs. Read-only indexes expose
tables, pivots, groups and style definitions while embedded feature registers
remain authoritative. Environment sampling follows owning maps, excludes image
containers and uses recorded bindings when replay allocates fresh identities.

Cell entry holds source expressions, names, table definitions, destination
values, covering constraints and fitted-row inputs. Formatting holds assigned
styles and fitting dependencies. Tables, filters, outline operations and sparse
metadata clears declare their bounded source and destination footprints.
Absolute assignments also hold the observed field being replaced, following the
same-field decision. Conditional shape fill requires its branch's explicit
parameter rather than a static target shared by both branches.

Outside rereads pair the canonical imported file model with the retained
KDM state, then apply changed fields as an import transaction. Persisted row and
object identities, editor state and undo histories are retained. New objects
are created in reference dependency order. Saved pane origins and zoom are
restored from the file separately from KDM state content. Deleted active editor
targets are refused. Dependent premise planning reopens a KDM state snapshot with
blobs, editor state, clipboard content and the captured painter source in an
isolated session.

Receipts describe the settled saved model; unavailable before/after values may
be omitted. Closing the last workbook can return a closed result without a
document view. Gate regression cases exercise these contracts through both native
bindings and the headless executable. Every registered write and retained
handler-reading path has a bidirectional comparison of declared content,
identity, position and address facts. The original blind families and labelled
binding entry supplement retain their provenance. Missing facts fail the gate;
excess facts have decreasing global, per-path and per-class ceilings. These
comparisons are separate from invocation, metadata and sampled footprint checks.
Conservative fallbacks still prevent a complete precision claim.

- No threading in calc (see [hardware-parity.md](parity/hardware-parity.md)).
- No string catalog or text shaping (see [localization-parity.md](parity/localization-parity.md)).
- XLSX reader builds the whole workbook in memory; no streaming.
- Unmodelled XLSX parts are not carried through a save.

## The `.ksheet` file

Kition Sheet's own format, for when a person asks for it (File › Save as Kition Sheet) and for
Kition One. A new workbook is an `.xlsx` (`kit.json` `creates` lists it first; the second entry
makes a `.ksheet` for that explicit choice); the `.xlsx` carries no document id.
`crates/formats/ksheet` gives the format's parameters (media type `application/vnd.kition.sheet+zip`,
`kition.sheet`, `kit.sheet`, the error codes `not-a-sheet`, `damaged`, `newer-version`) to
kition-base's `kition-container`, the one reader and writer of the Kition document file (KitModel
M25 to M27): a ZIP whose first entry is a stored `mimetype`, then `meta.json` (format, kit, KDM and
schema versions, the document id) and `content.json`, the `kit.sheet` KDM state's KDM content;
entries it does not know are kept when read, and refused names, encryption, ZIP64 and oversize
entries are `damaged`.

`kdm_model::ksheet` reads and writes it. The file holds the state and no history: no formula
results (the workbook is calculated again on open, as from a KDM state; in manual calculation the
file has the results it shows in an entry of its own, `results.json`), no picture bytes (asset
references), no view state, no record of row and column moves (`axisChanges`, `axisHistory`), and
no deleted row or column nothing names; a deleted line a stored reference still ends on (a print
area, a range) stays, since that reference resolves through it. The same state writes the same
bytes. Entries of the file the kit does not know are kept with the open document
(`DocState::ksheet`) and written back after the content by every save of the same document;
`file.fork` replaces the KDM state in the file's bytes and leaves them too. Opening a `.ksheet`
opens its content as the KDM state (`Session::open_ksheet`): the same document id and object ids. Saving one writes the KDM state's content (`Session::ksheet_bytes`, or a
KDM state made from the workbook when it has none yet). The headless kit answers `file.identity` and
`file.fork` from it; an `.xlsx` embeds no KDM state. With an Excel workbook open, File › Save as
Kition Sheet writes a `.ksheet` beside it through the host (`web/src/exportFile.ts`, `bytesAs`). A
`.ksheet` becomes an `.xlsx` in the export dialog (`file.export`, which says what the `.xlsx` does not
hold), as every other format does.

### Stored values

Every value inside a register, a map entry or a mark of the KDM state, and so of `content.json`,
follows KitModel's value rules (M28, M29), and commands answer and take the same JSON and units
(`cell.get`'s `style`, `format.set`, a rule in `format.manageConditional`, `page.pageSetup` and
`page.margins` (margins in points, the scale a fraction), `file.inspect`'s row heights and column
widths (points)):

- Member names are lower camel case (`numberFormat`, `diagonalDown`, `headerRow`, `printArea`); a word of a
  fixed set is lower camel case (`"center"`, `"thin"`, `"moveAndSize"`, `"veryHidden"`; the date system is `"1900"` or `"1904"`);
  a value of several shapes is an object with its `kind` (a conditional format's rule
  `{"kind": "cellValue", …}`, a threshold `{"kind": "percent", "value": 0.5}`, a filter's criterion
  `{"kind": "values", …}`); a pair of a name and a value is an object (`cellStyles`
  `[{"name", "style"}]`, a comment's `replies` `[{"author", "text"}]`, a filter's `criteria`
  `[{"column", "criterion"}]`, a sheet's `farRows` `[{"index", "info"}]`).
- Nothing unset is written: an absent member is unset, never `null`.
- Lengths are points: where an object sits (`from.dx`, `from.dy`, `width`, `height`), a row's height and a
  column's width (`info.height`, `info.width`, `defaultRowHeight`, `defaultColWidth`), a form control's corner
  offsets, page margins and the workbook window, a shape's pen width and effects. A shape's turn
  is degrees, clockwise. The print scale, the window's tab share, a conditional
  format's percent and percentile thresholds and a top filter's or top/bottom rule's `count` with
  `percent` are fractions (1 is 100%).
  The engine keeps pixels at 96 dpi, inches, percent and twips in memory and converts exactly
  where it writes and reads (`kition_sheet_model::forms`).
- Kept in the spreadsheet's own units, as the format defines them: a column's width is a length,
  not a count of characters (the character unit depends on the workbook's default font); a cell's
  indent is a level; its text rotation is degrees from -90 to 90, or 255 for stacked text. A
  conditional format's percent and percentile thresholds are ratios from 0 to 1 in storage,
  commands and reads; the engine's model and the `.xlsx` keep the file's 0 to 100, converted where
  they are stored and read.

A cell format's colour (`Color`) is stored as the shared office colour
(`kition_office_core::stored::Color`): `{"rgb": "#C00000"}`, or a theme slot by name with
SpreadsheetML's tint as luminance transforms (`t < 0` is `luminanceMultiply` 1 + t, `t > 0` is
`luminanceMultiply` 1 - t and `luminanceOffset` t, the same arithmetic, so the colour resolves and the `.xlsx`
writes as before). Automatic is no colour: a member holding it is left out, and where a colour is
required it is `{"auto": true}`. In memory the engine keeps its own cell colour (automatic, RGB,
a theme index with a tint) and theme, and converts at the storage and command boundary: automatic
and indexed colours are spreadsheet values, and the `.xlsx` output stays identical (owner's
decision, 2026-12-05). A rich text run's `color` mark is the shared colour too (an index as its
legacy palette colour); what the `.xlsx` needs to write the run back unchanged and the shared
colour cannot hold (the index, the `FFRRGGBB` spelling, an unrounded tint) is the kit's own
`colorKept` mark, written only when it differs from what the shared colour gives back and read
only while that colour is unchanged. A palette's recently used colours are stored the same way
(`[{"color", "kept"?}]`); its indexed colours are `"#RRGGBB"`.

The theme is the shared office theme (`kition_office_core::stored::Theme`): what Sheet parses of
the theme part (its name, the twelve colours, the heading and body fonts' Latin faces) is in the
shared members (`colors` by slot name, `fonts.major.latin`, `fonts.minor.latin`); the rest of the
part (the format scheme, East Asian, complex-script and per-script fonts, the colour scheme's name,
system colours) stays only in the part kept as the file wrote it, the kit's `raw` member beside
them, which the `.xlsx` writer writes back while the parsed members still say what it says.

A chart is the shared stored chart (`kition_office_core::stored::Chart`, `KitDrawing` 10.9)
beside the kit's own placement, its object id and cell anchor (`Chart { id, anchor, chart }`): its
data are references into the workbook, `{"ref": "Sheet1!$B$2:$B$5"}` for a series' `name`,
`values`, `categories`, `xValues` and `sizes` and the chart's `source`, and inline values only
where the file gave literals (a series' `values` as numbers, the chart's `categories` as texts).
Its type is the shared type: a Sheet type the description names by its element is
`{"other": …}` (`bubbleChart`, `stockChart`, and a 2016 chart's layout: `waterfall`, `funnel`,
`treemap`, `sunburst`, `boxWhisker`, `clusteredColumn` for a histogram), a scatter chart joining
its points has `scatterStyle` `lineMarker`, and a combination is a chart whose series have types
of their own (every series of a combination has one) or sit on the secondary axis. A pie's slice
colours are its first series' `points[].fill`; a waterfall's totals are its first series'
`totals`. The renderer and the `.xlsx` writer work from the stored chart through
`kition_sheet_model::Plot`, which tells these apart and is never stored. `drawing.describe` and the
`chart.*` commands read a chart through `stored::Chart::resolved` over the workbook's cells
(`kition_sheet_chart::WorkbookCells`, the shared `Cells`) and the shared conversion to `ChartSpec`.
In the KDM state a `Chart` object's `parts` map has one entry per member of the shared chart (and
the chart's `id`), each reference's formula in the KDM state's id form, so rows inserted above the
data move it.

The `.xlsx` chart reader keeps, beyond the description's members: a legend at the top right, the
chart style only when the file names one, literal names, values and categories inline, X values
and bubble sizes apart from categories, every series' points with their own colour, all
trendlines with their name, intercept and pen, error bars of every direction and type (plus,
minus, custom amounts, no end cap, pen), the bars' gap width and overlap, a doughnut's hole and a
pie's first slice angle, each left out where it is what the writer writes anyway; colours keep
their transforms (a theme colour is written as `a:schemeClr`). The chart part is not kept
(`kept` stays empty): the writer writes every chart from the stored chart. A trendline's and an
error bar's kind is stored, taken, read and drawn as a word (`exponential`, `movingAverage`,
`standardError`, `custom`); only the reader and writer of the chart part use the file's codes
(`exp`, `movingAvg`, `stdErr`, `cust`), and its percent for a `percentage` amount, which a chart
stores as a ratio (0.05 for 5%). The one list of both is `crates/engine/model/src/chart_words.rs`.

The document properties are the workbook's `properties` register, the shared office type
(`kition_office_core::stored::DocProps`, KitCommon CM-P1): `title`, `subject`, `author`,
`keywords`, `description`, `category`, `company`, `lastModifiedBy`, `created`, `modified`, and the
custom properties as `custom`, name to text, number, boolean or `{"date": …}`, read from
`docProps/custom.xml`. The part as the file wrote it is kept beside them (`customXml`, the kit's
own member) and written back while `custom` still says what it says; otherwise the part is
written from `custom`.

A floating picture has the shared office picture's `crop` (`[left, top, right, bottom]` as
fractions) and `adjust` (brightness, contrast, recolouring) in its `props`, left out when they
change nothing; the `.xlsx` reader takes them from the picture's `a:srcRect` and its `a:blip`
effects (`a:lum`, `a:grayscl`, `a:biLevel`, `a:duotone`, `a:clrChange`, `a:alphaModFix`) and the
writer writes them back. Its bytes are an asset reference (`asset`, KitModel M30), as are a
picture in a cell's (with its `altText` beside it) and the kept and smart-graphic parts' (`asset` and
`mime` in place of `data` and `contentType`).

A drawing shape (`Shape`, `crates/engine/model/src/features.rs`) is the shared drawing object
(`kition_office_core::stored`, KitDrawing DR-S1) beside the kit's own cell anchor, in memory and
stored alike: `geometry` (a DrawingML preset with `adjust` values by guide name, or custom paths with
the file's `a:custGeom` kept as `source`; left out for a plain rectangle), `fill`, `stroke` (its
width in points) and `effects`, all in their shared JSON, its `rotation` in degrees and
`flipH`/`flipV` (the frame's members, beside where it sits: `from`, the cell it starts in and its
offset `dx`, `dy` there, its `width`, `height` and `mode`, which every floating object shares). Its `kind` is a word `drawing.describe` reports (`shape`, `textBox`,
`ink`; `icon` is the kit's own): a rectangle, an ellipse or an arrow is a `shape` whose geometry is
`rect`, `ellipse` or `line` with a tail arrowhead. An ink shape holds its strokes in `ink` as
`kition_office_core::ink::InkStroke` (points in points from the shape's corner). Its `text` is
the shared text (`kition_office_core::stored::TextBody`: its vertical alignment, insets, wrap,
autofit, warp, list style; paragraphs with their properties; runs with theirs, a run's colour a
shared colour; line breaks and fields), its runs in one form (adjacent runs alike are one, none
empty: `kition_sheet_model::shape_text::normalize`); an icon's name is one plain paragraph. What
the text leaves out is drawn by DrawingML's defaults, as a file made elsewhere means it: 11
points, insets 0.1 inch across and 0.05 inch down, wrapped, at the top, each paragraph to the left,
in the colour its style's font reference gives; `drawing.describe` reports that vertical
alignment and alignment. A shape made in Kition (not a text box) stores the kit's look when it gets its first
text (`Shape::kit_text`: vertically centred, paragraphs `align: center`), so what is stored, and the
`.xlsx` written (`anchor="ctr"`, `algn="ctr"`), says how it is drawn. Plain text put into a shape
(typing, `shape.setText`, `drawing.text` with `text`) keeps the looks of the characters it keeps
(`shape_text::retext`). `connection` and `styleRefs` stay the kit's own members. In the KDM state,
`frame` holds `from`, `width`, `height`, `mode`, `rotation` and the flips, and every other member
is a field of its own, named as stored.

A shape's text is one KDM `text` field so two people can type in one shape: its characters, the
paragraphs separated by `\n` and a line break `U+000B`, each run property a mark under its shared
name and value (`RunProps::to_marks`, `RunProps::from_marks`; schema marks from
`RunMark::definition`), a field run (`a:fld`) also the kit's `field` mark (and a date field's pattern its `format` mark). The text's frame is the
field `textFrame` (`TextBody::frame`) and the paragraphs' properties the field `paragraphs` (each
`Paragraph::without_runs`, in order), each left out when nothing is set. kition-slide makes each
paragraph an object of its own with its own text field and properties; a sheet shape keeps one
field and one list. What that costs: two people changing paragraph properties of one shape at once
(one centring the first paragraph, the other indenting the second) keep one person's list, not
both; and a paragraph another person starts concurrently has no properties of its own until it is
written again. Characters and run formatting merge as in a cell.

What the `.xlsx` needs to write a shape back as it read it and the shared value cannot hold is in
kit-own members ending in `Kept`, written only when they differ from what the shared value would
write, used only by the `.xlsx` writer while the value still says what it said, dropped when the
value is edited, and never read by an editor or an agent: `adjustKept` (the preset's `a:gd`
guides in the file's order with formulas other than `val N`), `gradientKept` and
`strokeGradientKept` (a gradient that left out `rotWithShape` or `a:lin@scaled`, which the writer
otherwise writes), and `textKept` (the `xdr:txBody` as the file wrote it, when the writer would
write the text otherwise: another attribute order, `vertOverflow`, `horzOverflow`, hyperlinks,
picture bullets, a paragraph's `a:defRPr`), written back while reading it still gives `text`. `drawing.describe` gives a shape through the shared conversions from
`stored` to `model` (`TryFrom`/`From`), so what it answers is a subset of what is stored, member
for member; `drawing.format` and `drawing.insert` convert back the same way and put the values on
the file's grid. The DrawingML reader and writer (`crates/formats/xlsx/src/dml.rs`) are the one
place the file's units are converted: EMU to points, 1/60,000 degree to degrees, 1/100,000 to
fractions, 1/100 point (a run's size, spacing and kerning, a paragraph's spacing in points) to
points; it reads and writes a shape's `xdr:txBody` as the shared text.

## The person's view

The sheet shown, the active cell and where the grid is scrolled with its zoom are the person's,
kept by the host per person and device (capability `view-state`, `web/src/viewState.ts`): `{v: 1,
page, camera: {x, y, zoom}, active}`, the sheet named by its tool id (`sheet:<sheetId>`, the
engine's `pages`). Read as a workbook opens, before the grid draws: the kept view wins over the one
an `.xlsx` carries, which the engine restored as it opened the file; a kept sheet that is gone
leaves the file's view, its camera and cell with it. Written a second after the view rests, at once
when another sheet is shown and when the page goes away, and after each save. A `.ksheet` and the
KDM state hold no view; an `.xlsx` is written with the current person's view, as the format does.

## Comments

A cell's comment is a `CommentThread` (KitModel M23) anchored to the cell, `{ids: [sheet, row,
col], page: sheet, label}` with the line objects `anchors.rs` names cells by
(`crates/kdm/kdm-model/src/comments.rs`). Its `comments` are the comment and then its replies,
each a `Comment` with its writer's principal (`author`, empty when the engine or a file wrote it),
their name, its `body` and `created`, and what the file said of it (`uid`, its id there; `person`,
its writer's person; `written`, the file's `dT`; `mentions`); the thread has `resolved`, `kind`
(`note`, an Office note; `thread`, a threaded comment) and `hidden` (a note shown only on hover;
left out, hidden), and a note its runs as the file gave them (`note`, with the writer's name line)
and its box (`shape`). Nothing in the content
points at a thread: a sheet's comments are the threads anchored on it, and a person who may only
comment changes only these objects. A thread's tool id is `thread:<id>` and a comment's
`comment:<id>`, the ids `comment.list` and the comment commands give; rows and columns moving keep
the thread's `address` and label current. A thread whose cells are deleted stays, `orphaned` in
`comment.list` (KitCommon CM-C4): its anchor has the label and what the cell showed, and names no
objects (`Workbook::lost_threads`); one about a range of which cells are left goes to the first of
them, and a note goes with its cell. Of two threads started on one cell at the same time, the first by its
object id is on the cell and the other is kept without one. The panel shows such a thread, `comment.move` puts it on another
cell, and an `.xlsx` has no place for it: the document's KDM state keeps it. A comment that opened its
thread is deleted alone while others are left, and the thread keeps its id.

An agent and a host's steps call the seven commands of KitCommon section 3 in the form of every kit
(`bindings/wasm/src/agent_comments.rs`): a thread or a comment by its `id`, a place by its `anchor`,
never the selection. The editor's own calls name a cell or mean the selection.

An `.xlsx` carries a thread as [MS-XLSX] gives it: the sheet's threaded comments part (each comment
with its `id`, `personId`, `dT` and mentions, the replies with `parentId`, `done` when resolved),
the people in `xl/persons/person.xml` (with their `userId` and `providerId`; a writer known only by
name has `providerId="None"`; a person Kition made for a mention, `providerId="PeoplePicker"`, is
written by name only, its `userId` the name: no user id of the host goes into the file, KitCommon
CM-C13, and the document's comments part keeps the ids), and a placeholder in the comments part for readers without threaded
comments (author `tc=<id>`, `xr:uid` the thread's id). A note is a legacy comment (its runs and
`xr:uid` as the file had them) with its VML shape (its anchor counted from the cell, so it moves
with it, its size, fill and border colour), `x:Visible` when it is shown; the grid draws a shown
note's box where its anchor places it, with its fill, border and runs. What the file said is kept; an id a
comment lacks is made from what it names when the file is written, so the same workbook writes the
same bytes, and a comment written here gets its id and time when it is written. A cell holds a note
or a thread: a note takes no reply until `comment.convertNotes` makes it a thread. Sorting and
cutting move a cell's comment with it; copying gives the copy new ids. No Kition extension keeps
comment state.

Who may change a comment follows the host's `document.comments` (`setCommentIdentity`,
`setCommentOnly`, from `web/src/engine.ts`): the person writes as themselves whatever a call
names; only a comment's author edits its text (by principal for one written here, by name for
one read from a file); anyone who may comment resolves and reopens any thread (KitCommon CM-C12);
an editor deletes and moves any thread, a commenter only their own and none in bulk. An agent
writes under an id of its own (`agent:<person>`, `kition_kit::comments::author_of`), so it edits the
text of its own comments only, and what it may delete and move follows the person it works for; so do a
host's steps. A person no one names, in a session that knows no one, is checked for nothing.

In the editor (`web/src/CommentMarks.tsx`) a thread is marked by its cell's corner; a thread about
a range is outlined while its marker is hovered or it is selected. A resolved thread is marked only
while it is selected in the comments panel. New Comment (the Review and Insert tabs, the cell's
context menu, also for a person who may only comment, the panel's New, Cmd+Alt+M) opens the
panel's new thread on the selection, whose cells stay marked (dashed) until it is sent or
cancelled, wherever the grid is scrolled. Pressing a marker shows its thread beside the thread's
cells (`markers: 'kit'`), clear of them; with the comments panel open the thread is also the one
selected there. Going to a thread (the panel, a marker, the next or
previous comment) selects its cell, or its range with its cell active, and shows it, from another
sheet or with the cell already active.

## Pictures and parts as host assets

The KDM state holds pictures, pictures in cells, smart graphics' parts and parts kept as written as
`kition-asset:<sha256>` references (`crates/kdm/kdm-model/src/assets.rs`): an `Image`'s `asset`
(`{ref, mime}`), a `Cell`'s `picture` (`{asset, mime, altText}`), and `asset` in place of `data` in
the parts inside the workbook's and the sheets' `props`. Smart graphics (`diagrams`) and form
controls (`formControls`) are in the sheets' `props`, so they survive a collaborator's change, a
merged draft and a reopen from a KDM state. The engine keeps the bytes it has in its session blob
store under the same hash (a file's own pictures, a picture just inserted), for drawing and for
writing files; a reference whose bytes it lacks reads as an empty picture that names it (`awaited`),
is written back as that reference wherever it is copied, and is the same picture as its bytes. No
bytes travel with changes, snapshots or checkpoints: the engine's `blobs` and `blobsSince` answer
none. The editor (`web/src/assets.ts`) puts what the engine has into the host's asset store
(`assets`, `assetBytes`, `putAsset`) and fetches what it lacks (`getAsset`, `addAsset`, checked
against the hash; the view is read again and the canvas repaints). A file opened beside its KDM
state gives its own pictures' bytes first. A host that keeps no assets cannot take a picture:
`image.insert` is refused with a notice, and a paste from another workbook leaves its pictures out
(`setKeepsAssets`). The headless kit has no host asset service yet: it writes a
picture whose bytes it lacks as an empty one.

## Live co-editing

When the host offers ordered editing, every editor opens the same KDM state save point.
Opening the XLSX with its matching snapshot preserves the version and snapshot bytes. Sheet
restores the personal view from the file. An outside content edit becomes one system import.
The host orders submissions. Sheet applies each incoming batch to its workbook and keeps the
person’s in-progress cell or shape text in editor state. The cell editor keeps its selection
and input-method composition. If its row, column, sheet or drawing disappears, Sheet closes
the edit and shows a notice. Undo and Redo act on the person’s submissions.

A materialized cell belongs to the sheet’s `cells` map. Its key combines its row and column
tokens. Inserting a line before either materialized line changes the displayed address and
preserves the key. Sparse positions can have positional tokens, and an empty cell can have
no object yet. Cell and multi-cell edits therefore request intersecting rectangles on the same
sheet, using zero-based, half-open row and column intervals. Drawing edits request the
sheet and drawing object IDs. Inserting or deleting lines requests just the named rows or columns.
A sort requests its data rectangle. Renaming, deleting, moving and hiding a sheet request
that sheet. Frozen panes use a sheet-specific item lease. On an ordered submission the
engine reports the logical line edits in execution order, including changes to empty lines.
The host moves the other sessions’ range leases in the same commit as the workbook change
and broadcasts the resulting table. Each receiving editor keeps its selection, draft, caret
and composition on the surviving cell. Deleting that cell discards the uncommitted draft
and shows the author a notice. Fill, paint and cell-move drags acquire their destinations when the pointer is released.
A cut also leases its source, including when it belongs to another sheet. A refused edit shows the holder’s name. Sheet releases the
grant on completion, cancellation or removal of the target.

Scopes on different sheets never collide, a whole sheet’s included. A new drawing object
(a shape, chart, picture, equation or pen stroke) takes no lease: its id is new, so nobody else
can be editing it; the eraser and the lasso lease the sheet. The engine’s `collaborationScope`
answers `null` when a request needs no lease and throws when it cannot compute the scope (no
KDM state yet, no request kind, a sheet without an object id); the editor refuses such a request
while the host coordinates leases instead of running it unleased (`web/src/leaseGuard.ts`), and
an agent’s step gets a scope the lease store always refuses. A refusal always tells the person:
who holds the scope, or that the other editors cannot be reached (the host answers
`unavailable`), or that the change cannot be coordinated. A lease taken when a cell edit or a
drag began is reconfirmed before the edit commits (the key or click that commits it, the
drag’s release): when it expired while the connection was down and someone else holds it now,
the cell edit stays open with its draft and the drag is cancelled.

The editor shares its selection, caret, text range and viewport with the host, including when
the workbook is read-only. The SDK overlay draws peer names, selections, held objects and
history-author outlines over the canvas. Sheet supplies object and text geometry in canvas
pixels, accounting for the viewport, zoom and frozen panes. The workbook, file renderer,
print output and thumbnails contain only document content.
