<div align="center">

# Kition Sheet

**Kition Sheet: a spreadsheet editor for .xlsx files with formulas, for people and AI agents**

Formulas · Number formats · Filters and sorting · Table styles · Many sheets · Agent tools with checks

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5645d4)](LICENSE)
[![npm: @kition/sdk/embed](https://img.shields.io/npm/v/@kition/sdk?label=%40kition%2Fsdk&color=5645d4)](https://www.npmjs.com/package/@kition/sdk)
[![KHP 202612](https://img.shields.io/badge/KHP-202612-5645d4)](https://github.com/kitharness/kitharness)
[![Engine: Rust](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-5645d4)](bindings/wasm)

[Use it in Kition](https://kition.ai) · [Embed it](#embed-it-in-your-app) · [Give it to your agent](#give-it-to-your-agent) · [Showcase](https://github.com/KitionAI/kition-showcase/tree/main/sheet) · [Developer docs](https://developer.kition.ai) · [KHP](https://github.com/kitharness/kitharness)

</div>

A workbook is a web of formulas. Insert a row, rename a sheet or sort a table, and every
reference has to follow. Many tools that open an `.xlsx` show the numbers but drop the formulas,
the formats or the second sheet. An AI agent has it worse: it sees cells as text, and cannot tell
a total from a number someone typed.

Kition Sheet is a spreadsheet built around the `.xlsx` file. You work in a grid, with a ribbon, a
formula bar and sheet tabs. An AI agent works on the same workbook through tools that run the same
engine and the same commands. It writes formulas, reads back what they compute, and asks the
kit's check for errors.

<img src="assets/readme/hero.png" alt="The Sheet editor on a café chain's quarterly roll-up: a summary over three coloured store sheets, with a 3-D SUM across them in the formula bar and a stacked column chart." width="100%" />

## What it does

### Why Sheet

- **Formulas you can trust.** Common functions give the reference results, to 15 significant
  digits. References stay right when you insert, delete, copy, cut or sort, and when you rename
  or move a sheet.
- **Type formulas the way you expect.** Point at cells and see each range outlined in its colour.
  Pick a function from the list, read its arguments as you type, and press F4 to make a reference absolute.
- **Numbers that look like what they are.** Currency, accounting, percent, dates and your own
  format codes; fonts, fills, borders, merged and wrapped cells; table styles by theme colour.
- **Find the rows you need.** Filter buttons list a column's values with their counts, and take
  text and number conditions. Validation lists offer the allowed entries in the cell.
- **An agent works on the same workbook.** It names the sheet it acts on, so it never moves your
  selection. It writes values and formulas, reads them back, and fixes what the check reports.
  Its edits can go to a draft that you review and merge.
- **Open source, in Rust.** Apache-2.0, engine and editor. The engine is compiled to WebAssembly
  and runs in a Web Worker, off your page's main thread.

### See it

<table>
<tr>
<td width="50%"><img src="assets/readme/formulas.png" alt="A SUM formula typed in a cell: the range it names is outlined in blue on the grid, and the function's arguments appear under the cell." /><br /><b>Formulas</b>: the range you name is outlined in its colour, and the function's arguments appear as you type.</td>
<td width="50%"><img src="assets/readme/number-formats.png" alt="The Format Cells dialog on a long date, showing its format code and a sample, over a gallery of the same numbers in a dozen formats." /><br /><b>Number formats</b>: currency, percent, dates and your own format codes, with a sample before you apply them.</td>
</tr>
<tr>
<td width="50%"><img src="assets/readme/filter.png" alt="A Region column's filter list open on a sales order sheet: sort buttons, a search box, and four regions with the number of rows each." /><br /><b>Filters</b>: sort a column, or keep the rows you want from its values, with how many rows hold each.</td>
<td width="50%"><img src="assets/readme/table-styles.png" alt="A warehouse inventory table with the Format as Table gallery open: light, medium and dark styles in the theme colours." /><br /><b>Table styles</b>: format a range as a table and pick a style by theme colour, or make your own.</td>
</tr>
</table>

### Made with Sheet

<table>
<tr>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/sheet/regional-sales-heat-map"><img src="assets/readme/made-1.png" alt="Twelve months of sales for ten regions, shaded from low to high by a three-colour scale." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/sheet/website-relaunch-gantt"><img src="assets/readme/made-2.png" alt="A seven-week website relaunch plan with its Gantt bars drawn in the cells." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/sheet/print-shop-invoice"><img src="assets/readme/made-3.png" alt="A print shop invoice with line discounts, sales tax, a deposit and the balance due." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/sheet/profit-bridge-waterfall"><img src="assets/readme/made-4.png" alt="A waterfall chart that walks operating profit from last year to this year." /></a></td>
</tr>
</table>

Every sample is built with Sheet's own commands. [See all of them](https://github.com/KitionAI/kition-showcase/tree/main/sheet).

### Formats

| Opens | Creates | Exports |
| --- | --- | --- |
| `.xlsx`, `.xlsm`, `.xltx`, `.ksheet` (edits and saves them; an `.xlsm` keeps its macros; a new workbook from an `.xltx` or `.xltm` is an `.xlsx`); `.xltm`, `.xls`, `.xlt`, `.et`, `.ett`, `.xlsb`, `.ods`, `.csv` (to read) | `.xlsx`, `.ksheet` | `.pdf`, `.csv`, `.html`, `.png`, `.xlsx`, `.xltx` |

## Quick start

### Use it in Kition

In Kition, an `.xlsx` workbook opens in this editor. Kition's agent edits the same workbook with
the kit's `sheet_*` tools. [Download Kition](https://github.com/KitionAI/kition/releases/latest).

### Embed it in your app

Sheet's editor is a static package you host yourself, mounted into your page with
[`@kition/sdk/embed`](https://www.npmjs.com/package/@kition/sdk). You keep the files and the users;
the editor reads and writes through the functions you give it.

1. Download the kit's editor package from npm, `@kition/sheet` (`npm pack @kition/sheet`), and
   serve the `sheet-ui/` folder inside it as static files on its own origin, with the headers in the
   [embed reference](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/reference/embed.md).
2. Install the SDK and mount the editor:

```sh
npm install @kition/sdk
```

```ts
import { KitionEmbed } from '@kition/sdk/embed'

const editor = await KitionEmbed.mount(document.getElementById('sheet')!, {
  kit: { id: 'kit.sheet', url: 'https://kits.example.com/sheet-ui/' }, // the package you host
  file: { id: 'q3-rollup', name: 'Q3 roll-up.xlsx' },
  storage: {
    read: async (id) => api.read(id),                    // { bytes, version }
    write: async (id, bytes, { expectedVersion }) =>     // refuse a stale version
      api.write(id, bytes, expectedVersion),             // { version }
  },
})
```

Every save carries the version it read, so an edit made elsewhere is never written over. Identity
and permissions, co-editing, and an agent's draft reviewed in your page are in the
[embed guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/embed.md).

### Give it to your agent

The engine also runs headless, and `kition`, the Kition SDK's command line, serves it as MCP tools
(`sheet_inspect`, `sheet_run`, `sheet_check`, …) on a folder of workbooks, for any MCP client.
Nothing is compiled: you need neither Rust nor the Kition app. Install `kition`, then connect your
agent in the folder:

```sh
npm install -g @kition/cli        # Node.js 20 or later; gives the kition command
kition agent add claude           # or codex, cursor: registers kition's MCP server
```

Without installing it:
`claude mcp add kition -- npx -y @kition/cli mcp --workspace "$PWD"`. Without Node.js, install
`kition` with `curl -fsSL https://unpkg.com/@kition/cli/dist/install.sh | sh`
(Windows: `irm https://unpkg.com/@kition/cli/dist/install.ps1 | iex`)
and run the same `kition agent add`.

`kition` holds no kit. The first time the agent opens an `.xlsx` file, through the `kit_inspect`
tool the server offers until Sheet is installed, `kition` downloads Sheet's headless executable into
`~/.kition/kits` and the sheet tools appear. `kition kit install sheet` downloads it ahead of time,
and `kition kit upgrade` moves it to the newest version. Claude Desktop, Cursor, Codex and the other
commands are in the SDK's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md#connect-your-agent)
and [`kition` guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md). To run a
build of your own (working on the kit itself), see
[docs/development.md](docs/development.md#the-headless-kit-for-an-agent).

A real session on a copy of the showcase's café chain roll-up, abridged:

```text
> sheet_inspect {"path":"rollup.xlsx","preview":false}
Opened `rollup.xlsx`: 1916 × 2158
{"content":{"columns":["A","B","C","D","E","F"],"range":"A1:F15","rows":[[1,"Café Chain · Q3 Roll-up",null,null,null,null,null], …
  [8,"Chain total",81100.0,85600.0,87350.0,254050.0,1.0], …
  [15,"Merchandise",8950.0,"Hilltop",null,null,null]],"sheet":"Summary"},
 "details":{…,"sheets":["Summary","Riverside","Old Town","Hilltop"],…},"revision":"hpr0",…}

> sheet_run {"path":"rollup.xlsx","basis":"hpr0","steps":[
    {"command":"range.setValues","params":{"range":"Summary!A16","values":[["All categories","=SUM(B11:B15)"]]}},
    {"command":"sheet.read","params":{"range":"Summary!A16:B16"}}]}
Ran 2 commands on `rollup.xlsx` (saved): 1916 × 2158 Changes: objects 3 created, 2 changed.
{…,"completed":[{"command":"range.setValues","result":{"cells":2}},
  {"changed":false,"command":"sheet.read","result":{"range":"A16:B16","sheet":"Summary","values":[["All categories",254050]]}}],
 …,"revision":"hpr1","saved":true}

> sheet_check {"path":"rollup.xlsx"}
Checked `rollup.xlsx`: the kit found nothing wrong.
{"diagnostics":[]}
```

The agent added a total under the categories as a formula, not a typed number, and read it back:
254,050, the same as the chain total above it. Every write names the revision it read (`basis`),
so a write over something another writer has since changed is refused. The agent's guide is
[agent/guide.md](agent/guide.md).

## Maturity

Version 0.2.2026122913 · KHP 202612, conformance level `agent-ready`.

| Works today | Partly there | Not yet |
| --- | --- | --- |
| Entering values and formulas; results to 15 digits<br />References that follow inserts, deletes, copies, sorts and sheet renames<br />Number formats, fonts, fills, borders, alignment and merging<br />Filter buttons, validation lists, table styles, frozen panes<br />Sheets: insert, rename, colour, move, hide; agent tools with drafts | Charts and pivot tables<br />Conditional formatting<br />Comments and notes<br />Export to PDF, CSV and web page; printing and page setup<br />Text to columns, subtotals and Goal Seek | Password-protected workbooks<br />Saving as `.xls`, `.ods` or `.xlsb` (they open read-only)<br />Key tips and scrollbars in the editor<br />Slicers, calculated fields and pivot charts<br />Shaping for Arabic, Devanagari and Thai text |

Known gaps: [docs/gaps.md](docs/gaps.md). What's next: [docs/roadmap.md](docs/roadmap.md).

## Build and contribute

Build and test instructions are in [docs/development.md](docs/development.md). Read
[CONTRIBUTING.md](.github/CONTRIBUTING.md) before opening a pull request, and ask questions in
[Discussions](https://github.com/KitionAI/kition/discussions) or on [Discord](https://discord.gg/xKu4UZp3q8).

<!-- kition-family:begin (generated by kition-base from templates/community/repositories.json, its family; edit the data there, not this text) -->
## The Kition family

Kition is the open pro suite for AI: 16 kits, editors that people and AI agents use on the same files, and the products around them ([all repositories](https://github.com/KitionAI)).

| Product | What it is | Links |
| --- | --- | --- |
| Kition Desktop | The open pro suite for AI: 16 editors and an agent in one desktop app | [GitHub](https://github.com/KitionAI/kition) · [kition.ai](https://kition.ai) |
| Kition Showcase | Sample files for every kit | [GitHub](https://github.com/KitionAI/kition-showcase) · [kition.ai/showcase](https://kition.ai/showcase) |
| Kition SDK | Put Kition's editors in your product, and give the same files to your AI agent | [GitHub](https://github.com/KitionAI/kition-sdk) · [developer.kition.ai](https://developer.kition.ai) |
| `kition` command line | Install kits on demand and run them for your agent: `npx @kition/cli` | [developer.kition.ai](https://developer.kition.ai) · [Guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md) |
| Kition One | A self-hosted team workspace built on Kition's kits, with real-time co-editing; in development | [one.kition.ai](https://one.kition.ai) |
| Kit Harness Protocol (KHP) | The open protocol by which an AI agent uses a kit | [GitHub](https://github.com/kitharness/kitharness) · [kitharness.org](https://kitharness.org) |
| Kition Base | What Kition's kits are built on: the engine contract, the data model, the protocols and the editor | [GitHub](https://github.com/KitionPkg/kition-base) |
| Kition Tessera | The design system for kits | [GitHub](https://github.com/KitionAI/kition-tessera) · [tessera.kition.ai](https://tessera.kition.ai) |
| Kition Universe | A 3D map of the kits and what they make | [GitHub](https://github.com/KitionAI/kition-universe) · [universe.kition.ai](https://universe.kition.ai) |
| Kition Resources | The open fonts and the recordings of instruments the editors use | [GitHub](https://github.com/KitionAI/kition-resources) |

| Product line | Kits |
| --- | --- |
| Office | [Note](https://github.com/KitionAI/kition-note) · [Table](https://github.com/KitionAI/kition-table) · [Board](https://github.com/KitionAI/kition-board) · [Doc](https://github.com/KitionAI/kition-doc) · **Sheet** · [Slide](https://github.com/KitionAI/kition-slide) · [PDF](https://github.com/KitionAI/kition-pdf) · [HTML](https://github.com/KitionAI/kition-html) |
| Design | [Photo](https://github.com/KitionAI/kition-photo) · [Vector](https://github.com/KitionAI/kition-vector) · [Layout](https://github.com/KitionAI/kition-layout) · [Design](https://github.com/KitionAI/kition-design) |
| Media | [Film](https://github.com/KitionAI/kition-film) · [Motion](https://github.com/KitionAI/kition-motion) |
| Engineering | [CAD](https://github.com/KitionAI/kition-cad) · [Scene](https://github.com/KitionAI/kition-scene) |
<!-- kition-family:end -->

## License

Apache-2.0 ([LICENSE](LICENSE)). Third-party licenses and notices are listed in [NOTICE](NOTICE)
and [docs/attribution.md](docs/attribution.md).

Portions of this kit are derived from a project dual-licensed under MIT or Apache-2.0, used here
under the MIT License and credited in [NOTICE](NOTICE).
