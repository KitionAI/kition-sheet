//! The notes of a sheet written over the file's ([`crate::over`]): one that nobody changed is as the
//! file has it, with its box, and only the others are this kit's.
//!
//! A note is told by its cell, and one whose cell moved by what it says. The part with the boxes is
//! VML, which need not be well-formed XML, so it is handled as text, as [`crate::controls`] does.

use std::collections::{HashMap, HashSet};

use kition_office_core::merge::{Tag, elements_in};
use kition_sheet_core::CellRef;
use kition_sheet_model::NoteShape;

use crate::controls::{attr, note_shapes, raw_elements};

/// What the ids of the notes that answer to threads are named in, and the attribute that lets a reader
/// pass over such names.
const IDS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2014/revision";
const PASSED_OVER: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// The cell of each note there is now, and the one it was on, if it is one of those there were.
pub(crate) type Moved = Vec<(CellRef, Option<CellRef>)>;

struct Notes<'a> {
    text: &'a str,
    authors: Tag<'a>,
    list: Tag<'a>,
    /// The names, as they are written.
    names: Vec<&'a str>,
    notes: Vec<Note<'a>>,
}

struct Note<'a> {
    cell: CellRef,
    author: &'a str,
    tag: Tag<'a>,
}

impl<'a> Notes<'a> {
    fn of(text: &'a str) -> Option<Notes<'a>> {
        let root = elements_in(text, 0..text.len()).into_iter().find(|tag| tag.name == "comments")?;
        let inside = elements_in(text, root.inside());
        let one = |name: &str| inside.iter().find(|tag| tag.name == name).copied();
        let (authors, list) = (one("authors")?, one("commentList")?);
        let names: Vec<&str> =
            elements_in(text, authors.inside()).iter().filter(|tag| tag.name == "author").filter_map(|tag| text.get(tag.inside())).collect();
        let note = |tag: Tag<'a>| {
            let author = tag.attribute("authorId").and_then(|at| names.get(at.trim().parse::<usize>().ok()?)).copied().unwrap_or_default();
            Some(Note { cell: CellRef::parse(tag.attribute("ref")?)?, author, tag })
        };
        let notes = elements_in(text, list.inside()).into_iter().filter(|tag| tag.name == "comment").map(note).collect::<Option<Vec<_>>>()?;
        let each_once = notes.iter().map(|note| note.cell).collect::<HashSet<_>>().len() == notes.len();
        each_once.then_some(Notes { text, authors, list, names, notes })
    }
    /// The start tag of a list, as it is written, for what comes into it.
    fn start(&self, tag: &Tag<'a>) -> Option<String> {
        let start = self.text.get(tag.whole().start..tag.inside().start)?;
        Some(start.strip_suffix("/>").map_or_else(|| start.to_owned(), |start| format!("{start}>")))
    }
    /// What a note says, wherever it is.
    fn says(&self, note: &Note<'a>) -> (&'a str, Option<&'a str>, &'a str) {
        (note.author, note.tag.attribute("xr:uid"), self.text.get(note.tag.inside()).unwrap_or_default())
    }
    /// A note as it is written, on `cell` and by the author of this number.
    fn said(&self, note: &Note<'a>, cell: CellRef, author: usize) -> String {
        let from = note.tag.whole().start;
        let mut said = self.text.get(note.tag.whole()).unwrap_or_default().to_owned();
        let mut instead = [("ref", cell.a1()), ("authorId", author.to_string())].map(|(name, new)| (note.tag.attribute(name), new));
        instead.sort_by_key(|(own, _)| std::cmp::Reverse(own.map(|own| own.as_ptr() as usize)));
        for (own, new) in instead {
            if let Some(own) = own {
                let at = own.as_ptr() as usize - self.text.as_ptr() as usize - from;
                said.replace_range(at..at + own.len(), &new);
            }
        }
        said
    }
}

/// The part with the notes of the file, the first of `texts`, with what differs between this kit's
/// writing of them as they were read and as they are; and where each of them was. `None` where the
/// part is one this kit does not know its way in.
pub(crate) fn notes(texts: [&str; 3]) -> Option<(String, Moved)> {
    let [theirs, was, is] = [Notes::of(texts[0])?, Notes::of(texts[1])?, Notes::of(texts[2])?];
    let own: HashMap<CellRef, &Note<'_>> = theirs.notes.iter().map(|note| (note.cell, note)).collect();
    let mut left: Vec<&Note<'_>> = was.notes.iter().collect();
    let mut known: Vec<Option<CellRef>> = vec![None; is.notes.len()];
    for in_place in [true, false] {
        for (note, known) in is.notes.iter().zip(&mut known).filter(|(_, known)| known.is_none()) {
            let same = |one: &&Note<'_>| (!in_place || one.cell == note.cell) && was.says(one) == is.says(note);
            *known = left.iter().position(same).map(|at| left.remove(at).cell);
        }
    }
    let mut names = theirs.names.clone();
    let mut list = String::new();
    for (note, known) in is.notes.iter().zip(&known) {
        let author = names.iter().position(|name| *name == note.author).unwrap_or_else(|| {
            names.push(note.author);
            names.len() - 1
        });
        let said = match known.and_then(|cell| own.get(&cell)) {
            Some(own) => theirs.said(own, note.cell, names.iter().position(|name| *name == own.author).unwrap_or(author)),
            None => is.said(note, note.cell, author),
        };
        list.push_str(&said);
    }
    let root = elements_in(theirs.text, 0..theirs.text.len()).into_iter().find(|tag| tag.name == "comments")?;
    let head = root.whole().start..root.inside().start;
    let (told, holds) = (theirs.text.get(head.clone())?, theirs.start(&theirs.list)?);
    let more: String = names.iter().skip(theirs.names.len()).map(|name| format!("<author>{name}</author>")).collect();
    let mut text = theirs.text.to_owned();
    let mut pieces = vec![
        (theirs.authors.whole(), format!("{}{}{more}</authors>", theirs.start(&theirs.authors)?, theirs.text.get(theirs.authors.inside())?)),
        (theirs.list.whole(), format!("{holds}{list}</commentList>")),
    ];
    // A note that answers to a thread has an id of a name the file may not know yet, or for another thing.
    if list.contains(" xr:uid=") {
        match theirs.list.attribute("xmlns:xr").or(root.attribute("xmlns:xr")) {
            Some(IDS) => {}
            Some(_) => return None,
            None => pieces.push((head, knowing_ids(told, &root)?)),
        }
    }
    pieces.sort_by_key(|(place, _)| std::cmp::Reverse(place.start));
    for (place, new) in pieces {
        text.replace_range(place, &new);
    }
    let moved = is.notes.iter().zip(known).map(|(note, was)| (note.cell, was)).collect();
    Some((text, moved))
}

/// The start tag `told` of the part, of which `root` is read, with the prefix of the ids in it, which a
/// reader may pass over. `None` where the file has another prefix for that, or `mc` for another thing.
fn knowing_ids(told: &str, root: &Tag<'_>) -> Option<String> {
    let mc = match root.attribute("xmlns:mc") {
        Some(PASSED_OVER) => String::new(),
        None if !told.contains(PASSED_OVER) => format!(" xmlns:mc=\"{PASSED_OVER}\""),
        _ => return None,
    };
    let ignored = root.attribute("mc:Ignorable");
    let own = if ignored.is_none() { " mc:Ignorable=\"xr\"" } else { "" };
    let mut said = told.to_owned();
    if let Some(known) = ignored {
        said.insert_str(known.as_ptr() as usize + known.len() - told.as_ptr() as usize, " xr");
    }
    Some(format!("<comments{mc} xmlns:xr=\"{IDS}\"{own}{}", said.strip_prefix("<comments")?))
}

/// The boxes of notes in a part, each with how it is written.
fn boxes(vml: &str) -> HashMap<CellRef, (String, (bool, Option<NoteShape>))> {
    let shapes = raw_elements(vml, "shape").into_iter().filter(|shape| is_note(shape));
    shapes.filter_map(|shape| note_shapes(&shape).pop().map(|(cell, visible, place)| (cell, (shape, (visible, place))))).collect()
}

fn is_note(shape: &str) -> bool {
    raw_elements(shape, "ClientData").first().and_then(|data| attr(data, "ObjectType")).as_deref() == Some("Note")
}

/// The same for the part with their boxes, and those of the form controls; `moved` says where each of
/// the notes was.
pub(crate) fn note_boxes(texts: [&str; 3], moved: &Moved) -> Option<String> {
    let [theirs, was, is] = texts;
    let others = |vml: &str| raw_elements(vml, "shape").into_iter().filter(|shape| !is_note(shape)).collect::<Vec<_>>();
    // The controls are as the file has them, but for the cells they name.
    let (known, controls) = (others(was), others(is));
    if known.len() != controls.len() {
        return None;
    }
    let mut followed = theirs.to_owned();
    for (was, is) in known.iter().zip(&controls).filter(|(was, is)| was != is) {
        let at = followed.find(was.as_str())?;
        followed.replace_range(at..at + was.len(), is);
    }
    let theirs = followed.as_str();
    let (own, before, now) = (boxes(theirs), boxes(was), boxes(is));
    let every = raw_elements(theirs, "shape");
    if every.iter().filter(|shape| is_note(shape)).count() != own.len() || now.len() != moved.len() {
        return None;
    }
    let number = |shape: &str| attr(shape, "id").and_then(|id| id.strip_prefix("_x0000_s")?.parse::<u32>().ok());
    // The numbers of a part's shapes are of the blocks it says, 1024 each.
    let mut next = every.iter().filter_map(|shape| number(shape)).max()? + 1;
    let blocks: Vec<u32> =
        raw_elements(theirs, "idmap").first().and_then(|map| attr(map, "data"))?.split(',').filter_map(|block| block.trim().parse().ok()).collect();
    let typed = raw_elements(theirs, "shapetype").iter().any(|kind| attr(kind, "id").as_deref() == Some("_x0000_t202"));

    let mut stay: HashMap<&str, String> = HashMap::new();
    let mut new = String::new();
    // A box goes with its note, so another note on the cell it left has one of its own.
    let mut taken: HashSet<CellRef> = moved.iter().filter_map(|(_, was)| *was).collect();
    for (cell, was) in moved {
        let (shape, place) = now.get(cell)?;
        // One whose words changed is in the box it was in.
        let from = was.unwrap_or(*cell);
        let free = was.is_some() || taken.insert(from);
        let one = own.get(&from).filter(|_| free && before.get(&from).is_some_and(|(_, before)| before == place));
        if let Some((theirs, _)) = one {
            stay.insert(theirs, if from == *cell { theirs.clone() } else { on_its_cell(theirs, shape)? });
            continue;
        }
        if !typed || !blocks.contains(&(next / 1024)) {
            return None;
        }
        let id = format!("_x0000_s{}", number(shape)?);
        new.push_str(&shape.replacen(&id, &format!("_x0000_s{next}"), 1));
        next += 1;
    }
    let mut text = String::with_capacity(theirs.len() + new.len());
    let mut rest = theirs;
    for shape in every.iter().filter(|shape| is_note(shape)) {
        let (before, after) = rest.split_once(shape.as_str())?;
        text.push_str(before);
        text.push_str(stay.get(shape.as_str()).map(String::as_str).unwrap_or_default());
        rest = after;
    }
    let (last, end) = rest.split_at(rest.rfind("</")?);
    Some([&text, last, &new, end].concat())
}

/// The box `theirs`, with what says its cell and its place as `ours` has them.
fn on_its_cell(theirs: &str, ours: &str) -> Option<String> {
    let mut out = theirs.to_owned();
    for name in ["Anchor", "Row", "Column"] {
        let [old, new] = [out.as_str(), ours].map(|shape| {
            let one = raw_elements(shape, name).into_iter().next()?;
            let (from, to) = (one.find('>')? + 1, one.rfind("</")?);
            Some((one.get(from..to)?.to_owned(), one))
        });
        let ((said, element), (new, _)) = (old?, new?);
        let with = element.replacen(&format!(">{said}<"), &format!(">{new}<"), 1);
        out = out.replacen(&element, &with, 1);
    }
    Some(out)
}
