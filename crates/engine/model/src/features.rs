//! Sheet features beyond cells: tables, conditional formatting, data validation, comments,
//! hyperlinks, charts, images, autofilter, print settings.

use kition_kdm::asset::AssetRef;
use kition_sheet_core::{CellRef, RangeRef};
use serde::{Deserialize, Serialize};

use crate::SharedBytes;
use crate::stored;
use kition_office_core::chart::{ChartKind, Grouping};
use kition_office_core::ink::InkStroke;

use crate::rich::RichText;
use crate::style::{Color, Style};

// ---------------------------------------------------------------- tables

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TotalsFn {
    #[default]
    None,
    Average,
    Count,
    CountNums,
    Max,
    Min,
    Sum,
    StdDev,
    Var,
    Custom,
}

impl TotalsFn {
    /// SUBTOTAL function number.
    pub fn subtotal_code(&self) -> Option<u32> {
        Some(match self {
            TotalsFn::Average => 101,
            TotalsFn::Count => 103,
            TotalsFn::CountNums => 102,
            TotalsFn::Max => 104,
            TotalsFn::Min => 105,
            TotalsFn::Sum => 109,
            TotalsFn::StdDev => 107,
            TotalsFn::Var => 110,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableColumn {
    pub name: String,
    pub totals: TotalsFn,
    /// Totals row label (first column) or custom formula.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totals_label: Option<String>,
    /// Calculated column formula.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub id: u32,
    pub name: String,
    /// Whole table including header and totals rows.
    pub range: RangeRef,
    pub header_row: bool,
    #[serde(rename = "totalRow")]
    pub totals_row: bool,
    pub columns: Vec<TableColumn>,
    pub style: String,
    pub banded_rows: bool,
    #[serde(rename = "bandedColumns")]
    pub banded_cols: bool,
    #[serde(rename = "firstColumn")]
    pub first_col: bool,
    #[serde(rename = "lastColumn")]
    pub last_col: bool,
    pub filter_button: bool,
    /// The table's own filter (its header's buttons): column offset within `range` → criterion.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::forms::column_criteria")]
    pub criteria: Vec<(u32, FilterCriterion)>,
}

impl Table {
    pub fn data_range(&self) -> Option<RangeRef> {
        let r0 = self.range.start.row + self.header_row as u32;
        let r1 = self.range.end.row.checked_sub(self.totals_row as u32)?;
        if r1 < r0 {
            return None;
        }
        Some(RangeRef::new(CellRef::new(r0, self.range.start.col), CellRef::new(r1, self.range.end.col)))
    }
    pub fn header_range(&self) -> Option<RangeRef> {
        self.header_row.then(|| RangeRef::new(self.range.start, CellRef::new(self.range.start.row, self.range.end.col)))
    }
    pub fn totals_range(&self) -> Option<RangeRef> {
        self.totals_row.then(|| RangeRef::new(CellRef::new(self.range.end.row, self.range.start.col), self.range.end))
    }
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.name.eq_ignore_ascii_case(name))
    }
}

// ---------------------------------------------------------------- conditional formatting

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfOperator {
    Between,
    NotBetween,
    Equal,
    NotEqual,
    #[serde(rename = "greaterThan")]
    Greater,
    #[serde(rename = "lessThan")]
    Less,
    #[serde(rename = "greaterThanOrEqual")]
    GreaterOrEqual,
    #[serde(rename = "lessThanOrEqual")]
    LessOrEqual,
}

/// A threshold of a colour scale, a data bar or an icon set. Written `{"kind": "min"}`,
/// `{"kind": "number", "value": 5}` (also `percent` and `percentile`, written as a ratio from 0
/// to 1 and kept here as the file's 0 to 100) or `{"kind": "formula", "value": "$B$2"}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "crate::forms::CfValueForm", from = "crate::forms::CfValueForm")]
pub enum CfValueKind {
    Min,
    Max,
    Number(f64),
    Percent(f64),
    Percentile(f64),
    Formula(String),
}

/// A conditional format's rule, written with its `kind` (`cellValue`, `colorScale`…).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CfRule {
    /// Cell value compared with one or two formulas.
    #[serde(rename = "cellValue")]
    CellIs {
        #[serde(rename = "operator")]
        op: CfOperator,
        /// The first value, a formula (written as typed into a cell: `5`, `abc`, `=$B$1`).
        #[serde(rename = "value", with = "crate::forms::operand")]
        a: String,
        /// The second value of `between` and `notBetween`.
        #[serde(default, rename = "secondValue", skip_serializing_if = "Option::is_none", with = "crate::forms::opt_operand")]
        b: Option<String>,
        style: Box<Style>,
    },
    /// Custom formula (relative to the top-left cell of the range).
    Expression {
        formula: String,
        style: Box<Style>,
    },
    ContainsText {
        text: String,
        style: Box<Style>,
    },
    NotContainsText {
        text: String,
        style: Box<Style>,
    },
    BeginsWith {
        text: String,
        style: Box<Style>,
    },
    EndsWith {
        text: String,
        style: Box<Style>,
    },
    Blanks {
        style: Box<Style>,
    },
    NoBlanks {
        style: Box<Style>,
    },
    Errors {
        style: Box<Style>,
    },
    NoErrors {
        style: Box<Style>,
    },
    Duplicate {
        style: Box<Style>,
    },
    Unique {
        style: Box<Style>,
    },
    /// The highest (or lowest) cells: `count` of them, or with `percent` the share `count` of them
    /// as a ratio, 0 to 1 (0.1 for the top 10%).
    #[serde(rename = "top")]
    Top10 {
        bottom: bool,
        percent: bool,
        #[serde(with = "crate::forms::count_or_ratio")]
        count: f64,
        style: Box<Style>,
    },
    AboveAverage {
        below: bool,
        equal: bool,
        #[serde(rename = "standardDeviations")]
        std_dev: u8,
        style: Box<Style>,
    },
    /// `yesterday`, `today`, `tomorrow`, `last7Days`, `lastWeek`, `thisWeek`, `nextWeek`, `lastMonth`, `thisMonth`, `nextMonth`.
    TimePeriod {
        period: String,
        style: Box<Style>,
    },
    ColorScale {
        #[serde(with = "crate::forms::scale_stops")]
        stops: Vec<(CfValueKind, Color)>,
    },
    DataBar {
        min: CfValueKind,
        max: CfValueKind,
        #[serde(default, skip_serializing_if = "Color::is_auto")]
        color: Color,
        gradient: bool,
        show_value: bool,
    },
    /// Icon set name (`3Arrows`, `3TrafficLights1`, `4Rating`, `5Quarters`…).
    IconSet {
        set: String,
        thresholds: Vec<CfValueKind>,
        reverse: bool,
        show_value: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CondFormat {
    pub ranges: Vec<RangeRef>,
    pub rule: CfRule,
    pub priority: u32,
    pub stop_if_true: bool,
    #[serde(skip)]
    pub in_file: FileRule,
}

/// Which rule of a file a conditional format was read as: the number of its sheet there and its place
/// among the rules of it. Two rules may say the same here and more in the file, and by this each is
/// written as it was. It is no part of the rule: rules that differ in it alone are equal, and nothing
/// stores it. Rules in another order are another list all the same ([`rules_exchanged`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct FileRule(pub Option<(u32, u32)>);

impl PartialEq for FileRule {
    fn eq(&self, _: &FileRule) -> bool {
        true
    }
}

/// Whether a rule of `after` stands where another one of the file did in `before`: also where the two
/// lists are equal, since rules may look alike here and not in the file.
pub fn rules_exchanged(before: &[CondFormat], after: &[CondFormat]) -> bool {
    before.iter().zip(after).any(|(before, after)| before.in_file.0.zip(after.in_file.0).is_some_and(|(before, after)| before != after))
}

// ---------------------------------------------------------------- data validation

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValidationKind {
    #[default]
    Any,
    Whole,
    Decimal,
    List,
    Date,
    Time,
    TextLength,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorStyle {
    #[default]
    Stop,
    Warning,
    Information,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Validation {
    pub ranges: Vec<RangeRef>,
    /// Written as `kind`, `operator`, `value`, `secondValue`, `ignoreBlank` and `dropdown`, the
    /// names `data.validation` and `inspect` give them.
    pub kind: ValidationKind,
    #[serde(rename = "operator")]
    pub op: CfOperator,
    /// Formula 1 (list source: `"a,b,c"` literal list or `=$A$1:$A$5`).
    #[serde(rename = "value")]
    pub f1: String,
    #[serde(rename = "secondValue", default, skip_serializing_if = "Option::is_none")]
    pub f2: Option<String>,
    #[serde(rename = "ignoreBlank")]
    pub allow_blank: bool,
    #[serde(rename = "dropdown")]
    pub in_cell_dropdown: bool,
    pub input_title: String,
    pub input_message: String,
    pub show_input: bool,
    pub error_title: String,
    pub error_message: String,
    pub error_style: ErrorStyle,
    pub show_error: bool,
}

impl Validation {
    /// A list's typed entries (`a,b,c`) as `f1` and a file's `formula1` hold them: one quoted text.
    pub fn quoted_list(entries: &str) -> String {
        format!("\"{}\"", entries.replace('"', "\"\""))
    }
}

impl Default for Validation {
    fn default() -> Self {
        Validation {
            ranges: vec![],
            kind: ValidationKind::Any,
            op: CfOperator::Between,
            f1: String::new(),
            f2: None,
            allow_blank: true,
            in_cell_dropdown: true,
            input_title: String::new(),
            input_message: String::new(),
            show_input: true,
            error_title: String::new(),
            error_message: String::new(),
            error_style: ErrorStyle::Stop,
            show_error: true,
        }
    }
}

// ---------------------------------------------------------------- form controls

/// A form control (check boxes, option buttons, buttons, list
/// and combo boxes, spin buttons, scroll bars, labels, group boxes), kept as the file had it so
/// that saving gives it back, and drawn where it sits. Kition Sheet does not run or edit them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormControl {
    /// Its legacy drawing (VML) shape and the shape type that shape uses, verbatim.
    pub vml: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shape_type: String,
    /// The control element and its properties part (`formControlPr`), verbatim, when the file
    /// has them (newer files hold both).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<String>,
    /// The shape's id (the number in `_x0000_s1025`).
    pub shape_id: u32,
    /// `Checkbox`, `Button`, `Radio`, `Drop`, `List`, `Spin`, `Scroll`, `Label`, `GBox`, `Edit`…
    /// (written in lower camel case: `checkbox`; `groupBox` for `GBox`).
    #[serde(with = "crate::forms::file_word")]
    pub kind: String,
    /// Where it sits: the cells its corners are in and the corners' offsets in them (px; written
    /// `{"cell": {"row", "column"}, "dx", "dy"}` in points).
    #[serde(with = "crate::forms::control_corner")]
    pub from: (CellRef, f32, f32),
    #[serde(with = "crate::forms::control_corner")]
    pub to: (CellRef, f32, f32),
    pub checked: bool,
    /// Its caption (a check box's or a button's text).
    pub text: String,
}

/// A smart graphic, kept as the file had it so that saving gives it back, and drawn from the
/// ready-made drawing the file keeps with it (`kition_office_core::smartart`). Kition Sheet moves and
/// sizes it but does not edit it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagram {
    pub id: u32,
    #[serde(flatten)]
    pub anchor: Anchor,
    /// The frame's name (`cNvPr@name`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The diagram's parts: its data model, layout, quick style and colours, and the drawing.
    pub parts: Vec<DiagramPart>,
    /// The drawing's own parts (its pictures), by the relationship ids the drawing uses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawing_parts: Vec<DiagramPart>,
}

/// One part of a [`Diagram`], verbatim.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramPart {
    /// Which part: `data`, `layout`, `quickStyle`, `colors` or `drawing`; for a drawing's own
    /// part, the relationship id the drawing names it by.
    pub role: String,
    /// The relationship type (a URI) and the part's content type.
    #[serde(rename = "relationshipType")]
    pub rel_type: String,
    pub content_type: String,
    /// The part's file name extension (`xml`, `png`…).
    pub ext: String,
    #[serde(with = "crate::b64")]
    pub data: SharedBytes,
    /// The reference the bytes are stored under while they are not here ([`crate::CellPicture::awaited`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awaited: Option<AssetRef>,
}

impl Diagram {
    /// The part playing `role`.
    pub fn part(&self, role: &str) -> Option<&DiagramPart> {
        self.parts.iter().find(|p| p.role == role)
    }
}

// ---------------------------------------------------------------- comments, links

/// A note (a legacy comment, ISO/IEC 29500-1 18.7) or a threaded comment ([MS-XLSX] 2.6.208).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub author: String,
    pub text: String,
    /// Replies of a threaded comment (author, text); written `[{"author", "text"}]`.
    #[serde(with = "crate::forms::comment_replies")]
    pub replies: Vec<(String, String)>,
    pub threaded: bool,
    pub resolved: bool,
    /// Shown only on hover (a note's usual state); `false`: always shown.
    pub hidden: bool,
    /// What the file says of the first comment besides its writer and text.
    #[serde(default, skip_serializing_if = "CommentInfo::is_empty")]
    pub info: CommentInfo,
    /// The same for each reply, in order; a reply past its end has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reply_info: Vec<CommentInfo>,
    /// A note's text as the file's runs, when they set a font or hold more than [`Comment::text`]
    /// (the writer's name line a note starts with, `Ann:`, which `text` leaves out); `None`: the
    /// text as one plain run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich: Option<RichText>,
    /// A note's box as the legacy drawing places it; `None`: the default box beside the cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<NoteShape>,
    /// The cells a thread is about when more than its own cell (a range holding the thread's
    /// cell); `None`: its cell alone. A note is always about its cell alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<RangeRef>,
    /// The thread's key ([`thread_key`]) when it is not the one its first comment makes: the comment
    /// that opened the thread was deleted, and its replies stay under the thread's id. Empty: its
    /// first comment's. A file keeps no thread's id: read again, the thread is its first comment's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thread: String,
}

impl Comment {
    /// What the file says of reply `i` (none past [`Comment::reply_info`]'s end).
    pub fn reply_info(&self, i: usize) -> CommentInfo {
        self.reply_info.get(i).cloned().unwrap_or_default()
    }

    /// The file's ids of the thread's comments that have one ([`CommentInfo::id`]), the first
    /// comment's first.
    pub fn ids(&self) -> impl Iterator<Item = String> + '_ {
        std::iter::once(&self.info).chain(&self.reply_info).map(|info| info.id.clone()).filter(|id| !id.is_empty())
    }

    /// Appends a reply.
    pub fn push_reply(&mut self, author: String, text: String, info: CommentInfo) {
        self.insert_reply(self.replies.len(), author, text, info);
    }

    /// Puts a reply before reply `i` (0: the first reply), or after all of them.
    pub fn insert_reply(&mut self, i: usize, author: String, text: String, info: CommentInfo) {
        let i = i.min(self.replies.len());
        self.reply_info.resize(self.replies.len(), CommentInfo::default());
        self.replies.insert(i, (author, text));
        self.reply_info.insert(i, info);
        self.tidy();
    }

    /// The keys of its comments that have an id ([`comment_key`]), and of the thread they are in
    /// ([`thread_key`]): two that share one are the same thread.
    pub fn keys(&self) -> impl Iterator<Item = String> + '_ {
        let opened = Some(&self.info.id).filter(|id| !id.is_empty()).map(|id| thread_key(&comment_key(id, String::new)));
        let thread = if self.thread.is_empty() { opened } else { Some(self.thread.clone()) };
        self.ids().map(|id| comment_key(&id, String::new)).chain(thread)
    }

    /// Removes reply `i` (0: the first reply) with what the file said of it.
    pub fn remove_reply(&mut self, i: usize) {
        if i < self.replies.len() {
            self.replies.remove(i);
        }
        if i < self.reply_info.len() {
            self.reply_info.remove(i);
        }
        self.tidy();
    }

    /// Removes the comment that opened the thread `key` ([`thread_key`]) and leaves its replies in
    /// it: the first of them is now the thread's first comment, and the thread keeps its key. A
    /// thread without replies stays as it is (it goes with its last comment, which its holder does).
    pub fn remove_first(&mut self, key: String) {
        if self.replies.is_empty() {
            return;
        }
        self.info = self.reply_info(0);
        (self.author, self.text) = self.replies.remove(0);
        if !self.reply_info.is_empty() {
            self.reply_info.remove(0);
        }
        self.rich = None;
        self.thread = key;
        self.tidy();
    }

    /// Sets the first comment's text; a note's runs follow the edit (characters kept keep their
    /// font, the writer's name line stays).
    pub fn set_text(&mut self, text: String) {
        if let Some(rich) = self.rich.take() {
            let full = rich.text();
            if let Some(head) = full.strip_suffix(self.text.as_str()) {
                let new = format!("{head}{text}");
                self.rich =
                    rich.retext(&new).or_else(|| (!head.is_empty()).then(|| RichText { runs: vec![crate::TextRun::new(new, Default::default())] }));
            }
        }
        self.text = text;
    }

    /// The comment as it lands `rows` and `cols` away from where it was, when the cells it is
    /// about went with it (`moved_whole`): its range moves as far; otherwise it keeps only its cell.
    pub fn moved(mut self, rows: i64, cols: i64, moved_whole: bool) -> Comment {
        self.range = self.range.filter(|_| moved_whole).and_then(|r| Some(RangeRef::new(r.start.offset(rows, cols)?, r.end.offset(rows, cols)?)));
        self
    }

    /// The copy a copy of the cell holds: the same writers, texts and times under new ids (a
    /// file holds each id once).
    pub fn copied(&self) -> Comment {
        let mut c = self.clone();
        c.info.id.clear();
        c.thread.clear();
        for info in &mut c.reply_info {
            info.id.clear();
        }
        c.tidy();
        c
    }

    /// Drops trailing replies' info that says nothing, so a comment compares equal however it was
    /// made.
    pub fn tidy(&mut self) {
        self.reply_info.truncate(self.replies.len());
        while self.reply_info.last().is_some_and(CommentInfo::is_empty) {
            self.reply_info.pop();
        }
    }
}

/// A thread whose cells are gone: their row, their column, they themselves or their sheet was
/// deleted. The thread stays in the workbook, answered, resolved and moved to another cell by its
/// id, and says where it was. A note is its cell's own and goes with it. No Excel file has a place
/// for such a thread.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LostThread {
    /// The cell or the range it was on, with its sheet, as they were named then (`Sheet1!B4`).
    pub label: String,
    /// What the cell showed then; empty: nothing, or not known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
    pub comment: Comment,
}

/// What a threaded comment's part says of one comment besides its writer's name and text
/// ([MS-XLSX] 2.6.208 `CT_ThreadedComment`): its `id`, its writer's `personId`, when it was
/// written (`dT`) and the people it mentions. For a note, `id` is the legacy comment's `xr:uid`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentInfo {
    /// A GUID in braces (`{…}`); empty: made from the comment's place when the file is written.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The writer's `id` in the workbook's persons; empty: the person the writer's name makes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person: String,
    /// When it was written, `xsd:dateTime` as the file wrote it; empty: not known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<Mention>,
    /// The writer's principal (Kition's id of the person), when a known person wrote it here;
    /// empty for a comment read from a file, which is its writer's by name. Not written to the file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub principal: String,
}

impl CommentInfo {
    pub fn is_empty(&self) -> bool {
        *self == CommentInfo::default()
    }
}

/// A person a threaded comment mentions ([MS-XLSX] 2.6.211 `CT_Mention`): the person, the
/// mention's own id, and the characters of the text that name them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mention {
    pub person: String,
    pub id: String,
    pub start: u32,
    pub length: u32,
}

/// A note's box in the legacy drawing (`x:ClientData ObjectType="Note"`): its `x:Anchor` with
/// the columns and rows counted from the note's cell, so the box moves with it, and the shape's
/// `style` (place and size; its stacking order and visibility come from the note), fill and
/// border colour.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteShape {
    /// Left column, its offset in pixels, top row, its offset, right column, offset, bottom row,
    /// offset; the columns and rows less the cell's.
    pub anchor: [i64; 8],
    pub style: String,
    pub fill: String,
    /// The border's colour (`strokecolor`) as the file wrote it; empty: none given (the default
    /// border).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stroke: String,
}

impl NoteShape {
    /// The box a new note gets beside its cell.
    pub const ANCHOR: [i64; 8] = [1, 15, 0, 2, 3, 15, 4, 16];
    pub const STYLE: &str = "position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:108pt;height:59.25pt";
    pub const FILL: &str = "#ffffe1";

    /// Whether this is the box a new note gets.
    pub fn is_default(&self) -> bool {
        self.anchor == Self::ANCHOR && self.style == Self::STYLE && self.fill == Self::FILL && self.stroke.is_empty()
    }
}

/// A person who wrote a threaded comment or is mentioned in one ([MS-XLSX] 2.6.203
/// `CT_Person`), as the workbook's persons part lists them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub display_name: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
}

/// A GUID in braces (`{XXXXXXXX-XXXX-4XXX-8XXX-XXXXXXXXXXXX}`) made from `seed`: the same seed
/// makes the same id.
pub fn guid(seed: &str) -> String {
    let hash = |basis: u64| seed.bytes().fold(basis, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let (a, b) = (hash(0xcbf2_9ce4_8422_2325), hash(0x8422_2325_cbf2_9ce4));
    format!("{{{:08X}-{:04X}-4{:03X}-8{:03X}-{:012X}}}", a >> 32, (a >> 16) & 0xFFFF, a & 0xFFF, (b >> 48) & 0xFFF, b & 0xFFFF_FFFF_FFFF)
}

/// A GUID ([`guid`]) without braces, in lowercase: how a comment's id is read whatever case and
/// braces the file wrote it in.
fn bare(guid: &str) -> String {
    guid.trim_start_matches('{').trim_end_matches('}').to_ascii_lowercase()
}

/// Whether `s` is a UUID in the lowercase hyphenated form.
fn is_lower_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes()
            .enumerate()
            .all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_digit() || (b'a'..=b'f').contains(&b) })
}

/// The id of a comment as the comment commands, `comment.list`, the comments part and the KDM state
/// name it (`comment:<id>`; the KDM state's `Comment` object): the KDM object id
/// ([`kition_kdm::ObjectId::derived`], 22 characters, like any id the KDM mints) of its own id
/// ([`CommentInfo::id`], the threaded comment's GUID, a note's `xr:uid`, read in lowercase
/// without braces), so the same file read again names the comment the same. A comment without an
/// id (a note the file gave none) is named by its place, `place()`: its sheet's id, its cell and
/// its place in its thread (`<sheet id>!<cell>/<n>`). The GUID itself stays the file's.
pub fn comment_key(id: &str, place: impl FnOnce() -> String) -> String {
    let key = if id.is_empty() {
        format!("place/{}", place())
    } else {
        let lower = bare(id);
        if is_lower_uuid(&lower) { lower } else { format!("uid/{id}") }
    };
    kition_kdm::ObjectId::derived("Comment", &key).to_string()
}

/// The id of a thread (`thread:<id>`; the KDM state's `CommentThread` object): the KDM object id
/// ([`kition_kdm::ObjectId::derived`]) of the comment's that opened it ([`comment_key`]). A thread
/// whose opening comment was deleted keeps the id it had ([`Comment::thread`]), so the id stays as
/// long as the thread does.
pub fn thread_key(first: &str) -> String {
    kition_kdm::ObjectId::derived("CommentThread", first).to_string()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hyperlink {
    /// URL, `mailto:`, or an in-workbook location like `Sheet2!A1`.
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// The link's text as the file gives it (`display`); `None`: the cell's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// `target` is a file or address outside the workbook although it does not look like one (a
    /// relative path such as `docs/report.xlsx`, read from the file's relationships).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub external: bool,
}

impl Hyperlink {
    /// A link to `target` with a tooltip.
    pub fn new(target: String, tooltip: Option<String>) -> Hyperlink {
        Hyperlink { target, tooltip, ..Default::default() }
    }

    /// Whether `target` names something outside the workbook (written as a relationship).
    pub fn is_external(&self) -> bool {
        Self::looks_external(&self.target) || self.external
    }

    /// Whether a target looks like an address outside the workbook: a URL, `mailto:`, a UNC or
    /// `file:` path.
    pub fn looks_external(target: &str) -> bool {
        let t = target.trim();
        let lower = t.to_ascii_lowercase();
        t.contains("://") || lower.starts_with("mailto:") || t.starts_with("\\\\") || lower.starts_with("file:")
    }
}

// ---------------------------------------------------------------- drawing objects

/// How a floating object is pinned to the grid when its cells move or resize, as set in
/// Format ▸ Size and Properties ▸ Properties, stored in the file as the anchor's `editAs`:
/// `twoCell` (absent `editAs`), `oneCell` and `absolute`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnchorMode {
    /// Move and size with cells (the default; `<xdr:twoCellAnchor>`).
    #[default]
    MoveAndSize,
    /// Move but don't size with cells (`<xdr:twoCellAnchor editAs="oneCell">` / `<xdr:oneCellAnchor>`).
    MoveOnly,
    /// Don't move or size with cells (`editAs="absolute"` / `<xdr:absoluteAnchor>`).
    Absolute,
}

/// Position of a floating object: top-left cell plus offset, and size, in pixels at 96 dpi,
/// written in points as `{"from": {"cell", "dx", "dy"}, "width", "height", "mode", "oneCell"?}`
/// (the cell the object starts in and its offset there, as a form control's corners are written).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(into = "crate::forms::AnchorForm", from = "crate::forms::AnchorForm")]
pub struct Anchor {
    pub cell: CellRef,
    pub dx: f32,
    pub dy: f32,
    pub width: f32,
    pub height: f32,
    /// How the object follows its anchor cell when rows/columns move (sort, insert, delete).
    pub mode: AnchorMode,
    /// Written as a one-cell anchor (`xdr:oneCellAnchor`: the first cell and the size) while the
    /// mode is "Move but don't size"; a two-cell anchor otherwise. Additive.
    pub one_cell: bool,
}

/// A chart on a sheet: the shared stored chart (`crate::stored::Chart`, its data as
/// references into the workbook, `{"ref": "Sheet1!$B$2:$B$5"}`) beside the kit's own placement,
/// its object id and cell anchor, as a shape's shared members sit beside its anchor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chart {
    pub id: u32,
    pub anchor: Anchor,
    #[serde(flatten)]
    pub chart: stored::Chart,
}

impl std::ops::Deref for Chart {
    type Target = stored::Chart;
    fn deref(&self) -> &stored::Chart {
        &self.chart
    }
}

impl std::ops::DerefMut for Chart {
    fn deref_mut(&mut self) -> &mut stored::Chart {
        &mut self.chart
    }
}

/// The two main axes' titles and the value axis's gridlines, as the editor's chart commands set
/// them: the stored chart's `axes`, its X (category) axis and its value axis (the one layer). A
/// pie or a doughnut has no axes, and setting one there does nothing.
pub trait MainAxes {
    /// Makes the two main axes when the chart has none (not a pie or a doughnut): the X axis 1 and
    /// the value axis 2, as a described chart's are.
    fn make_main_axes(&mut self);
    /// Whether the value axis has major gridlines.
    fn gridlines(&self) -> bool;
    fn set_gridlines(&mut self, on: bool);
    /// The X (category) axis's title.
    fn x_title(&self) -> Option<&str>;
    fn set_x_title(&mut self, title: Option<String>);
    /// The value axis's title.
    fn y_title(&self) -> Option<&str>;
    fn set_y_title(&mut self, title: Option<String>);
    /// The secondary value axis (on the right, id 4, crossing its hidden category axis 3 at its
    /// end): the axis of the series that are `secondary`, kept with its scale, number format,
    /// title and gridlines. A stored axis beside the main two.
    fn secondary_axis(&self) -> Option<&stored::Axis>;
    /// The secondary value axis, made as a new one when there is none (after the main axes).
    fn secondary_axis_mut(&mut self) -> &mut stored::Axis;
    /// Leaves the chart without a secondary value axis.
    fn drop_secondary_axis(&mut self);
}

/// The secondary value axis's id, as a described chart's (`kition_office_core::chart::SECONDARY_AXIS_ID`).
pub const SECONDARY_AXIS_ID: u32 = kition_office_core::chart::SECONDARY_AXIS_ID;
/// The id of the hidden category axis the secondary value axis crosses.
pub const SECONDARY_CATEGORY_AXIS_ID: u32 = 3;

/// A new secondary value axis: on the right, crossing its category axis at its end, no gridlines.
pub fn new_secondary_axis() -> stored::Axis {
    stored::Axis {
        id: SECONDARY_AXIS_ID,
        kind: stored::AxisKind::Value,
        position: stored::AxisPos::Right,
        cross_axis: SECONDARY_CATEGORY_AXIS_ID,
        crosses: Some(stored::Crosses::Max),
        ..Default::default()
    }
}

fn secondary_index(c: &stored::Chart) -> Option<usize> {
    let main = c.main_axes();
    c.axes
        .iter()
        .enumerate()
        .position(|(i, a)| Some(i) != main.0 && Some(i) != main.1 && a.kind == stored::AxisKind::Value && a.position == stored::AxisPos::Right)
}

impl MainAxes for stored::Chart {
    fn make_main_axes(&mut self) {
        if self.axes.is_empty() && !self.kind.is_pie() {
            self.category_axis_mut();
            self.value_axis_mut();
        }
    }

    fn gridlines(&self) -> bool {
        self.value_axis().is_some_and(|a| a.major_gridlines.is_some())
    }

    fn set_gridlines(&mut self, on: bool) {
        match (on, self.main_axes().1) {
            (false, Some(i)) => self.axes[i].major_gridlines = None,
            (true, _) if !self.kind.is_pie() => {
                self.make_main_axes();
                let axis = self.value_axis_mut();
                if axis.major_gridlines.is_none() {
                    axis.major_gridlines = Some(stored::Line::default());
                }
            }
            _ => {}
        }
    }

    fn x_title(&self) -> Option<&str> {
        self.category_axis().and_then(|a| a.title.as_deref())
    }

    fn set_x_title(&mut self, title: Option<String>) {
        match self.main_axes().0 {
            Some(i) => self.axes[i].title = title,
            None if title.is_some() && !self.kind.is_pie() => {
                self.make_main_axes();
                self.category_axis_mut().title = title;
            }
            None => {}
        }
    }

    fn y_title(&self) -> Option<&str> {
        self.value_axis().and_then(|a| a.title.as_deref())
    }

    fn set_y_title(&mut self, title: Option<String>) {
        match self.main_axes().1 {
            Some(i) => self.axes[i].title = title,
            None if title.is_some() && !self.kind.is_pie() => {
                self.make_main_axes();
                self.value_axis_mut().title = title;
            }
            None => {}
        }
    }

    fn secondary_axis(&self) -> Option<&stored::Axis> {
        secondary_index(self).map(|i| &self.axes[i])
    }

    fn secondary_axis_mut(&mut self) -> &mut stored::Axis {
        self.make_main_axes();
        let i = match secondary_index(self) {
            Some(i) => i,
            None => {
                self.axes.push(new_secondary_axis());
                self.axes.len() - 1
            }
        };
        &mut self.axes[i]
    }

    fn drop_secondary_axis(&mut self) {
        if let Some(i) = secondary_index(self) {
            self.axes.remove(i);
        }
    }
}

impl Chart {
    /// Every reference its series' data hold: names, values, categories, X values, sizes and
    /// custom error amounts (not the chart's `source`).
    pub fn series_refs_mut(&mut self) -> Vec<&mut String> {
        series_refs(&mut self.chart.series)
    }

    /// Every reference it holds: its series' data and its `source`.
    pub fn refs_mut(&mut self) -> Vec<&mut String> {
        let stored::Chart { series, source, .. } = &mut self.chart;
        let mut out = series_refs(series);
        out.extend(source.as_mut().map(|r| &mut r.formula));
        out
    }
}

/// Every reference the data of `series` hold.
pub fn series_refs(series: &mut [stored::Series]) -> Vec<&mut String> {
    let mut out = Vec::new();
    for s in series {
        let stored::Series { name, values, categories, x_values, sizes, error_bars, x_error_bars, .. } = s;
        if let stored::SeriesName::Ref(r) = name {
            out.push(&mut r.formula);
        }
        for d in [Some(values), x_values.as_mut(), sizes.as_mut()].into_iter().flatten() {
            if let stored::NumberData::Ref(r) = d {
                out.push(&mut r.formula);
            }
        }
        if let Some(r) = categories {
            out.push(&mut r.formula);
        }
        for e in [error_bars.as_mut(), x_error_bars.as_mut()].into_iter().flatten() {
            for d in [e.plus.as_mut(), e.minus.as_mut()].into_iter().flatten() {
                if let stored::NumberData::Ref(r) = d {
                    out.push(&mut r.formula);
                }
            }
        }
    }
    out
}

/// What a chart, or one of its series, is drawn and written as: the shared chart type
/// (`kition_office_core::chart::ChartKind`) with a scatter chart's lines (its `scatterStyle`)
/// and the types the description names by their element (`{"other": "bubbleChart"}`) told
/// apart, and a combination (a series of another type, or on the secondary axis). Worked out from
/// the stored chart; never stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Plot {
    #[default]
    Column,
    StackedColumn,
    PercentColumn,
    Bar,
    StackedBar,
    PercentBar,
    Line,
    LineMarkers,
    StackedLine,
    PercentLine,
    Area,
    StackedArea,
    PercentArea,
    Pie,
    Doughnut,
    /// Markers only.
    Scatter,
    /// Points joined by lines (`scatterStyle` `lineMarker`, `line`, `smooth`, `smoothMarker`).
    ScatterLines,
    Bubble,
    Radar,
    Histogram,
    Waterfall,
    Funnel,
    Treemap,
    Sunburst,
    BoxWhisker,
    Stock,
    /// Series of several types, or some on the secondary value axis.
    Combo,
}

/// The scatter styles that join the points.
const SCATTER_LINES: [&str; 4] = ["lineMarker", "line", "smooth", "smoothMarker"];

impl Plot {
    /// Every plot.
    pub const ALL: [Plot; 27] = [
        Plot::Column,
        Plot::StackedColumn,
        Plot::PercentColumn,
        Plot::Bar,
        Plot::StackedBar,
        Plot::PercentBar,
        Plot::Line,
        Plot::LineMarkers,
        Plot::StackedLine,
        Plot::PercentLine,
        Plot::Pie,
        Plot::Doughnut,
        Plot::Area,
        Plot::StackedArea,
        Plot::PercentArea,
        Plot::Scatter,
        Plot::ScatterLines,
        Plot::Bubble,
        Plot::Radar,
        Plot::Histogram,
        Plot::Waterfall,
        Plot::Funnel,
        Plot::Treemap,
        Plot::Sunburst,
        Plot::BoxWhisker,
        Plot::Stock,
        Plot::Combo,
    ];

    /// The plot of a shared type and grouping, a scatter chart's lines told by its scatter style.
    /// An element the kit does not draw is drawn as columns.
    pub fn of_kind(kind: &ChartKind, grouping: Grouping, scatter_style: Option<&str>) -> Plot {
        match (kind, grouping) {
            (ChartKind::Column, Grouping::Clustered) => Plot::Column,
            (ChartKind::Column, Grouping::Stacked) => Plot::StackedColumn,
            (ChartKind::Column, Grouping::PercentStacked) => Plot::PercentColumn,
            (ChartKind::Bar, Grouping::Clustered) => Plot::Bar,
            (ChartKind::Bar, Grouping::Stacked) => Plot::StackedBar,
            (ChartKind::Bar, Grouping::PercentStacked) => Plot::PercentBar,
            (ChartKind::Line, Grouping::Clustered) => Plot::Line,
            (ChartKind::Line, Grouping::Stacked) => Plot::StackedLine,
            (ChartKind::Line, Grouping::PercentStacked) => Plot::PercentLine,
            (ChartKind::LineMarkers, _) => Plot::LineMarkers,
            (ChartKind::Area, Grouping::Clustered) => Plot::Area,
            (ChartKind::Area, Grouping::Stacked) => Plot::StackedArea,
            (ChartKind::Area, Grouping::PercentStacked) => Plot::PercentArea,
            (ChartKind::Pie, _) => Plot::Pie,
            (ChartKind::Doughnut, _) => Plot::Doughnut,
            (ChartKind::Scatter, _) if scatter_style.is_some_and(|s| SCATTER_LINES.contains(&s)) => Plot::ScatterLines,
            (ChartKind::Scatter, _) => Plot::Scatter,
            (ChartKind::Radar, _) => Plot::Radar,
            (ChartKind::Other(element), _) => match element.as_str() {
                "bubbleChart" => Plot::Bubble,
                "stockChart" => Plot::Stock,
                "clusteredColumn" | "paretoLine" => Plot::Histogram,
                "waterfall" => Plot::Waterfall,
                "funnel" => Plot::Funnel,
                "treemap" => Plot::Treemap,
                "sunburst" => Plot::Sunburst,
                "boxWhisker" => Plot::BoxWhisker,
                _ => Plot::Column,
            },
        }
    }

    /// The chart's plot: a combination when a series has a type of its own or sits on the
    /// secondary axis, else its type's.
    pub fn of(chart: &stored::Chart) -> Plot {
        if is_combination(chart) { Plot::Combo } else { Plot::of_kind(&chart.kind, chart.grouping, chart.scatter_style.as_deref()) }
    }

    /// Series `s`'s plot: its own type, else the chart's.
    pub fn of_series(chart: &stored::Chart, s: &stored::Series) -> Plot {
        Plot::of_kind(s.kind.as_ref().unwrap_or(&chart.kind), chart.grouping_of(s), chart.scatter_style.as_deref())
    }

    /// The shared type and grouping it is stored as (a combination: clustered columns, its
    /// series' own types beside).
    pub fn kind(self) -> (ChartKind, Grouping) {
        let other = |e: &str| (ChartKind::Other(e.into()), Grouping::Clustered);
        let plain = |k: ChartKind| (k, Grouping::Clustered);
        match self {
            Plot::Column | Plot::Combo => plain(ChartKind::Column),
            Plot::StackedColumn => (ChartKind::Column, Grouping::Stacked),
            Plot::PercentColumn => (ChartKind::Column, Grouping::PercentStacked),
            Plot::Bar => plain(ChartKind::Bar),
            Plot::StackedBar => (ChartKind::Bar, Grouping::Stacked),
            Plot::PercentBar => (ChartKind::Bar, Grouping::PercentStacked),
            Plot::Line => plain(ChartKind::Line),
            Plot::LineMarkers => plain(ChartKind::LineMarkers),
            Plot::StackedLine => (ChartKind::Line, Grouping::Stacked),
            Plot::PercentLine => (ChartKind::Line, Grouping::PercentStacked),
            Plot::Area => plain(ChartKind::Area),
            Plot::StackedArea => (ChartKind::Area, Grouping::Stacked),
            Plot::PercentArea => (ChartKind::Area, Grouping::PercentStacked),
            Plot::Pie => plain(ChartKind::Pie),
            Plot::Doughnut => plain(ChartKind::Doughnut),
            Plot::Scatter | Plot::ScatterLines => plain(ChartKind::Scatter),
            Plot::Radar => plain(ChartKind::Radar),
            Plot::Bubble => other("bubbleChart"),
            Plot::Stock => other("stockChart"),
            Plot::Histogram => other("clusteredColumn"),
            Plot::Waterfall => other("waterfall"),
            Plot::Funnel => other("funnel"),
            Plot::Treemap => other("treemap"),
            Plot::Sunburst => other("sunburst"),
            Plot::BoxWhisker => other("boxWhisker"),
        }
    }

    /// The scatter style it is stored with: lines joining a scatter chart's points.
    pub fn scatter_style(self) -> Option<&'static str> {
        (self == Plot::ScatterLines).then_some("lineMarker")
    }

    /// Sets `chart`'s type to this plot (its type, grouping and scatter style; a combination
    /// keeps its series' own types).
    pub fn set(self, chart: &mut stored::Chart) {
        let (kind, grouping) = self.kind();
        chart.kind = kind;
        chart.grouping = grouping;
        chart.scatter_style = self.scatter_style().map(str::to_string);
    }

    /// A pie or a doughnut.
    pub fn is_pie(self) -> bool {
        matches!(self, Plot::Pie | Plot::Doughnut)
    }

    /// Bars, which lie across the chart: their categories are on its left and their values along its bottom.
    pub fn is_bar(self) -> bool {
        matches!(self, Plot::Bar | Plot::StackedBar | Plot::PercentBar)
    }

    /// Its points on numeric X values (scatter, bubble).
    pub fn is_xy(self) -> bool {
        matches!(self, Plot::Scatter | Plot::ScatterLines | Plot::Bubble)
    }
}

/// Whether a chart is a combination: a series has a type or grouping other than the chart's, or sits
/// on the secondary value axis.
pub fn is_combination(chart: &stored::Chart) -> bool {
    chart.series.iter().any(|s| s.secondary || !follows_chart(chart, s))
}

/// The grouping of the columns or bars a chart's `overlap` is for: its first series of them on the
/// main axes, else on the others. Columns of another grouping beside them overlap as their own does.
pub fn overlap_grouping(chart: &stored::Chart) -> Option<Grouping> {
    let (main, others): (Vec<_>, Vec<_>) = chart.series.iter().partition(|s| !s.secondary);
    main.into_iter()
        .chain(others)
        .map(|s| Plot::of_series(chart, s).kind())
        .find_map(|(kind, g)| matches!(kind, ChartKind::Column | ChartKind::Bar).then_some(g))
}

/// Whether series `s` is drawn as the chart's own type: it has no type of its own, or the chart's.
pub fn follows_chart(chart: &stored::Chart, s: &stored::Series) -> bool {
    s.kind.as_ref().is_none_or(|k| *k == chart.kind) && chart.grouping_of(s) == chart.grouping
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    pub id: u32,
    pub anchor: Anchor,
    /// Encoded bytes (PNG/JPEG), base64 in JSON.
    #[serde(with = "crate::b64")]
    pub data: SharedBytes,
    /// The reference the bytes are stored under while they are not here ([`crate::CellPicture::awaited`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awaited: Option<AssetRef>,
    pub mime: String,
    pub alt: String,
    /// The picture's extensions as written (`a:blip/a:extLst` items, such as a hint not to
    /// compress it), written back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blip_ext: Option<String>,
    /// The part of the picture shown, `[left, top, right, bottom]` as fractions cut from each
    /// edge (the shared office picture's crop, `crate::stored::Crop`); none cut is
    /// left out.
    #[serde(default, skip_serializing_if = "crate::forms::is_no_crop", with = "crate::stored::ratio_sides")]
    pub crop: crate::stored::Crop,
    /// Brightness, contrast, recolouring (`crate::stored::PictureAdjust`); none is left
    /// out.
    #[serde(default, skip_serializing_if = "crate::stored::PictureAdjust::is_identity")]
    pub adjust: crate::stored::PictureAdjust,
}

impl Image {
    /// Which picture this is ([`crate::CellPicture::media`]).
    pub fn media(&self) -> String {
        crate::cell::media_of(&self.data, self.awaited.as_ref())
    }
}

/// What a drawing shape is, in the words `drawing.describe` reports (`KitDrawing` DR3); which
/// outline it has is its geometry (`Shape::geom`, a preset by name or custom paths), not its kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShapeKind {
    /// A shape: its outline is its geometry.
    #[default]
    Shape,
    /// A text box (`xdr:cNvSpPr txBox`): no fill or outline of its own unless given one, its text
    /// at its top.
    TextBox,
    /// An icon from Kition Sheet's own icon set (the kit's own word, not a drawing object);
    /// `Shape::text` holds the icon name, its fill its colour.
    Icon,
    /// Ink (`KitDrawing` 1.2): its strokes are `Shape::ink`.
    Ink,
}

/// A drawing shape on a sheet: the shared drawing object's members (`crate::stored`:
/// `fill`, `line`, `effects`, `geom`, and the frame's rotation in degrees and flips) beside the
/// kit's own cell anchor (`anchor`, which also holds its size), its text, its groups, a connector's
/// glued ends and the text body and style references kept as the file wrote them.
///
/// Members ending in `Kept` hold what the `.xlsx` needs to write the shape back as it was read
/// and the shared value cannot say; each is written only when it differs from what the shared
/// value would write, used only for writing the file back while that value is unchanged, dropped
/// when the value is edited, and never read by an editor or an agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    pub id: u32,
    #[serde(default)]
    pub kind: ShapeKind,
    pub anchor: Anchor,
    /// Its outline: a DrawingML preset with its adjust values by guide name, or custom paths
    /// (with the file's `a:custGeom` kept as `source`); left out: a plain rectangle.
    #[serde(default, skip_serializing_if = "is_plain_rect")]
    pub geometry: stored::Geom,
    /// How its outline is filled; left out: not filled.
    #[serde(default = "no_fill", skip_serializing_if = "stored::Fill::is_none")]
    pub fill: stored::Fill,
    /// Its pen (`a:ln`): paint, width in points, dash, cap, join, arrowheads; left out: none set.
    #[serde(default, skip_serializing_if = "stored::Line::is_empty")]
    pub stroke: stored::Line,
    /// Shadows, glow, soft edges, kept 3-D settings; left out: none.
    #[serde(default, skip_serializing_if = "no_effects")]
    pub effects: stored::Effects,
    /// Its text (`KitDrawing` text, `crate::stored::TextBody`): the frame, the
    /// paragraphs and their runs, its runs kept in one form (`crate::shape_text::normalize`). An
    /// icon's text is its name, one plain paragraph. Left out: no text.
    #[serde(default, skip_serializing_if = "no_text")]
    pub text: stored::TextBody,
    /// An ink shape's strokes (`KitDrawing` 1.2, `kition_office_core::ink::InkStroke`): points in
    /// points from the shape's top-left corner, pressure 0 to 1, width in points.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ink: Vec<InkStroke>,
    /// The groups (`xdr:grpSp`) the shape is a member of, outermost first: each a key the
    /// members of one group share on their sheet. A member keeps its own place (`anchor`) on the
    /// sheet; the group is written around its members.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<u32>,
    /// Rotation clockwise in degrees, 0 to 360 (the shared frame's `rot`), about the centre.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub rotation: f64,
    /// Mirrored left to right (the shared frame's `flipH`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_h: bool,
    /// Mirrored top to bottom (the shared frame's `flipV`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_v: bool,
    /// A connector's glued ends (`xdr:cxnSp`: `a:stCxn`, `a:endCxn`): the shapes' ids and their
    /// connection sites; the connector follows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<ShapeConnection>,
    /// The text body as the file wrote it (`xdr:txBody`), when the `.xlsx` writer would write
    /// `text` otherwise (another attribute order, members the shared text does not hold): written
    /// back while reading it still gives `text`, dropped when the text is edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_kept: Option<String>,
    /// The shape's style references (`xdr:style`: theme line, fill, effect and font), as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_refs: Option<String>,
    /// The preset's adjust guides as the file wrote them (`a:prstGeom/a:avLst`), in its order and
    /// with formulas other than `val N`, when `geom`'s `adjust` does not write them back so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjust_kept: Vec<GuideKept>,
    /// How the file wrote the fill's gradient where the shared gradient has one state for two
    /// spellings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient_kept: Option<GradientKept>,
    /// The same for a gradient painting the pen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_gradient_kept: Option<GradientKept>,
}

impl Default for Shape {
    fn default() -> Self {
        Shape {
            id: 0,
            kind: ShapeKind::Shape,
            anchor: Anchor::default(),
            geometry: stored::Geom::default(),
            fill: stored::Fill::None,
            stroke: stored::Line::default(),
            effects: stored::Effects::default(),
            text: stored::TextBody::default(),
            ink: Vec::new(),
            groups: Vec::new(),
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            connection: None,
            text_kept: None,
            style_refs: None,
            adjust_kept: Vec::new(),
            gradient_kept: None,
            stroke_gradient_kept: None,
        }
    }
}

impl Shape {
    /// The preset outline's name; `None` for custom geometry.
    pub fn preset(&self) -> Option<&str> {
        self.geometry.preset_name()
    }

    /// Whether its outline is a line (`line`, a straight, bent or curved connector).
    pub fn is_line(&self) -> bool {
        self.preset().is_some_and(kition_office_core::connect::is_line_preset)
    }

    /// The text new text of this shape starts from: its own, or, for a shape (not a text box)
    /// without text, the kit's look for a shape's text, stored so that it says how it is drawn
    /// (and the `.xlsx` says it too): in the middle of the box, each paragraph centred. A shape's
    /// text that leaves its anchor or alignment out is drawn by DrawingML's defaults (top, left).
    pub fn kit_text(&self) -> stored::TextBody {
        if self.kind != ShapeKind::Shape || self.text != stored::TextBody::default() {
            return self.text.clone();
        }
        stored::TextBody {
            paragraphs: vec![stored::Paragraph {
                props: stored::ParaProps { align: Some(stored::Align::Center), ..stored::ParaProps::default() },
                ..stored::Paragraph::default()
            }],
            vertical_align: Some(stored::VerticalAlign::Center),
            ..stored::TextBody::default()
        }
    }

    /// Puts plain `text` into the shape (`crate::shape_text::retext` of [`Shape::kit_text`]: kept
    /// characters keep their looks) and drops the file's text body.
    pub fn set_text(&mut self, text: &str) {
        if text.is_empty() && self.text == stored::TextBody::default() {
            return;
        }
        self.text = crate::shape_text::retext(&self.kit_text(), text);
        self.text_kept = None;
    }

    /// Drops the kept members whose value is gone (a gradient's spelling once the fill is no
    /// longer a gradient, the file's guides once the outline is no longer a preset), after an
    /// edit that replaced the value.
    pub fn drop_stale_kept(&mut self) {
        if !matches!(self.fill, stored::Fill::Gradient(_)) {
            self.gradient_kept = None;
        }
        if !matches!(self.stroke.fill, Some(stored::Fill::Gradient(_))) {
            self.stroke_gradient_kept = None;
        }
        if !matches!(self.geometry, stored::Geom::Preset { .. }) {
            self.adjust_kept.clear();
        }
    }
}

fn no_text(t: &stored::TextBody) -> bool {
    *t == stored::TextBody::default()
}

fn no_fill() -> stored::Fill {
    stored::Fill::None
}

fn is_plain_rect(g: &stored::Geom) -> bool {
    *g == stored::Geom::default()
}

fn no_effects(e: &stored::Effects) -> bool {
    *e == stored::Effects::default()
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// One adjust guide as a file wrote it (`a:gd`): its name and formula.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideKept {
    pub name: String,
    pub fmla: String,
}

/// How a file wrote a gradient's two attributes whose absence the shared gradient does not keep:
/// the `.xlsx` writer writes `rotWithShape` and a linear gradient's `scaled` always, so these say
/// where the file left them out. Each is used only while the gradient still holds the value the
/// absent attribute means (`rotateWithShape` true, `scaled` false).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientKept {
    /// The file left `rotWithShape` out.
    #[serde(default, skip_serializing_if = "is_false")]
    pub rot_with_shape_absent: bool,
    /// The file left `a:lin@scaled` out.
    #[serde(default, skip_serializing_if = "is_false")]
    pub scaled_absent: bool,
}

impl GradientKept {
    /// `None` when nothing is kept.
    pub fn some(self) -> Option<GradientKept> {
        (self != GradientKept::default()).then_some(self)
    }
}

/// A connector's glued ends.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShapeConnection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<ConnectionEnd>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<ConnectionEnd>,
}

/// One glued end: the shape's id and its connection site (an index into its geometry's sites).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionEnd {
    pub id: u32,
    pub site: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SparklineKind {
    #[default]
    Line,
    Column,
    WinLoss,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sparkline {
    pub cell: CellRef,
    pub source: String,
    pub kind: SparklineKind,
    #[serde(default, skip_serializing_if = "Color::is_auto")]
    pub color: Color,
    pub markers: bool,
}

// ---------------------------------------------------------------- filter & sort

/// A filter's criterion for one column, written with its `kind`: `{"kind": "values", "values",
/// "blanks"}`, `{"kind": "custom", "operator", "value", "secondOperator"?, "secondValue"?, "and"}`, `{"kind": "top",
/// "bottom", "percent", "count"}`, `{"kind": "average", "above"}`, `{"kind": "fillColor",
/// "color"}`, `{"kind": "fontColor", "color"}`, `{"kind": "dates", "dates", "values", "blanks"}`,
/// `{"kind": "timePeriod", "period"}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "crate::forms::CriterionForm", from = "crate::forms::CriterionForm")]
pub enum FilterCriterion {
    /// Show rows whose display text is one of these (case-insensitive); `blanks` includes empty.
    Values {
        values: Vec<String>,
        blanks: bool,
    },
    /// Custom: one or two comparisons (`operator` like `>=`, `=*abc*`), joined by and/or.
    Custom {
        a: (String, String),
        b: Option<(String, String)>,
        and: bool,
    },
    /// The highest (or lowest) values: `count` of them, or with `percent` the share `count` of
    /// them as a ratio, 0 to 1 (0.1 for the top 10%).
    Top10 {
        bottom: bool,
        percent: bool,
        count: f64,
    },
    AboveAverage(bool),
    FillColor(Color),
    FontColor(Color),
    /// Show rows whose date is in one of `dates`, or whose text is one of `values`, as
    /// [`FilterCriterion::Values`] takes them; `blanks` includes empty. A text that a date shows and
    /// another value of the column too is that of what is no date there: the date is one of `dates`.
    Dates {
        dates: Vec<crate::filter_dates::DateSpan>,
        values: Vec<String>,
        blanks: bool,
    },
    /// Show rows whose date is in the period, on the day the filter is applied.
    TimePeriod(crate::filter_dates::DatePeriod),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoFilter {
    pub range: RangeRef,
    /// Column offset within `range` → criterion; written `[{"column", "criterion"}]`.
    #[serde(with = "crate::forms::column_criteria")]
    pub criteria: Vec<(u32, FilterCriterion)>,
    /// Attributes another application gave the filter (its own namespace), kept as written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<ForeignAttr>,
}

/// An attribute of another application's vocabulary, kept as written: its prefixed name, its
/// namespace and its value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForeignAttr {
    pub name: String,
    pub ns: String,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintSettings {
    pub orientation: Orientation,
    /// Paper size name (`Letter`, `A4`, `Legal`…).
    pub paper: String,
    /// Margins in inches: left, right, top, bottom, header, footer (written in points).
    #[serde(with = "crate::forms::inch_pt")]
    pub margins: [f32; 6],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print_area: Option<RangeRef>,
    /// The other blocks of the print area, which has several in some files. They stay with it until
    /// another area is set, and print after it, each on pages of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_print_areas: Vec<RangeRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_rows: Option<(u32, u32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_cols: Option<(u32, u32)>,
    /// Percent scale (written as a fraction, 1 being 100%), or fit to pages (wide, tall).
    #[serde(with = "crate::forms::percent_fraction")]
    pub scale: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_to: Option<(u16, u16)>,
    pub gridlines: bool,
    pub headings: bool,
    pub center_h: bool,
    pub center_v: bool,
    pub header: String,
    pub footer: String,
    pub row_breaks: Vec<u32>,
    pub col_breaks: Vec<u32>,
}

impl PrintSettings {
    /// Every block of the print area.
    pub fn print_areas(&self) -> Vec<RangeRef> {
        self.print_area.iter().chain(&self.other_print_areas).copied().collect()
    }
    /// The print area is `areas`, none where there are none.
    pub fn set_print_areas(&mut self, areas: impl IntoIterator<Item = RangeRef>) {
        let mut areas = areas.into_iter();
        self.print_area = areas.next();
        self.other_print_areas = areas.collect();
    }
}

impl Default for PrintSettings {
    fn default() -> Self {
        PrintSettings {
            orientation: Orientation::Portrait,
            // A sheet prints on A4 unless it says otherwise.
            paper: "A4".into(),
            margins: [0.7, 0.7, 0.75, 0.75, 0.3, 0.3],
            print_area: None,
            other_print_areas: Vec::new(),
            title_rows: None,
            title_cols: None,
            scale: 100,
            fit_to: None,
            gridlines: false,
            headings: false,
            center_h: false,
            center_v: false,
            header: String::new(),
            footer: String::new(),
            row_breaks: vec![],
            col_breaks: vec![],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetProtection {
    /// Hash of the password, never the password itself: [`password_hash`] of one set here, the
    /// file's own 16 bits of one read from a file, and for one a file holds in a newer form the
    /// hash of that form ([`crate::SheetKept::password`]), which the sheet keeps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_hash: Option<u64>,
    pub select_locked: bool,
    pub select_unlocked: bool,
    pub format_cells: bool,
    pub format_columns: bool,
    pub format_rows: bool,
    pub insert_columns: bool,
    pub insert_rows: bool,
    pub delete_columns: bool,
    pub delete_rows: bool,
    pub sort: bool,
    #[serde(rename = "autoFilter")]
    pub autofilter: bool,
}

/// Simple non-cryptographic password hash for sheet protection (protection is a
/// convenience, not security). Its low 16 bits are [`file_password_hash`], which a file holds;
/// [`is_password_of`] checks one.
pub fn password_hash(pw: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325 ^ 0x5348_4545_5443;
    for b in pw.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    (h & !0xFFFF) | u64::from(file_password_hash(pw))
}

/// Whether `given` is the password of `hash`, a protection's [`SheetProtection::password_hash`]: by
/// the 16 bits alone for one read from a file, else by the bits above them, which every version of
/// Kition Sheet makes alike.
pub fn is_password_of(hash: u64, given: &str) -> bool {
    if hash <= 0xFFFF { u64::from(file_password_hash(given)) == hash } else { password_hash(given) >> 16 == hash >> 16 }
}

/// The 16-bit hash by which a workbook file holds a protection's password (`password`), for any
/// reader to check.
pub fn file_password_hash(pw: &str) -> u16 {
    let turned = |h: u16| ((h >> 14) & 1) | ((h << 1) & 0x7FFF);
    let units: Vec<u16> = pw.encode_utf16().collect();
    let h = units.iter().rev().fold(0u16, |h, unit| {
        let [low, high] = unit.to_le_bytes();
        turned(h ^ u16::from(if low == 0 { high } else { low }))
    });
    h ^ (units.len() as u16) ^ 0xCE4B
}

/// Outline grouping info for a row or column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineInfo {
    /// Size in pixels at 96 dpi (written in points); `None` = default (rows auto-fit to content).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::forms::opt_px_pt")]
    pub size: Option<f32>,
    pub hidden: bool,
    /// A filter hid the row, not a person: SUBTOTAL leaves it out with every function number. Only
    /// where it is hidden.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub filtered: bool,
    /// Outline level, 0 to 7 (written `outlineLevel`).
    #[serde(rename = "outlineLevel")]
    pub outline: u8,
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::style::StyleId>,
    /// The size was set by the user (rows): automatic heights follow the content (written
    /// `sizeSet`).
    #[serde(default, rename = "sizeSet")]
    pub custom: bool,
}

// ---------------------------------------------------------------- pivot tables

/// How a pivot table lays out its row fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotLayout {
    /// All row fields in one column, inner items indented ("Row Labels" header).
    #[default]
    Compact,
    /// One column per row field; each item on its own row.
    Outline,
    /// One column per row field; inner items start on their parent's row, totals below.
    Tabular,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotSort {
    #[default]
    Asc,
    Desc,
    /// Source order (first appearance).
    None,
}

/// Grouping of a date field (values are date serials).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotDateGroup {
    #[default]
    None,
    Years,
    Quarters,
    Months,
    Days,
}

/// A field placed in the Rows or Columns area.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PivotField {
    /// Source column header name.
    #[serde(rename = "sourceColumn")]
    pub source_col: String,
    pub sort: PivotSort,
    #[serde(rename = "dateGrouping")]
    pub date_group: PivotDateGroup,
    /// Item labels whose detail is hidden (collapsed).
    pub collapsed_items: Vec<String>,
}

/// Summarize-values-by function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotFunc {
    #[default]
    Sum,
    Count,
    Average,
    Max,
    Min,
    Product,
    CountNumbers,
    StdDev,
    StdDevP,
    Var,
    VarP,
}

/// Show-values-as transform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotShowAs {
    #[default]
    Normal,
    PercentOfGrandTotal,
    PercentOfColumnTotal,
    PercentOfRowTotal,
    /// Running total in the first row field.
    RunningTotal,
    /// Rank largest to smallest among sibling row items.
    Rank,
}

/// A field in the Values area.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PivotValue {
    #[serde(rename = "sourceColumn")]
    pub source_col: String,
    #[serde(rename = "function")]
    pub func: PivotFunc,
    /// Caption, e.g. "Sum of Sales".
    pub name: String,
    pub show_as: PivotShowAs,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
}

/// A report filter (or, for a field also in Rows/Columns, its hidden-items filter).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PivotFilter {
    #[serde(rename = "sourceColumn")]
    pub source_col: String,
    /// Item labels shown; `None` = all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<Vec<String>>,
}

/// A pivot table: its definition plus where its output was last written. The output itself is
/// static cell values and styles on the sheet, rewritten on every refresh.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PivotTable {
    pub id: u32,
    pub name: String,
    /// Source: range formula text (`Sheet1!$A$1:$E$200`), a table name or a defined name.
    pub source: String,
    /// Top-left of the output body on the pivot's sheet; written `at`, the name the kit gives an
    /// object's top-left cell.
    #[serde(rename = "at")]
    pub anchor: CellRef,
    pub rows: Vec<PivotField>,
    pub columns: Vec<PivotField>,
    pub values: Vec<PivotValue>,
    pub filters: Vec<PivotFilter>,
    pub layout: PivotLayout,
    /// Grand total for each row (the "Grand Total" column), ("On for Rows").
    pub grand_totals_rows: bool,
    /// Grand total for each column (the "Grand Total" row), ("On for Columns").
    #[serde(rename = "grandTotalsColumns")]
    pub grand_totals_cols: bool,
    pub subtotals: bool,
    /// Subtotals at the top of each group (Compact/Outline); otherwise below it.
    pub subtotals_top: bool,
    pub style: String,
    pub show_headers: bool,
    /// Area written by the last refresh.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_range: Option<RangeRef>,
}

impl Default for PivotTable {
    fn default() -> Self {
        PivotTable {
            id: 0,
            name: "Pivot table 1".into(),
            source: String::new(),
            anchor: CellRef::default(),
            rows: vec![],
            columns: vec![],
            values: vec![],
            filters: vec![],
            layout: PivotLayout::Compact,
            grand_totals_rows: true,
            grand_totals_cols: true,
            subtotals: true,
            subtotals_top: true,
            style: "PivotStyleLight16".into(),
            show_headers: true,
            last_range: None,
        }
    }
}
