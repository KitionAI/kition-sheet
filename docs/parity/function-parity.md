# Function parity: worksheet functions and formulas

Excel's worksheet functions, category by category, against Kition Sheet's function library. Part of
[target-app-parity.md](target-app-parity.md); gaps feed [gaps.md](../gaps.md).

## How this is measured

- **Excel's list (523):** Microsoft's "Excel functions (alphabetical)" support page, fetched and
  parsed (506 rows with their category and the Excel version that introduced
  them), plus 14 text functions the page lists under combined entries (FIND/FINDB, LEFT/LEFTB,
  LEN/LENB, MID/MIDB, REPLACE/REPLACEB, RIGHT/RIGHTB, SEARCH/SEARCHB), BETA.INV, and COPILOT and
  PY (Microsoft 365 functions not on that page when fetched).
- **Ours (504):** every function spec in `crates/engine/functions/src/*.rs` (`f!("NAME", …)`) plus the
  evaluator's special forms in `crates/engine/calc/src/eval.rs` (`SPECIAL_FUNCTIONS`: IF, IFS, CHOOSE,
  OFFSET, INDIRECT, INDEX, SUBTOTAL, AGGREGATE, TEXT, LET, LAMBDA, MAP, REDUCE, SCAN, BYROW, BYCOL,
  MAKEARRAY…), excluding the test-only `ADD2`. Every one is an Excel name.
- **Working** excludes stubs that return an error by design: the 7 CUBE functions (`#N/A`, no
  cube connections) and WEBSERVICE and FILTERXML (`#VALUE!`). Excel for Mac also lacks
  WEBSERVICE and FILTERXML; Excel for Windows has them.
- The measurement is **presence**. Depth (edge cases matching Excel) is estimated below.

## Coverage

**Measured: 504 / 523 by name (96.4%); 495 / 523 working (94.6%).**

| Category | Excel | Ours | Working | % working | Missing |
|---|---|---|---|---|---|
| Statistical | 111 | 107 | 107 | 96% | FORECAST.ETS, FORECAST.ETS.CONFINT, FORECAST.ETS.SEASONALITY, FORECAST.ETS.STAT |
| Math and trigonometry | 80 | 80 | 80 | 100% | — |
| Financial | 55 | 51 | 51 | 93% | ODDFPRICE, ODDFYIELD, ODDLPRICE, ODDLYIELD |
| Engineering | 54 | 54 | 54 | 100% | — |
| Text | 50 | 48 | 48 | 96% | DETECTLANGUAGE, TRANSLATE |
| Lookup and reference | 40 | 37 | 37 | 93% | GETPIVOTDATA, IMAGE, RTD |
| Compatibility | 40 | 40 | 40 | 100% | — |
| Date and time | 25 | 25 | 25 | 100% | — |
| Information | 22 | 21 | 21 | 95% | STOCKHISTORY |
| Logical | 19 | 19 | 19 | 100% | — |
| Database | 12 | 12 | 12 | 100% | — |
| Cube | 7 | 7 | 0 | 0% | (all 7 are `#N/A` stubs) |
| Web | 3 | 3 | 1 | 33% | (WEBSERVICE, FILTERXML are stubs; ENCODEURL works) |
| Add-in and Automation | 3 | 0 | 0 | 0% | CALL, EUROCONVERT, REGISTER.ID |
| AI and Python | 2 | 0 | 0 | 0% | COPILOT, PY |
| **Total** | **523** | **504** | **495** | **94.6%** | 19 missing, 9 stubs |

By the Excel version that introduced them (working / total): before 2010 343 / 360, 2010
56 / 56, 2013 49 / 51, 2016 1 / 5, 2019 6 / 6, 2021 11 / 11, 2024 22 / 23, Microsoft 365 7 / 11.
Dynamic-array and LAMBDA-era functions (FILTER, SORT, UNIQUE, XLOOKUP, VSTACK, TAKE, GROUPBY,
PIVOTBY, REGEXTEST…) are all present.

### Scope of what's missing

| Function(s) | In scope? | Note |
|---|---|---|
| FORECAST.ETS family (4) | yes | AAA exponential smoothing with seasonality detection; needed for Forecast Sheet too |
| ODDFPRICE, ODDFYIELD, ODDLPRICE, ODDLYIELD | yes | Odd first/last period bond maths |
| GETPIVOTDATA | yes | Needs the pivot engine's result cache; also the "Generate GetPivotData" option |
| The `.:` `:.` `.:.` operators | yes | TRIMRANGE written as an operator; TRIMRANGE itself is there |
| IMAGE | yes | Pictures in cells (see [cell-pictures.md](../features/cell-pictures.md)); fetching URLs needs a privacy decision |
| EUROCONVERT | yes | Fixed conversion table |
| CUBE* (7), WEBSERVICE, FILTERXML | partly | FILTERXML can work offline; CUBE needs an OLAP/data-model source |
| TRANSLATE, DETECTLANGUAGE, STOCKHISTORY, COPILOT, PY | no (cloud) | Microsoft cloud services; open equivalents only by maintainer decision |
| CALL, REGISTER.ID, RTD | no | Native DLL/COM calls; not portable or safe |

## Formula language

| Feature | Status |
|---|---|
| A1 and R1C1 references, absolute/relative/mixed, F4 cycling | done |
| 3-D references (`Sheet1:Sheet3!A1`) | done |
| Structured references (`Table1[Col]`, `[#Totals]`, `@`) | done |
| Defined names (workbook and sheet scope), Create from Selection | done |
| Dynamic arrays, spill, `#SPILL!`, spill operator `A1#` | done |
| Implicit intersection `@`, legacy CSE array formulas | done; a legacy array formula fills its range on recalculation, and an ordinary formula of an `.xlsx` or `.xls` file is read with `@` where it takes one cell of a range, and saved as an ordinary formula again |
| LET, LAMBDA with optional parameters (`[y]`), named LAMBDAs, ISOMITTED, MAP/REDUCE/SCAN/BYROW/BYCOL/MAKEARRAY | done |
| Functions named without brackets (`BYROW(A1:C3,SUM)`), several of them in GROUPBY and PIVOTBY (`HSTACK(SUM,AVERAGE)`) | done |
| Iterative calculation for circular references | done: with the setting on, a circular reference is evaluated again from the previous round's values up to the maximum iterations or until no value moves more than the maximum change (saved in `calcPr`); with it off, the cells show 0 as in WPS and Excel and Error Checking lists them; a formula that only reads them is calculated with 0 |
| 15-significant-digit semantics | done: comparisons at 15 digits; `+`/`-`, SUM and AVERAGE give exactly 0 for binary noise (`0.1+0.2-0.3`); INT, MOD, TRUNC, ROUNDUP… round their argument to 15 digits first (`INT(4.35*100)` is 435); typed numbers keep 15 digits; `&` writes numbers as WPS does |
| External workbook references (`[Book.xlsx]Sheet1!A1`) | parsed; links dropped on open, no update |
| Localized function names and `;` separators | **missing**; en-US only |
| Error values | the seven classic errors plus `#SPILL!`, `#CALC!`, `#GETTING_DATA` done; `#FIELD!`, `#BLOCKED!`, `#CONNECT!`, `#BUSY!`, `#UNKNOWN!`, `#PYTHON!` missing (minor: they come from data types, cloud and Python features) |

## Depth

**~92% ready.** `crates/engine/engine/tests/formula_oracle.rs` checks 994 formulas over 245
functions (aggregation, conditional sums and counts, rounding, logic, lookups, text including the
DBCS byte functions and Chinese text, dates, statistics, finance, dynamic arrays, LET/LAMBDA) and the
coercion, precision and error rules against the kit's expected values
(`tests/data/formula_oracle.tsv`). All of them match. Rows whose expected value is Microsoft's
documented result are marked `# doc`; results that depend on the Chinese locale (`2026年11月10日` as
a date, `aaaa`, `[DBNum1]`) carry the zh-CN result; RATE/IRR allow 1e-12.

Chosen results, each a row of the data: an empty FILTER is `#CALC!`; a zero-interest RATE is 0;
EDATE/EOMONTH land on the fictitious 29 February 1900 of the 1900 date system; DATEDIF with the
start after the end counts backwards (Excel `#NUM!`); an odd root of a negative number is real
(`(-8)^(1/3)` is -2); a negative number formatted to all zeros shows no minus sign.

Beyond those rows:

- **Every function, argument by argument.** `crates/engine/calc/tests/function_tables.rs` checks
  15,853 formulas over all 504 functions (`tests/data/functions/`, one file per category): ordinary
  use, each optional argument left out, a blank cell, text, TRUE, an error and a number out of bounds in
  the place of an argument, and ranges with blanks and text among the numbers. A function that has no
  formula that answers and one that gives an error, or an argument that is the same in every formula
  (the first two, where it takes any number of them), fails the test, so a new function brings its rows
  with it.
- **The language around them.** 4,763 formulas (`tests/data/language/`): operators, text read as
  numbers, dates and times, the order of values, precision, errors, references, arrays, blanks.
- **Ordinary formulas of files.** 1,286 formulas (`crates/engine/engine/tests/ordinary_formulas.rs`):
  the cell each takes, and the same ordinary formula in the saved file.
- **Recalculation.** 100 made-up workbooks with 200 edits each (`random_edits.rs`): after every edit
  the cells hold what a full calculation gives, and undo and redo bring every state back.
- **References.** Where every kind of reference goes when rows, columns and cells are inserted, deleted,
  moved, copied and filled (`references_follow_cells.rs`).
- **Files.** The formulas of the tables, saved as `.xlsx` and `.ksheet` and opened again
  (`formulas_through_files.rs`).
- **Formulas people copy from one another.** Income tax, identity numbers, sums over several
  conditions, lookups on another sheet (`common_formulas.rs`).

The expected results were worked out apart from Kition Sheet; none is an answer of its own.
