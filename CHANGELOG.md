# Changelog

## Unreleased

- A pivot table is made and changed by hand. Insert › Pivot table asks for its data and its place, and a panel beside the grid
  lists its fields: drag them into the filters, columns, rows and values, tick them, or move them with their menus, which also
  sort, filter, group dates and set how a value is worked out. Two ribbon tabs come with the table, for its data and for its
  layout and style. Each change is one step to undo, and a table that would grow over cells in use asks first.
- A field taken out of a pivot table leaves every value made of it, not only the first, and no value of another field.
- A pivot table whose data is lost takes other data with Change Data Source, which was refused. Its filter keeps together
  items whose accented or other non-Latin letters differ only in case, where records were missing from the totals; it ends
  when dates are grouped otherwise, where the table came out empty; and it goes along with a field moved to the report
  filters. A value's heading may end with a space. A table that gets smaller keeps the active cell in it.
- A change to a pivot table of 100,000 records takes about a quarter less time, and reading its fields a third of what it did.
- Text to Columns opens with the keyboard on its separator, as it was meant to.
- While the workbook is protected, sheets are not renamed, hidden or shown, and a scenario summary adds no sheet: only
  inserting, deleting and moving sheets was refused.
- `style.add` answers the new style's `id`, which `style.apply` takes as its name.
- The text of an ellipse, an arrow, a callout and the other ready-made shapes is set in the area the shape has for it, on
  the sheet, in print and in PDF, mirrored and turned with the shape. A label wider than that area is centred over it.
- Text in shapes starts no line with a closing mark and ends none with an opening one, and a word with another look in its
  middle stays whole. In wrapped cells a dash (——) and a wave (～) stay with the character before them as well.
- Chinese text in a smart graphic goes on on the next line where its part is full.
- A protected sheet says what it refuses, and how to go on: a line dragged between two headings, the first key in a locked
  cell and Delete each show a notice, where nothing was said and the dragged line stayed on the sheet. The menus grey what
  the protection refuses.
- A ribbon button whose command needs a value asks for it in a window with the selection filled in, in place of failing: New
  Note, Sparklines, Goal Seek, Data Table, Use in Formula, Define Name and Align. Column Width and Row Height ask for the size
  alone, with the present one in it. Bring Forward, Send Backward, Rotate, Align and Group are grey until the objects they
  need are selected, and act on those.
- Ribbon buttons that did nothing to be seen show what they found: the function categories, Name Manager, Trace Precedents and
  Dependents, Recommended Pivot Tables, Circle Invalid Data, Custom Views, Selection Pane, Workbook Statistics and Check
  Accessibility. Watch Window, Remove Arrows, Thesaurus, Queries & Connections and the View tab's Hide and Unhide, which have
  nothing behind them in the editor, are off the ribbon; an agent still runs their commands.
- The reason a formula is refused for names what was typed as it was typed, and is said in Chinese in a Chinese editor, as
  are the refusals of pivot tables, tables and line sizes.
- A picture and a group are brought forward and sent backward, by a button and by `drawing.arrange`. Rotate, Align and Group
  are offered only for objects they take, and `arrange.align`, `arrange.bringForward` and `arrange.sendBackward` are refused on
  a protected sheet, as `drawing.transform` is. `arrange.selectionPane` lists a group before its shapes; the Selection Pane
  selects the group, and a key pressed for an object that another editor deleted no longer clears the cell under it.
- Define Name takes the selected cells as `$B$1:$B$2`, which mean the same cells in every program, and does not replace a name
  that is there: Name Manager changes it. A name of another sheet goes into a formula with its sheet, and `edit.goTo` goes to
  `Sheet!Name`.
- The formula bar for a locked cell takes no typing and says why once; the text used to stay in it until Enter dropped it.
- `formula.tracePrecedents` and `formula.traceDependents` follow names, tables, INDIRECT and OFFSET. `data.circleInvalid` counts
  the cells it did not check (`unchecked`). `workbook.statistics` leaves cells that hold only a format out of the workbook's
  count, as it does for the sheet, and `accessibility.check` names a sheet only for its usual name, not for `Sheet metal`. Row
  Height shows the row's own height past the first thousand sized rows. New Note on a cell with a note keeps its writer.
- Advanced Filter and Consolidate ask for their ranges, and Picture lets a file be chosen; each used to fail or show the names
  an agent uses. Link, Go To Special and Series ask in the editor's language for what a person decides, and the themes are
  named in it.
- Scenario Manager, Manage Rules and Error Checking show a list to work on, where nothing was shown: a scenario is made,
  shown and deleted, a rule moved and deleted, an error gone to. Next Comment, Previous Comment and Show All Notes say when
  there is none. `formula.errorChecking` counts the errors it leaves out of a very long list (`unlisted`).
- Show Detail and Hide Detail are grey on a sheet without a group, and Ink to Shape on one without ink. What these, Flash Fill
  and Advanced Filter refuse is said in the editor's language, with what to do next.
- Spelling, Background, Normal, Page Layout, Page Break Preview, New Window, Switch Windows and Arrange All are off the
  ribbon, the menus and the command palette: the editor has no word list and draws none of the others, and a new window left
  the workbook for a copy. An agent still runs their commands.
- Manage Rules and `conditionalFormat.manageRules` list the rules as they take effect, also for a file that has them in
  another order: deleting a rule there could turn cells another colour. In the window, a rule stays the one chosen when
  another is added meanwhile.
- Delete and the arrow keys are for every selected object, in one undo step; they took the first alone, and the next Delete
  cleared the cell under them. Nothing typed at an object that someone else deleted goes to a cell, and a notice says so;
  once a cell is used, by typing, a paste, Go To or a right click, the keys are for the cells again. When someone else deletes
  one of several selected objects, the others stay selected.
- A series of dates that would leave the dates there are is refused with a reason; by weekday it never ended, and by year it
  went from 1900 to 3799. A step below 1 by weekday, month or year, which put the same date in every cell, is refused too.
  Series on a whole column or row goes to its stop value, and asks for one.
- `formula.tracePrecedents` and `formula.traceDependents` follow names called as functions (a LAMBDA) and the cells an array
  fills (`D1#`).
- The window for a new scenario's values has the keyboard, Go To Special looks in each selected area and not between them,
  and the editor no longer reads all of a selected picture at every step (40 ms or more with one of 10 MB).
- Text at the bottom of its cell, where a cell's text is unless it says otherwise, stands on the cell's edge by its
  font's own descent. It stood too high, most of all in the low rows of a new workbook. A cell with Wrap Text that shows
  one line is level with its neighbours, and an exported PDF places text as the sheet shows it.
- A picture over the cells and a picture in a cell are drawn in the grid and in the agent's preview. They were only printed:
  Insert Picture seemed to do nothing. One that cannot be drawn is a frame with its description. A picture has no handle to
  turn it, which was refused.
- Fill Up and Fill Left with one row or column selected take the one beside it, as Fill Down and Fill Right do. At the edge of
  the sheet they say that there is nothing to take from, and a whole row under or over the list is filled from it.
- A chart of several series becomes a pie or a doughnut of the one chosen: the editor asks which, and an agent names it. It was
  refused.
- Orientation, Size, Margins, Scale to Fit, Page Setup, Print Area, Print Titles, Breaks and Header & Footer open a window
  with what the sheet has now. They changed the sheet without a word, or nothing at all.
- Select Data, Change Colors and Move Chart ask for the cells, the colours and the place.
- Text to Columns, Get Data, From Text/CSV and Calculation Options ask for what they need.
- Remove Duplicates, Clear, Reapply, Refresh All, Ungroup, Create from Selection, Convert to Comments, Show/Hide Note and the
  two Print boxes say what they did or found.
- Sheet Right-to-Left is off the ribbon, the menus and the command palette: the grid runs from left to right whatever the
  sheet says. A file's setting is kept, and an agent still has `view.rightToLeft`.
- Every function has its description in Chinese in a Chinese editor, and a search in Insert Function lists the function of that
  name first.
- File › Properties, and Undo pressed once more than there are steps, are in the editor's language.
- An edit beside large pictures takes no more memory than one without them: each step to undo held a copy of every picture
  over the sheet's cells and in its smart graphics, and of all the parts kept of the file.
- One series of a doughnut given to `drawing.chart` without another type is refused again: it took the other rings away.
- Clear and Reapply work on every filter of the sheet, wherever the cell is, and say so only when no row changed. Clear also
  shows the rows that an Advanced Filter in place hid. `data.clearFilter` and `data.reapply` answer how many rows show again
  and how many no longer do (`shown`, `hidden`).
- A picture that is moved and sized with its cells is not drawn where its rows or columns are hidden, and is smaller by the
  hidden ones under it, on paper too: in a filtered list of products, the pictures of the rows left out lay over the others.
- Text to Columns asks before it writes over cells that hold something, and splits one column at a time.
  `data.textToColumns` answers how many it wrote over (`replaced`); with `overwrite: false` it does nothing when there are
  any, and answers `wouldReplace`.
- An imported CSV file keeps what it says: dates, times, percentages and money have their number formats, a field with leading
  zeros or more than 15 digits stays text, and so does one that only might be a date, like `1-2`. Its encoding is found out,
  as it is for an opened file.
- Select Data shows the cells a chart plots, and changes nothing when they stay the same. Other cells keep the direction, a
  scatter chart's X values, and the name, look, type, axis and trendline of each series. `file.inspect` tells them for each
  chart (`source`, `byRows`).
- Page Setup, Scale to Fit, Header & Footer, Row Height and Column Width change what was changed in them and nothing else: OK
  set margins shown in rounded centimetres to other widths, and a row that fits its text to a fixed height. A sheet can be
  fitted to 32767 pages. Asking for the page's settings is no longer a step to undo.
- No key reaches the grid while a window is open: Escape closes it and the chart stays selected, and Delete does not clear the
  cell behind it. Right after the window opened, or after a click beside its fields, the grid had them too.
- What leaves everything as it was is no step to undo: OK in Format Axis, Format Series, Move Chart, Resize Table, Data
  Validation and Calculation Options with nothing changed, `drawing.chart` and its like with what is there, Clear Comments on
  cells without one.
- Protect Sheet, Unprotect Sheet, Protect Workbook and Delete Comment say what they did, or that there was nothing to do. The
  Export window names its settings in the editor's language, and no longer asks for an id of a sheet.
- A sheet with many large photographs no longer decodes them all again at every step of the zoom.

## 0.2.2027010117

- A combination chart is the same chart on screen, when it is read, in a saved `.xlsx` and opened again: every series keeps
  its type, its grouping, its order and its axes, and the chart its own type. Scatter series on axes of their own stand at
  their X values; one with a colour and a marker has one marker in the file; stacked columns do not take the overlap that
  clustered ones had.
- `drawing.chart {kind}` changes the series that follow the chart; a series given a kind of its own keeps it. When every
  series has one, the call says so and changes nothing. Bars lie across the chart, so a line beside them goes on the
  secondary axis, and a combination that cannot be one chart is refused with what to change.
- An icon is described, moved, formatted and deleted by the id `icon.insert` answers, as a shape is. Words given with
  `drawing.text`, or typed on it, are written on it. Bold, a font or a colour while a shape's text is typed keeps what was
  typed.
- `data.dataTable` without a formula where its formulas belong is refused and says which cells they go in. One with some of
  them names the others (`withoutFormula`) and leaves their lines as they are.
- An agent's `edit.find` with `all` answers a count of 0 and an empty list when nothing matches.
- `data.group`, `data.ungroup`, `data.hideDetail` and `data.showDetail` refuse `rows` and `cols` together, which took the
  rows alone.
- `view.gridlineColor` answers the colour an `.xlsx` file keeps (`xlsxColor`) when it is not the colour given.
- A fraction given as a preset shape's guide value (`adjust: {"adj": 0.2}`) is refused with the value to write (`20000`). It
  was answered as done and saved as 0.
- A new workbook has no size: the tool that makes one no longer lists `size`, and refuses it.
- The descriptions of `table.*` and `pivot.*` name a table, a pivot table and a style of the workbook by its id, and that of
  `view.freezePanes` says what `top` is and what the command does without `cell`, which answers `top` too.
- Deleting rows, clearing cells, and formatting a range of cells or painting it with the Format Painter, leave the rows that a
  filter hid as they are, also when a value under the filter has changed since it was applied.
- A table made of cells without a header moves all that is under them down with its cells, as `cell.insert` does: merged
  areas, comments, links, rules, another table, and what formulas read. Where that would take a merged area or a table
  apart, or push something off the sheet, no table is made and the answer says why.
- Lines and areas stacked to 100% in an `.xlsx` file are drawn so and saved so, alone and in a combination; they became
  stacked ones. `chart.insert` and `chart.changeType` take `stacked100` for a line and an area chart too, and `drawing.chart`
  takes `percentStacked`, for one line of a combination as well.
- Whole rows or columns that are cut and pasted take the comments and links past their last value along. They stayed behind.
- On a protected sheet `row.setHeight`, `row.autofitHeight`, `row.hide` and `row.show` are refused unless the protection has
  `formatRows`, and `column.setWidth`, `column.autofitWidth`, `column.setDefaultWidth`, `column.hide` and `column.show` unless
  it has `formatColumns`.

## 0.2.2027010100

- SUBTOTAL excludes filtered rows with every function number. Codes 1 to 11 still count rows hidden by hand.
- Showing the lines of a group leaves those of height or width 0 hidden, and SUBTOTAL 101 to 111 leaves such rows out.
- A filter by how a text begins, ends or what it contains is the same filter in a saved `.xlsx`.
- A filter for blanks shows the rows of formulas that give an empty text, and its list counts them as blanks.
- An ordinary formula of an Excel workbook that reads a range where one value is wanted, such as `=$A$1:$A$3*2` or
  `=IF(A:A>1,…)`, takes the cell of its own row or column, now also after an edit. It is shown with `@` before the range
  and saved as the ordinary formula it was.
- The cells of a circular reference show 0, and a formula that only reads them is calculated with that 0. Error Checking
  and the workbook check list the cells of the circle alone.
- A formula with a list of constants where cells are wanted, as in `=COUNTIF({1,2},1)` or `=RANK(1,{1,2})`, is not taken
  when it is entered, and the message says so.
- `=Sheet1!A1:Sheet1!B2` is a range, and a sheet whose name begins with a digit needs no quotes: `=1月!A1`.
- Full-width digits and signs (`１２％`) are read as numbers, and a time may be written `0:90` or, with minutes, seconds and
  tenths, `12:30.5`.
- An argument left out between its commas counts as 0, as in `=AVERAGE(1,,3)` or `=NPV(8%,,2000,3000)`.
- Text is sorted and compared by its letters before its hyphens and apostrophes.
- Results of depreciation, bond, database and lookup functions with unusual arguments follow their documentation: one left
  out, blank, text, TRUE, or at the end of what it may be.
- GROUPBY and PIVOTBY give subtotals (`total_depth` 2 and more), sort groups within groups and by a column of values,
  and refuse an argument past its end. A function of two parameters gives shares, as in
  `=GROUPBY(A2:A9,B2:B9,LAMBDA(x,y,SUM(x)/SUM(y)))`; `relative_to` of PIVOTBY says of what: a column, a row or everything.
- XLOOKUP and XMATCH with a blank to look for, or none, find the first blank cell.
- `=INDIRECT("C8",FALSE)` is column 8 and `=INDIRECT("R3",FALSE)` row 3: with FALSE a text is read in R1C1 style alone.
- `=ISFORMULA(A1:A10)` answers for each cell, so `=SUMPRODUCT(--ISFORMULA(A1:A10))` counts the formulas of a range.
- `=A:A*2`, `=SORT(A:A)` and other formulas over a whole column follow an array in it that gets shorter.
- Merging cells under an array shows `#SPILL!` at once, and taking the merge apart lays the array out again.
- REGEXTEST, REGEXEXTRACT, REGEXREPLACE, ENCODEURL, NETWORKDAYS.INTL and WORKDAY.INTL are saved to `.xlsx` under the names
  Excel knows them by.
- New functions: PERCENTOF gives the share of a part in the whole, also in GROUPBY and PIVOTBY; TRIMRANGE takes the blank
  rows and columns off the edges of a range; BAHTTEXT writes an amount in Thai words.
- GROUPBY and PIVOTBY take several functions, side by side or below one another, as in
  `=GROUPBY(A2:A9,B2:B9,HSTACK(SUM,AVERAGE))`, and show their names. A function named without its brackets can also be handed
  on by LET, IF and CHOOSE, as in `=LET(f,SUM,BYROW(A1:C3,f))`.
- A parameter of LAMBDA in square brackets may be left out: `=LAMBDA(x,[y],IF(ISOMITTED(y),x,x*y))(5)`. It is kept in a
  saved `.xlsx` file.
- A formula that works with a whole column as an array counts the blank rows below the data too, as in
  `=SUM(IF(A:A="",1,0))`, `=TAKE(A:A,-3)` or `=XMATCH(TRUE,A:A="",0,-1)`.
- Every function takes a whole column to its end, as in `=SLOPE(B:B,ROW(B:B))`, `=FREQUENCY(A:A*1,D1:D3)` or
  `=TEXTJOIN(",",FALSE,A:A)`. Sizes are compared whole: `=SUMIFS(C1:C10,A:A,"x")` is `#VALUE!`, and `=LOOKUP(2,A:C)`
  searches column A however many rows are in use.
- SERIESSUM passes over blank cells among its coefficients.
- Many values looked up in one formula, as MATCH does to count distinct values in
  `=SUM(--(FREQUENCY(MATCH(B1:B20000,B1:B20000,0),ROW(B1:B20000))>0))`, take a fraction of the time.
- A lookup that finds a blank cell gives a blank to what reads it: `=VLOOKUP(A2,F:G,2,FALSE)&""` is empty, and
  `=IF(XLOOKUP(A2,F:F,G:G)="","none","some")` is `none`. XLOOKUP gives a reference with any list to look in, as in
  `=SUM(XLOOKUP(2,{1;2;3},B1:B3):B3)`.
- A blank cell that IF, IFS, SWITCH, CHOOSE, IFERROR or IFNA picks for an array is 0 and counts, as in
  `=AVERAGE(IF(A1:A9="x",B1:B9))`.
- Inserting or deleting cells moves, grows or shrinks merged cells and the header of a table whole. Where only a part of
  them would move, the change is refused and the message names the area. The columns of a table come and go with the cells
  that are inserted or deleted across its whole height.
- Where arrays and a circular reference meet, the results are the same in whatever order the formulas were typed.
- Many arrays side by side are laid out in a fraction of the time, and an edit beside a circular reference no longer
  calculates all of them again.
- Undo and redo bring back what was typed into an inserted row or column, also after other rows or columns were deleted.

- UNIQUE, GROUPBY and PIVOTBY keep distinct rows separate even when a text field contains CHAR(1).
  A value in one group could otherwise be counted in another (#47).

- A paste that skips blanks, or gives formats alone, and brings merged cells that do not overlap each other is refused where
  they would newly hide a value or a formula that the paste leaves in its cell. The message names the merged cells and that
  cell, and asks for another destination.
- Where a protected sheet does not let columns be formatted, pasting column widths alone is refused and nothing changes, and
  a table pasted from the system clipboard leaves the column widths as they are. A column that takes a pasted width keeps
  its own format.
- With automatic calculation, `SUBTOTAL` with 101 to 111 has its result at once when `data.ungroup`, `row.setHeight` or
  `row.autofitHeight` hides or shows rows. A row of height 0 that is still marked as hidden when its group is taken away
  stays so.
- Advanced Filter no longer copies a partial result when the header and matching rows do not fit
  at the destination. (#56)
- By `drawing.transform`, an agent can move a picture, or a shape on a sheet with connectors, while another person resizes
  a row below, or a column to the right of, all that the drawings there reach before and after the move. This holds where
  the cells of the sheet go as far as the drawings, the workbook has up to 100,000 cells, and the rows, columns and
  everything else that the call checks are no more than 100,000 together.
- Page Layout's Themes, Colors and Fonts ask for a choice before applying anything. Cancelling
  keeps the workbook's theme. (#44)
- Consolidate refuses a list containing a source that is not a range string, instead of silently
  omitting that source and writing a partial total. (#57)
- On a protected sheet a locked cell that keeps its contents stays locked, and its formula hidden, when something is
  pasted, filled, moved or painted over it and when its formats are cleared. Moving or copying cells is refused where a row
  or a column would lose the format of its own that locks its blank cells. `edit.autoFill` with `mode: "formats"` onto a
  locked cell is refused where the protection does not let cells be formatted.
- `edit.autoFill` enters nothing outside its `target`. It is refused where merged cells that begin beside the target, in the
  columns or the rows that the source fills along, would hide what it enters, and, with `mode: "values"`, for a formula that
  is hidden on a protected sheet.
- Within a workbook, cut cells are moved, and `link: true` writes links to cells that were cut or copied, only while the
  sheet they came from is there under the same name and in the same place. Otherwise the paste is refused, nothing changes,
  and the message asks to cut or copy the cells again.
- Text to Columns keeps the inch mark in a name such as 12" monitor and the apostrophe in O'Brien.
  A quoted empty field stays in its column when consecutive delimiters are treated as one (#54).
- Within a workbook, cut cells are moved only while they hold what was cut. When a value, a formula, a link, a note or
  merged cells in one of them changed since, or a picture came to one, the paste is refused, nothing changes, and the
  message asks to cut them again. Of whole rows and columns that were cut every cell counts. Other results of formulas and
  other formats are no such change. A cut picture that another one or nothing took the place of moves as its cell is by
  then; with blanks skipped, an `operation` or `transpose` that counts as a change too. With `link: true` nothing is
  moved, and the links are written whatever changed.
- In the editor a cut ends as soon as the person changes anything in the workbook, in the cut cells or elsewhere: contents,
  formats, notes, drawings, groups, or rows, columns or cells inserted or deleted. The dashed frame goes, Paste Special is
  off, and a paste then moves nothing. The cut stays with a new sheet, with other column widths and row heights, with
  columns, rows or sheets hidden or shown, and with another zoom. It stays with an undo or a redo, and with what an agent
  or another person changes, while the cut cells are as they were. Beginning a date or a function in a cell ends a cut or a
  copy, as typing does.
- Moving cut cells within a workbook is refused, naming the cell, when what it holds would go nowhere: a value that the
  `operation` can't combine with the text or the picture that is there, or a formula that can't be read, which a file can
  bring. A text that is moved keeps the formats of its parts.
- Replace All keeps the text around each match when changing case alters character widths.
  Replacing x in İXẞ without Match Case now changes X and keeps both neighbouring letters (#52).
- Where a protected sheet does not let cells be formatted, a locked text keeps the formats of its parts when the same text
  is entered plain. Moving another text that reads the same to its place is refused if that would change them.
- A whole row or column brings its merged cells with `what: "all"`, unless it is transposed. With blanks skipped, with an
  `operation` or as a link, the paste is refused where one of them would hide a value that the paste leaves in its cell,
  or one of the results that a formula lays out over several cells. The message names the merged cells and that cell.
- SEARCH and SEARCHB return positions in the original text when lowercasing expands a letter such as İ.
  A question mark in a search or criterion still matches exactly one character (#49).

## 0.2.2026123020

- Emoji and signs such as ➤ and ⚙ are drawn in a PDF as in the grid, where they were question marks. A character no font
  has is an empty box there too, and stays itself in the PDF's text.
- Arabic, Persian, Urdu and Hebrew are drawn from right to left, the letters of Arabic words joined, in the grid and in a PDF.
- Thai and Hindi are drawn, in the grid and in a PDF, where they were empty boxes: Thai tone marks above the vowels they
  stand on, and Hindi's vowel I left of its letter. The letters of a Hindi group are still drawn apart.
- Signs that were empty boxes, such as ✦, ✗, ➊, ⩽ and 𝑥, are drawn, in the grid and in a PDF. Signs that were drawn keep their
  look, and the fonts for the others are fetched only by a workbook that has one.
- Numbers in signs that Chinese workbooks have (Ⅱ, ⅱ, ⑵, ⒉, ⑯) are drawn, in the grid and in a PDF.
- An Excel workbook that opens only with a password opens here with it, and stays under that password over edits, saves and
  a file another program saved. The editor asks for the password and tells a wrong one from a damaged file.
- Radicals of Chinese characters (such as U+2F08), which text copied out of a PDF often holds for the characters that look the
  same, are drawn with those characters in the grid and in PDFs.

## 0.2.2026123007

- In General cells, `range.setValues` keeps text codes such as `0012`, `1E3` and digit strings longer than 15 digits as text.
  Send quantities as numbers.
- Moving, copying or pasting cells stops before a merged destination can hide a value or formula. A refused move leaves the source intact.
- The suggested fix for a hidden value or overlapping merged cells names the affected sheet, so a heading at the same address on another sheet stays merged.
- Total Row leaves occupied cells alone and asks for an empty row below the table before writing totals.
- A workbook can be read as soon as its editor is there. Its text is drawn with the fonts of the system, as wide
  as it will be, until the kit's own fonts are downloaded. It stayed blank for up to three seconds.
- `data.sort` says what it did. A key names a column by its letter (`{"column": "B"}`), or a row by its number when columns
  are sorted; a key with no value in the rows to sort, and a sort of empty cells, are refused, naming them. Cells that are
  in the order asked for stay as they are: the answer has `changed: false`, and there is no step to undo. Shapes, charts and
  pictures go with the row or the column they are on, and keep their size; so do the formats of cells without a value.
- Sorting keeps an array formula together with its cells and refuses a sort that would split or reorder them.
- `data.subtotal` checks `groupBy` and `columns` before it inserts a row: they are columns of the range by their letters, and
  the column it groups by is not totalled. It inserts all of its rows or none, and the list ends with its last row that holds
  something. A total is a formula in a column formatted as text too. A list where a total would come between a formula and
  the results it fills cells with is refused, naming the formula's cell.
- SUBTOTAL skips nested subtotals even in a table total row. Quoted text that looks like a call no longer hides a value.
- Rows and columns are not inserted where a comment, a link, a chart, a picture or a shape would leave the sheet.
- `data.hideDetail` and `data.showDetail` act on the groups that the lines named are in, and refuse lines that are in none.
- A key of `data.sort` takes no other members than its own: `desc` or `direction` is refused by name, with the way to sort
  downwards, `"order": "desc"`. `data.subtotal` with `header: false` totals the first row too, and is refused, naming the
  sheet and the cells, where there is no data to total.
- `drawing.insert` names what an object of its `kind` does not take: `chart` without `kind: "chart"`, and the text or the look
  of a shape on a chart or a picture. Nothing is drawn then.
- `drawing.insert` given a table, or the cells of one, names the way to make it: `range.setValues`, then `table.insert`.
- The command descriptions say where a new sheet is worked on: by the later steps of the same call, and by the next call
  with `target: {"id": "sheet:2"}`. That of `format.set` writes an alignment as the `align` that a style has.

## 0.2.2026122913

- Changes since 0.2.2026122801.

## 0.2.2026122821

- A chart draws every kind of trendline (exponential, logarithmic, polynomial and moving average too) and error bars of a
  fixed value, a standard deviation or a standard error. Error bars of 5% set by a command are drawn and saved as 5%.
- A copied row or column is pasted with all its merged areas, also those past its last value, and
  takes away the ones in its way.
- Cut cells take their merged areas with them.
- A filter list counts values and blanks all the way to the last row of the sheet.
- A sort with a range can go ahead after someone changes a link outside the cells being sorted.
- Formula results over 32,767 UTF-16 units give `#VALUE!` in the affected cells. Other cells in the same array keep their results.
- Paste Link clears the old hyperlink where it writes a formula.
- Undo and Redo keep the current sheet and selection when a command worked on another sheet.
- Deleting all columns of a filter shows the rows it excluded unless another filter still excludes them. Turning off a filter leaves rows outside it alone.
- Undo restores a deleted row or column after the file is read again without line ids. Changes to the cells below or beside it stay.
- When you drag cells over part of the same range, each note, thread and merged area moves once. A merged area replaces the ones it lands on.
- Dragged cells keep the pictures inside them. The pictures were lost.
- Copying cells or a row with Shift held reserves the merged areas they replace once there is room, and no others.
- Paste Link after a cut keeps the source cells and links to them. It refuses a destination that overlaps the cut cells.
- `shape.insert` takes a fill and an outline (`fill`, `stroke`) again. It refused every call that gave one.
- A chart title that you take off stays off after saving as `.xlsx` and opening it again. A chart of one series showed that series' name in its place.
- The number format of a chart's data labels is saved in `.xlsx`. It was left out of the file.
- A chart whose axis has a number format with text in quotes, such as `0" units"`, or whose cells are on a sheet with quotes in its name, keeps both in an `.xlsx`. They were cut at the first quote, and the chart's part of the file was not valid XML.
- A smart graphic with a block list, in a frame of another size than its stored drawing, has its boxes arranged for that frame. The stored arrangement was scaled down to fit.
- A default row height that an Excel file states without `customHeight` is written back as the file states it, also in a file made from a shared document. There a `defaultRowHeight="14"` came back as 16. A height set in Sheet is still written with `customHeight="1"`.

## 0.2.2026122801

- Smart Fill skips blank cells above the first example. It could fill a heading with data.
- A comment marker stays on its cell when rows or columns are removed from the range. It could jump to the edge of the old range.
- A comment thread stays when its row, column, cells or sheet are deleted: the panel and `comment.list` give it with what its cell was called and showed, and it is answered, resolved, moved to another cell or deleted there. It went with its cell. Of two threads started on one cell at the same time, one is on the cell and the other is kept so. An `.xlsx` has no place for such a thread, and `sheet_check` and the export say so.
- The comment that opened a thread is deleted alone while others are left in the thread. It took the whole thread.
- An agent calls the comment commands as in every kit: a thread and a comment by the `id`, a place by the `anchor`, `{label: "Sheet1!B4"}`. Its comments are its own: it changes the words of no one else's, and `comment.add` on a cell that has a thread is refused, naming the thread.
- A workbook that an undo brings back to what its file holds has nothing unsaved, whoever's step it was; after a step under another's was taken back, it counted as unsaved. So it is in a workbook edited live, and when the words are typed again and not undone. A save whose write failed is no save, and says nothing of one before it. In manual calculation, results calculated while a save is written count as unsaved.
- What a host writes for itself is no step of the person's: Undo takes back their own last step and leaves it. It was the first thing that Undo took back.
- An agent's call no longer reads the whole workbook again, and is no longer refused for what somebody else changed in cells it does not touch. The engine left out some of the values its object model declares, so the host kept no read of a workbook.
- The list of a filter button tells apart dates that show the same text, such as 12/01 of two years, and a text that reads as they do, each with its own tick, and `data.filterValues` gives such a date a `date`. One tick stood for all.
- A workbook with many merged cells keeps its row heights as fast as one with none.
- In an Excel file whose rows or columns you insert or delete, what Sheet does not show of it follows: rules of the newer form (icons, data bars), the views of other people, the ranges they may edit. These were left out once a line moved. A new rule put first is before those of the newer form too, and a moved note keeps its box.
- A rule of the newer form that reads cells of another sheet follows them too, and the name of that sheet. It read the cells that stood there after rows were inserted, and none once the sheet was renamed.
- `sheet_check` names the cells of each rule of conditional formatting that an `.xlsx` has in the newer form and Sheet does not show, and says of each by itself whether the saved file holds it, also where its cells moved.
- A copied sheet's table gets a name that a table may have: `AB_2` for `AB`, since `AB2` is a cell. A formula of the copy that named such a table read the cell.
- A command changes no other cells than those it is given. Cells of two sheets in one call, rows given as columns (`row.delete {"rows": "B:B"}`), more values than the range named has, and a table that no sheet has are refused: such a call took the sheet in view, the whole sheet or the cells beside the range. A defined name brings its sheet.
- `data.filter` with a `range` puts the filter there. It turned off the buttons of the table that was selected.
- The formula of a data validation is read for each cell of its range, as in Excel: a rule `=A2>0` on `B2:B9` checks `B3` with `A3`, and a list of the cells beside offers each row its own. All cells were checked with the formula of the first one. A rule, and a conditional format, whose first cell is deleted or loses the rule keeps its formula right for the others; it came to read another row, or `#REF!`.
- `chart.insert`, `chart.set` and `object.move` refuse a cell of another sheet in `at`; the chart went to that cell of its own sheet.
- Clearing the conditional formats of some cells leaves the rule on the others; a rule that touched them went as a whole.
- Increase Decimal, Increase Font Size, Bold and the alignments start from the first cell that they are given. An agent's call started from the selected one.
- What a call is refused for is looked at where it acts: Increase and Decrease Font Size, Merge Cells, Format as Table and Insert Link were refused for the size, the table, the ranges or the checkbox that was selected, also when the call named other cells.
- Text to Columns keeps a part that begins like a formula and is none (`=1+`) as text. It emptied the cell and what was in it.
- In manual calculation a formula keeps its result when another person inserts or deletes rows and columns above the cells it reads, or renames their sheet, and when a text in it reads `#REF!`. It was calculated again.
- A formula in manual calculation shows `#NAME?` when the name it reads is deleted, also where another sheet has a name called the same, and keeps its result when the name it says in a text (`IFERROR(INDIRECT("Rate"),A1)`) was only ever there on another sheet, or when it gives the name `indirect` to a function of its own.
- A link leads to a sheet whose name begins with a space or a tab.
- A print area of several blocks, from an Excel file, keeps all of them when rows are inserted or a sheet is renamed, and prints each on pages of its own; only the first was left, and printed. The print area of a sheet with a comma in its name is read.
- Manual page breaks, and the rows and columns that every page repeats, move with inserted and deleted rows and columns. They stayed at their numbers, before other rows.
- A print area that an Excel file gives by a formula, such as `OFFSET(A1,0,0,COUNTA(A:A),5)`, prints the cells it gives, and the formula stays in the file. One cell of it was printed, and the formula was lost once a sheet was renamed or rows were inserted.
- `page.pageSetup` answers the other blocks of a print area of several too (`otherPrintAreas`).
- In an Excel file where you change one note, the others and their boxes stay as they were, also where rows were inserted above them. They were written anew.
- In an Excel file where you change one rule of conditional formatting, the others stay as they were, with what Sheet does not show of them: the border of a data bar, a set of icons of a newer version. These were left out.
- Two rules of conditional formatting that look alike in Sheet, each with more of its own in the Excel file, stay the ones they are when you move one before the other, or delete one while another person works in the workbook. The file kept their first order, or gave one what was the other's.
- A row without a height that you gave it is as high as its content needs while the workbook is open, as it is once it is opened again: it follows the width of a column with wrapped text, cells that are merged, moved or deleted, and a formula that says a longer text, also one calculated with Calculate Now. An inserted row has the default height, unless you gave the row beside it one. The rows changed when the workbook was opened again, and with them the pages of a print.
- An error value changed to another that an Excel file has no code for either (`#CALC!` to `#SPILL!`) is saved. The file kept the old one.
- A line that you draw from a shape to an open place is one undo step. The first undo only took it off the shape.
- The eraser takes a stroke wherever it touches it as drawn; near the edge of a thick one it missed. The line under the pen is as wide and as see-through as the stroke will be.
- Charts, shapes and pictures are grabbed where they are drawn on a sheet with outline groups, and with panes frozen in a scrolled view. The pointer looked for them beside that place.
- Moving a chart, a picture or a shape leaves its size, also in the saved file: moved to the left, a chart was narrower there. Changing the size of one that starts in a hidden column leaves it in that column. A chart is 20 points wide and high at least, whichever command or drag sets it; `drawing.transform` made one 15. It answers the new frames in the order of the ids, and a group's for a group.
- `sheet_check` and the note of an export call lost only what is not in the file that is written any more. What nobody changed is saved as the file had it, so what Sheet does not read of it (a filter by icon, custom views) is for information, and is a warning once something else takes its place. The check also says what an Excel file has otherwise than the workbook: an icon saved as a rectangle, an error value without a code.
- Rows and columns that two people insert or delete at the same time both move what Sheet keeps of a file: the ranges that people may edit on a protected sheet, scenarios, ignored errors, watched cells, the sources of a consolidation, and smart graphics. Only one of the two changes moved them, so other cells than before could be open for editing.
- A `.ksheet` in manual calculation keeps the results that its formulas show until you calculate, as an `.xlsx` does. Opening it calculated every formula: a result that was out of date changed without a word, and one of a function Sheet does not know became an error.
- The preview an agent gets of a sheet (`file.render`) shows all of a text that runs on past the last used column, or before the first; it was cut there. A long text is drawn in every cell it runs over, in the editor too: more than 20 columns from its own cell it was gone once that cell was scrolled out of view.
- Text to Columns (`data.textToColumns`) puts the result on the sheet that `destination` names, and refuses one that names no cell. It split the text over itself. It also refuses a delimiter of more than one character, and `fixedWidths` are widths, as its description says: the second one was counted from the start of the text.
- A filter by date in an `.xlsx` (this month, last quarter, a month of any year, or the years, months and days ticked in the list) is read, applied, shown and cleared, in the sheet's filter and in a table's. Its rows stayed hidden without a reason, and the condition came back from the file after it was cleared. The filter list of a column of dates offers these periods, and `data.filterBy` takes them (`criterion: {kind: "timePeriod", period: "thisMonth"}`).
- A filter's condition stays with its column when columns are inserted or deleted, and goes with a deleted one. It stayed at its place and hid rows by the values of another column.
- A condition of a filter that Sheet does not read (the next ten years, dates of another calendar) stays in an Excel file on its column when columns are inserted or deleted. It was left out.
- OK in a filter's list with nothing changed leaves the condition as it is. It took a condition such as `greater than 4` away.
- A saved `.xlsx` calls a function by its own name beside a value that the formula calls so: `=LET(count,3,COUNT(A1:A3)+count)`. The file called the value, so another program found an error there. A LAMBDA that answers what it is given counts by what that is. In Spanish, `=LET(sum;-Fee;SUMA(sum;10))` is taken; it was refused.
- In a copy of a sheet, a formula that names a table by its name alone (`=ROWS(Sales)`), a rule, a name of the sheet and a pivot table's source name the copy's table, as `Sales[Cost]` did. They went on with the table of the sheet that was copied.
- Every command acts on the sheet that its cells, rows or columns name (`row.insert {"rows": "Data!2:5"}`, a sort, a filter, an outline, a freeze, a print of `Data!A1:F40`), and refuses a call that names two sheets. Some of them changed the sheet in view without a word.
- A `.ksheet` can be exported as an Excel workbook (`.xlsx`) by an agent (`sheet_export`) and from the export dialog. The answer says what an `.xlsx` does not hold of it, such as a pivot table whose source is gone, an icon, or an error value that Excel has no code for. The format was refused.
- File › Export has one way to an Excel workbook, the export dialog, for a `.ksheet` too, and the editor says what the file leaves out, in its own language. A second row in the menu wrote the same format and said nothing, and the dialog did not show what the answer said.
- An `.xlsx` keeps the letters of a table's header that have a format of their own, and the opacity of a pen's colour. The header came back in one format, the pen in the opacity of its tool.
- An Excel file written after a table became cells again, or after the source of a pivot table was deleted, opens. It still named the table or the pivot table, and Kition Sheet did not open it; it opens such a file now too.
- The one line `sheet_inspect` and the editor sum a workbook up with says what is in it: `2 sheets, 6 filled cells`, or `empty` for a new one. It was a size in pixels.
- What an app writes into a workbook through the kit's tools (a host's steps, `origin: "system"`) is taken and answered as an agent's is: `drawing.insert` answers `drawing:1`, a table `table:1:1`, a sheet `sheet:2`, in a closed workbook and in an open one. It answered the editor's own numbers, which the next step could not use. A step that lacks a value says what to give, where the editor opened a dialog. It is checked as an agent's is, so `comment.edit` with a thread's id no longer replaces the first writer's words, and its copy and paste leave the person's clipboard alone.
- A command that names a sheet acts there, whichever is in view: `drawing.insert` with `sheet` puts a chart or a picture on that sheet, made of its cells; `row.hide`, `row.show`, `row.autofitHeight` and the same for columns take `Data!3:5`; a filter named by its table's id is that table's. The sheet in view was changed. `drawing.ink` and `drawing.erase` answer ids that `drawing.describe` takes.
- A picture of a sheet (Export as Picture) shows all of a text that runs on over the empty cells past the last used column, or before the first, as the grid and the PDF do. It was cut there, and in a large picture also every 4,096 pixels, or gone from there on. A print area still cuts it.
- A picture of some cells, or of a print area, shows nothing of the cells beside them. The end of a text that ran on out of the next cell was in it.
- `format.set` with nothing to set (`{}`, or a range alone) is refused for an agent and says what to give in `style`. It answered that it was done.
- Drawing objects are placed and sized in points by every command, as their descriptions, `sheet_query` and the file have it: the frames, offsets and points of `drawing.*`, `chart.*`, pictures, icons and ink, given and answered. The commands took and answered pixels, so an object came out a quarter smaller than asked for, and a frame read and written back shrank it. A frame given back as it was read now changes nothing, and a level line in a group stays level when the group is moved.
- Ink keeps the pen's pressure at each point (`drawing.ink` and the pen), read back by `drawing.describe` and kept in a `.ksheet`; it was 0.5 everywhere. A point of a stroke or of the eraser's path that is no place on a sheet is refused by name; it was left out.
- A saved `.xlsx` keeps what nobody changed as it was. Opened and saved, it is the same file byte for byte; with one sheet changed, the other sheets, charts, tables and pictures are the file's own, and in that sheet everything but the change is as it was, with what Sheet does not read. Every part was written anew, and what Sheet does not read of a sheet, a chart or the cell formats was lost.
- `sheet_inspect` answers the whole workbook in one call, in the forms the commands take: in `content`, the values of the sheet it opens on (a date as `"2027-04-18"`), its `formulas` (one filled over cells once), the cells' formats (each listed once in `formats`, as the `style` of `format.set`), merged areas, validation rules, tables, pivots and drawings, and the other sheets in `otherSheets`. A protected sheet lists the cells that take a value (`unlocked`). What one answer of 42,000 bytes has no room for is said, with the range to ask for: rows, columns, long texts (`lengths`) and sheets. It answered up to 40 rows of the values of one sheet, dates as numbers.
- A saved workbook opens again after a column was inserted in a sheet whose columns all have a width or a format, and after a sheet with a pivot table was copied. Kition said that the file was damaged; it opens such a file now, also one saved before.
- A saved workbook with 200,000 cells opens again. Kition said that the file was damaged, for the size of the part that holds the ids of its cells; it opens such a file now, also one saved before.
- In `LET(sum, LAMBDA(x, x*2), sum(3))` the name that the formula gives is called, and not the function of that name. The answer was 3.
- A formula with names of its own (`LET`, `LAMBDA`) that comes from a file shows them as they were typed: `n`, which was `_xlpm.n`. When its row moved, a save put that prefix before them once more.
- Renaming a table leaves the names that a formula gives to values of its own (`LET`, `LAMBDA`), and is refused where the new name would be one of these. Such a value called as the table was got the new name, and the formula could give another result.
- A workbook with a format set on every column is read and changed as fast as any other. One read of such a workbook took ten seconds, one changed cell over twenty.
- A workbook that names no default row height or column width is saved without one. One was written, so other programs showed its rows at another height.
- A row keeps its height in whole points when the workbook is saved. A row of 25, 28, 31, 59 or 92 points lost one, on rows nobody changed.
- Cells filled with the system's background colour stay white when the workbook is saved. They were written in the text colour, so other programs showed them black.
- `edit.autoFill` refuses a `source` or `target` it does not read and says how to write it. A wrong `source` filled from the selected cells.
- `drawing.text` with new words alone keeps a paragraph's list level. It went back to the first one.
- Enter in the Name Box gives the keyboard back to the grid also when the box names the selected cell.
- An agent is told to use `sheet_create` with `from` for a copy and `sheet_export` for another format. `file.saveBytes` answered it the whole file as text, and `file.saveCopy` and `file.print` were offered to it and always refused.
- An `.xlsx` with a chart on a tab of its own, a dialog sheet or a macro sheet keeps it when the workbook is saved, at its place among the tabs, with the names that belong to it. The first save dropped such a tab. An `.xlsx` still leaves macro sheets out, as it does all macros.
- One damaged part of an `.xlsx` (a picture, the notes' drawing) costs that part only, and the editor says so. The whole sheet came up empty, and the next save wrote it empty. A file whose sheet, or whose list of what a sheet leads to, cannot be read is refused with the name of the part.
- A saved `.xlsx` keeps the links past the first 10,000 cells of a sheet, the password of a protected sheet or workbook, the headers and footers of the first and the even pages, scenarios, the ranges people may edit in a protected sheet, ignored errors, watched cells, the last sort and the settings of a consolidation. They left the file without a word. Their ranges follow when rows, columns or cells are inserted, deleted or moved. Unprotecting asks for the password a file has, and one set in the editor is asked for in the saved file too.
- Links over large ranges no longer fill the memory: a small file with a few of them could take gigabytes to open. Links past the limit stay on the cells that hold something, and the editor says so.
- The editor says, as a workbook opens, what of the file a save may not keep, and `sheet_check` lists it as `sheet.not-kept`: a warning for what is lost, information for what changes no cell and no page (custom views, phonetic guides). A workbook made from a template lists it too. It was left out in silence.
- Pictures that have not loaded are never written empty. A workbook's own file is saved without them, after waiting 20 seconds at most, once; the person is told how many are missing, and the next save tries again. A copy, an export or a print that would lack a picture is refused, with how many are missing.
- A long chain of formulas gives its values, however long it is and in whatever order it is read. In one of more than 2,000 cells, such as a summary above a long balance, cells could show 0 and be reported as a circular reference. A formula of thousands of `+` no longer gives `#CALC!`.
- A workbook in manual calculation keeps the results its file holds until the person calculates, also through an edit that moves cells and an undo. Opening it calculated every formula, and the next save wrote those values. A formula typed in reads the results as they are shown.
- Deleting or formatting the rows in view leaves out the rows that a table's own filter hides, as it did those the sheet's filter hides; they were deleted with the rows around them. A row hidden by hand that the filter lets through is deleted and formatted like any other.
- `data.removeDuplicates` moves each row that stays up with its notes, its links and its array formulas, and the references to rows that moved follow them. A formula that moved up read the cells of another row, and notes and links stayed behind. A list of columns that is empty or names no column of the range is refused; it deleted every row but the first.
- `edit.paste` with a sheet in `at` (`Archive!B7`) writes to that sheet, and leaves the view where it is. It wrote to the sheet in view. An `at` that names no cell, and a `sheet` that is not the one of the address, are refused.
- `edit.moveCells` is one step, done whole or not at all: when it is refused, nothing has moved and there is nothing to undo. It moves cells of the sheet in view only, and refuses a `from` or `to` on another; it moved them on the sheet in view.
- A cut is completed only by pasting what was cut. After a cell that shows 2 was cut, pasting a 2 copied in another program moved the cell and cleared it.
- A pivot table moves with its cells when rows, columns or cells are inserted, deleted or moved. It kept its old place, and the next refresh cleared whatever stood there. Deleting all rows or columns of its report deletes it, and a change that would split the report is refused.
- Renaming a table renames it in the pivot tables made from it, in names, in conditional formats and in validation rules as well. The pivot tables lost their source and were saved as plain cells.
- `data.fromTextCsv` gives a date its right day in a workbook that counts dates from 1904; it was four years and a day off.
- A web page named `.xls` opens as its table also when it is long or in a Chinese encoding; it opened as its source or as broken characters. One broken character in a UTF-8 page or CSV costs that character, not all the text.
- A CSV or a web page of a sheet whose few cells lie very far apart is refused, with the range the sheet reaches over. Writing one took gigabytes and could end the editor.
- Whole-word Replace no longer uses the same word twice in overlapping matches.
  Replacing "no no" with "yes" in "no no no" now gives "yes no" instead of "yesyes".
- A code such as `3A`, `12A` or `5P`, and a version or section number such as `1.2.3`, stays text when it is typed, pasted or imported. They became times and dates (`3:00 AM`, `1/2/2003`), and a saved CSV held those instead. `3 a`, `3am`, `3:00a` and `10.7.2026` are read as before.
- Text and formulas past Excel's limits are refused when they are entered, with the limit and the length named, and what a person typed stays in the cell to be put right; they were saved, and Excel then reported the workbook as damaged. The limits: 32767 characters in a cell; in a formula (also a name's, a validation's, a conditional format's or a colour scale's, data bar's or icon set's threshold), text values of 255 characters, 64 levels of nested functions and 8192 characters; 255 characters in each title and message of a validation and in a list typed into it. Excel counts an emoji as two characters. A text import that is refused for one of them leaves the workbook, and its undo and redo steps, as they were. What a workbook already holds past a limit can still be sorted, and does not stop rows, columns or cells from being inserted, deleted or moved, or a sheet from being renamed, moved, copied or deleted; such an edit can also lengthen a formula past 8192 characters, which is not refused.
- A defined name whose reference has no sheet (`name.define` with `=$A$2:$A$4`) takes the sheet that is its scope, else the active one, as in Excel. It was saved as typed, and Excel could not open the workbook. A formula with the name of a sheet that needs quotes (`='2026'!Rate`) keeps them; it lost them and gave `#NAME?` once it was read again.
- Excel opens a workbook with a drop-down list of typed entries (`data.validation` `{kind: "list", value: "Yes,No"}`, or typed in the dialog). The entries were saved without quotes, and Excel reported the workbook as damaged. A list formula that refers to another workbook is kept as it is. A list of more than 255 characters, which Excel cannot hold, is refused. A list whose cells a function gives (`=OFFSET(A1,0,0,3,1)`) offers those cells; it offered the pieces of the formula.
- A formula that gives a function a number of arguments it does not take (`=ROUND(2.5,0,1)`, `=SUM()`, `=SUMIFS` with a range that has no criterion) is refused as it is entered, naming the function and what it takes, as Excel refuses it; also in a defined name, a data validation rule and a conditional format. It was entered, showed `#VALUE!`, and Excel could not open the saved workbook. A text import with such a formula is refused and makes no sheet.
- Sorting takes each cell's link with the cell, and a formula it moves keeps its references that name a sheet, as in Excel. A link stayed on its old row, under another record, and `=Sheet2!A13` came to read another cell of Sheet2.
- A filter shows the rows by the values they have after a sort. One over a running total showed them by the totals from before the sort.
- Cut and paste, and copy and paste, take a cell's link with the cell. A cut left it on the empty cell, and a copy had none.
- A cut that would land past the edge of the sheet is refused; the cells that did not fit were lost.
- Excel opens a workbook with a pivot table whose source holds `TRUE`, `FALSE` or an error value. After any save it reported the workbook as damaged.
- `sheet_inspect` now narrows the range and says how to read the rest when a list
  would overflow. It used to leave out formulas and merges after the first 500 areas
  and validation rules after the first 100, even for cells it showed. Of one cell with
  more rules than an answer has room for, it lists the first ones and says how many there are.
- The sparklines of an `.xlsx` keep what Sheet does not show of them (their axes, marked points, the weight of the line, the dates they are drawn by) when rows or columns are inserted or deleted and when one of them changes, and `sheet_check` tells of it.
- What another program added to a sheet of an `.xlsx`, such as add-ins that belong to some cells, stays in the file and follows its cells when rows or columns are inserted or deleted. Where it cannot, `sheet_check` names it.
- The limits of colour scales, data bars and icon sets that are formulas follow their cells when rows or columns are inserted or deleted and when a sheet is renamed.
- A workbook read again from its file while a save is still being written counts as unsaved until it is known what the file holds.
- An answer in a comment thread whose cell was deleted stays when the file is read again and still has the thread on its cell: it is in that thread, beside what others wrote there.
- The comments of an `.ods` or `.xlsb` file stay on their sheets when the file is read again after another program moved, renamed or deleted a sheet; those of a sheet that is gone are listed without a cell.
- A conditional format or a validation that reads a cell beside each of its own goes on doing so when the cell that it reads for the first one is deleted.
- A conditional format and a validation go with their cells when cells are inserted or deleted in only some of their columns or rows.
- - A print area with blocks and a formula beside them prints them all; the whole sheet was printed. `page.pageSetup` with an empty `printArea` clears one whose formula gives no cells at that time too.
- - Rows and columns to repeat that an Excel file gives by a formula are those it gives, and the formula stays in the file. An .xls file gives all blocks of its print area; the last one was read.
- - A formula that Sheet keeps for an Excel file without showing it, such as that of a newer rule, stays valid in Excel when it reads a spilled range (`A1#`) or a newer function, and rows are inserted or a sheet is renamed.
- - Data Validation shows the formulas of a rule as the first selected cell reads them, so a rule confirmed for some of its cells goes on reading the same cells. They were those of the first cell of the whole rule.
- - A filter set on other cells, after the one of an Excel file is turned off, is saved without the conditions of that one that Sheet does not read.
- - The check before a save, and the note of an export as an Excel workbook, name a filter that shows a text such as 12/01 without the dates that look like it: an Excel file has it as showing both.
- - The list of a filter button on a column with more than 10,000 different values counts each of them in every row, and says how many rows hold values that are not listed (`unlisted` in `data.filterValues`).
- - `drawing.insert` of a chart takes `placement.mode` (moveAndSize, moveOnly, absolute), as that of a picture and a shape does.
- Form controls and the boxes of notes are read from files that write their attributes in single quotes.
- Check boxes, buttons and lists that an Excel file has on a sheet go with their cells when rows and columns are inserted and deleted, as the file says, and the cells they are linked to follow.
- `sheet_check` says what an Excel file has otherwise than the workbook also when the workbook cannot be written as one.

## 0.2.2026122601

- Cells, shapes, charts and the PDF use the fonts the host lends, found by any of their names (`微软雅黑`) and out of a collection (`.ttc`). `sheet_check` reported such a font as missing, and the PDF wrote Chinese as `????`. A font whose licence forbids embedding, or with CFF outlines, is drawn in the PDF from its outlines; its text can still be searched and copied.
- Chinese and Japanese text in a font without those characters (Calibri, Arial) is text in the PDFs, previews and checks an agent gets, in the same font as in the editor, also where no such font is installed; the PDF had `????`. A font the host lends draws only the text that names it, so a workbook no longer looks different after another one was open.
- A PDF or print shows all of a text that runs on over the empty cells past the last used column, as the grid does; it was cut at that column. Text that crosses the edge of a page goes on on the next one. A print area still cuts it.
- The editor reads only the font files a workbook's text needs. It read 16 of them, 16 MB, before any workbook opened, and a 17th right after; a workbook in Calibri needs one of 0.6 MB, one with Chinese text 4 MB more. Text looks the same, and a text typed later brings its font.
- `=TODAY()` and `=NOW()` are today and now in the editor, in the person's time zone; they were 2026-10-07 12:00 every day. So are the date and time in a printed header, the date rules of conditional formats (today, this week, last month) and the year of a date typed without one.
- In a workbook that counts dates from 1904, `=TODAY()` and `=NOW()` are the right day; they were four years ahead.
- `pivot.insert` takes any cell of any sheet as its `destination` for an agent (`Sheet1!J5`, `Summary!A3`), or `new`. It took no other cell than `Sheet1!H3`, the one its description gave as an example.

## 0.2.7

- `kit.json` claims conformance level `agent-ready`: the expected previews in `conformance/expected/` are the ones `sheet_inspect` answers.
- A `.ksheet` keeps the entries this version does not know: they are written back as they were (KitModel M25), also in a fork. A `.ksheet` whose document is not the stored KDM state's opens as its own document.
- `edit.pasteSpecial` is no longer offered to agents: use `range.setValues`, `format.set`, `data.validation` and `column.setWidth`, or `edit.moveCells {from, to, copy: true}` for a whole block.
- An agent's call has a clipboard of its own: `edit.paste` takes only what an `edit.copy` or `edit.cut` step of the same call put there, and the person's copy or cut stays as it was. `edit.clearClipboard` is no longer offered to agents.
- A `sheet_check` diagnostic's `target` names its sheet by its id, as `part` (`{"part": "sheet:1", "cell": "B7"}`; was `sheet`, the sheet's name), and `file.render` takes `target.part` (was `target.sheet`), so `sheet_inspect` previews a diagnostic's target as it is given.
- A `.ksheet` whose content is a host's snapshot (it has a `version`) is refused as damaged.
- Typing over all of the formula bar's text right after going to a cell replaces that cell's content also when the content came late; it was entered after the content (`12001300` for `1300`).
- The File menu no longer ends with Options, always grey: the kit has no such command.
- The agent's command descriptions say what the commands take: a solid fill in `format.set` and `conditionalFormat.apply` is `{color: {rgb}}` (they said `fg`, which is refused), and a value kept for the editor is no longer in the list a parameter states, with the command that gives it named instead (`chart.insert` lists `bubble`, `histogram`, `waterfall`, `funnel`, `treemap`, `sunburst`, `boxWhisker` and `stock`; `drawing.insert` makes the other charts). The same for the `shift` of `cell.insert` and `cell.delete` and the `mode` of `table.formatAs`.
- The agent tools say they open `.xlsx`, `.xlsm`, `.xltx` and `.ksheet`, which is what they open. They also named `.csv`, `.xls`, `.ods` and `.xlsb`, which only the editor opens, to read: `data.fromTextCsv` imports a `.csv` into a workbook.
- Korean text shows as text, on the grid, in pictures and in PDFs: the editor carries Nanum Gothic (regular) and gives it to the engine right after a workbook opens. It showed as empty boxes. Chinese and the symbols keep their fonts.
- `data.validation` takes a rule's bounds (`value`, `secondValue`) as numbers and as text alike. A bound given as a number was dropped, and the rule then refused every input. A bound that is missing (`secondValue` for `between` and `notBetween`), or that is neither a value of the rule's kind nor a formula, is refused with the reason, and a date or a time given as text is read as a cell reads it. The dialog keeps OK grey until a rule between two values has both.
- A text parameter given as a number or another type is refused, naming it, where it was read as empty: the `replacement` of `edit.replace`, the `text` of `edit.find`, the `input` of `range.fill`, the `text` of `shape.insert`, the `comment` of `name.define`, the `char` of `symbol.insert` and the like.
- `cell.merge` answers the cells it cleared (`cleared`, `clearedCount`) and the merges it took apart (`unmerged`); it answered nothing. An agent's range that covers only part of merged cells is refused, naming `cell.unmerge` and the range that holds both: it took the merge apart and cleared its value. In the editor, merging also asks first when the only value is not the upper-left cell's, which the merge clears.
- `sheet.insert`, `sheet.move` with `copy` and `data.fromTextCsv` answer an agent the sheet they made by its id (`"sheet:2"`), and the import its table (`"table:2:1"`), as every other call takes them; they answered bare numbers.
- `file.export` takes `sheet`, the id of the one sheet to write (`"sheet:2"`), for CSV, HTML, PNG and PDF, and answers the sheet the file holds (`sheet`). When that sheet is empty and others hold data, its `note` names them: exporting a workbook whose data is on its second sheet gave an empty CSV without a word. For an agent, `pages` (sheets by position) is for a PDF of several.
- In the dark scheme the empty cells a long text runs over keep the grid's dark background; they were white under light text.
- A long text whose cell is scrolled out of view, to the left or the right, still runs on over the empty cells in view; the rest of it was gone.
- `data.sort` without `keys` sorts, for an agent, by the range's first column, ascending (by its first row when sorting columns), and its description says so; it answered that it was done and sorted nothing. An empty `keys` is refused.
- The agent's catalogue marks every parameter a call has to give as required (`formula` of `formula.evaluate`, `kind` of `chart.insert`, `mode` of `table.formatAs`, `replacement` of `edit.replace`, `height` of `row.setHeight` and the like, in 65 commands); they were shown as optional. A call without one is refused before it runs, and a call that would open a dialog for a person (`data.validation` without `kind`, `page.background` without `path`) is told what it lacks; it answered that it was done. A person's call still opens the dialog.
- `row.setHeight` and `column.setDefaultWidth` list `height` and `width` as numbers (they listed whole numbers with a default they do not have), and `drawing.erase` lists `path` as the list of points it is, which an agent could not give.
- `column.setDefaultWidth` takes its `width` in points, as `column.setWidth` does and as `file.inspect` reads it (`defaultColumnWidth`): it took pixels, so 64 was read back as 48. A width over 1350 is refused, not cut down.
- An agent's `comment.reply` answers the reply's own id (`{"id": "comment:…"}`). It answered the thread's id as `id`, so an agent that then changed "its" comment by that id, or by the step's `$name`, replaced the text of the thread's first comment, another person's. `comment.add` answers an agent the thread's id alone. What a person's call answers is as it was.
- An agent's `comment.edit` takes the comment's own id (`comment:…`) and the text, both required. It refuses a thread's id, naming the thread's comments and their writers, and takes no `cell` or `comment`: a thread's id or cell changed its first comment, usually the person's the agent answers. `comment.add` on a cell that has a thread answers an agent the reply it became (`comment:…`), not the thread. A person's calls are as they were.

## 0.2.6

- An `.xlsx` carries no Kition identity: the document id is no longer written into a custom XML part, and one an older file holds is not read and is dropped on save. An `.xlsx` opens as a new KDM state; only a `.ksheet` answers `file.identity` and `file.fork` with its document.
- A person mentioned in a comment is written into the `.xlsx` persons part by name only (`userId` the name, an id made from the name): no user id of the host goes into the file (KitCommon CM-C13).
- The comments panel follows the SDK's one permission rule (KitCommon CM-C12); Sheet's own `canEdit`/`canDelete` are gone.
- `kit.json` declares `collaboration.comments.home: [".csv"]`: a `.csv`'s comments part is their home.
- The test hosts use `?kdm-state=` (was `?replica=`) and no longer send `othersReadOnly`.
- `comment.list` names each comment `<thread id>#<place>` (`Sheet1!B2#1`; was its place alone, `"1"`, which repeated across threads), so the comments part names each comment once; `comment.reply` answers the new reply that way, and `comment.edit` and `comment.delete` take either form.
- The engine exports `reconcileComments`, `setCommentRole` and `setCommentName` (`kition_kit::export_comment_members!`). On opening, a `mirror` comments part gives the comments of the `.xlsx` back their writers' user ids and, while a comment's body is the part's, the mentioned people's, matched by comment id, as one `system` change that no undo takes back; the workbook stays clean. `setCommentRole`: `comment` = commenting only, `view` refuses every comment write. `setCommentName` gives the person's display name, by which a comment read from a file under that name is theirs.
- `web/public/sample/Sample.xlsx` no longer holds an old Kition document id part.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- Changes since 0.2.3.

## 0.2.3

- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

- One way per thing (agents): `range.setValues` writes a rich text (`{runs}`) and an array formula
  (`{formula, array}`) as `cell.get` reads them, and `cell.set` is the editor's; a picture is
  `drawing.insert {kind: "picture", picture: {path}}` and CSV `data.fromTextCsv {path}`, files in
  the workspace; `chart.insert` keeps only the chart types `drawing.insert` does not make.
- A chart is stored as one layer: its axes (`axes`, each with its title and gridlines), `labels`
  and `grouping` (stacked and percent-stacked are a grouping, not a type).
- A cell's format is stored, read and taken in the shared words: its fill is the shared fill
  (`{"color"}`, `{"none": true}`, `{"pattern": {"preset", "fg", "bg"}}`, with `percent12` and
  `percent6`), raised and lowered text the font's `baseline` (0.3, -0.25), the theme font
  `themeFont`, the indent `indentLevel`. A rich text's marks are the shared run marks, its
  underline one word (with `singleAccounting`, `doubleAccounting`). Colours are stored as the
  shared colour only: a file's legacy palette index or a tint finer than a thousandth is written
  back as the colour it is, so a tint's last digits may differ.
- A column is stored and read by its whole word: a sheet's `columns` list of `Column` objects,
  tool id `column:<key>`, and a cell position `{row, column}`.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.
- Scripts are for agents only: the editor has no Automate tab, and no menu, palette row or
  View › Macros shows them.
- A picture pasted with no text (image bytes, a web page's image with a `data:` source, an image
  on the system clipboard) or an image file dropped on the grid goes in at the selected cell, its
  bytes in the host's asset store.
- The Draw tab's pens and eraser are put down by Select, by clicking the tool again, by Escape and
  by Lasso Select, in Classic and in Menus; a pen's click that does not move leaves no dot.
- The host keeps each person's view of a workbook (the sheet shown, the active cell, the scroll
  position and zoom); reopened, the workbook comes back there before the file's own view.
- Comments are the document's comment threads (`CommentThread`, `Comment`), anchored to their cells.
  An `.xlsx` carries threaded comments in Office's threaded comments and persons parts, and notes
  as legacy comments; the Kition comment-state extension is gone.
- `.ksheet`, Kition Sheet's own file: the workbook's KDM content without history; new workbooks
  are `.ksheet`. File › Save as Kition Sheet and File › Export › Excel Workbook write the other
  format beside the open workbook.
- Pictures, pictures in cells, smart graphics' parts and kept parts are `kition-asset:` references
  in the replica; their bytes go through the host's asset store, never with changes. Smart
  graphics and form controls are kept through co-editing.
- A saved `.xlsx` names its document in a custom XML part: opened in another workspace it is the
  same document.
- Parts Sheet does not model (VBA project, custom XML, links to other workbooks, connections,
  slicer and timeline caches, the data model, OLE objects, ActiveX controls, printer settings, the
  thumbnail) are written back byte for byte; `.xlsm` workbooks are edited and saved with their macros.
- Live co-editing: a lease refused because the other editors cannot be reached, or whose scope
  cannot be computed, refuses the edit and tells the person; a cell edit's or a drag's lease is
  reconfirmed before it commits; new drawing objects take no lease; whole-sheet leases on
  different sheets no longer collide.

## 0.1.0

First public version.
