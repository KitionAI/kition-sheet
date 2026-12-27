//! The sparklines of a sheet. A file has them in groups, and a group says more than this kit reads: its
//! axes, the points it marks, the dates it is drawn by. This kit writes a group for each sparkline.

use std::collections::{HashMap, HashSet};

use kition_office_core::merge::Tag;
use kition_sheet_core::CellRef;

use super::{Instead, Moves, Part, local, three};

/// The namespaces of what this kit writes of sparklines, by the prefixes it has for them.
const NAMESPACES: [&str; 2] = [
    "xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"",
    "xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"",
];

/// The extensions of a sheet that hold sparklines, each with the list of their groups in it.
fn lists<'a>(part: &Part<'a>) -> Vec<(Tag<'a>, Tag<'a>)> {
    let list = |ext: Tag<'a>| Some((ext, part.inside(&ext).into_iter().find(|tag| local(tag.name) == "sparklineGroups")?));
    part.first("extLst").map(|all| part.inside(all).into_iter().filter_map(list).collect()).unwrap_or_default()
}

/// A sparkline of a part.
struct One<'a> {
    group: Tag<'a>,
    tag: Tag<'a>,
    /// Where the cells are said that it shows, and the one it is in.
    source: Option<Tag<'a>>,
    place: Option<Tag<'a>>,
    /// The cell it is in; `None` for one that this kit does not read.
    cell: Option<CellRef>,
}

impl<'a> One<'a> {
    fn all(part: &Part<'a>) -> Vec<One<'a>> {
        let groups = lists(part).into_iter().flat_map(|(_, list)| part.inside(&list)).filter(|tag| local(tag.name) == "sparklineGroup");
        let of = |group: Tag<'a>| {
            let all = part.inside(&group).into_iter().filter(|tag| local(tag.name) == "sparklines").flat_map(|list| part.inside(&list));
            all.filter(|tag| local(tag.name) == "sparkline").map(move |tag| (group, tag)).collect::<Vec<_>>()
        };
        groups
            .flat_map(of)
            .map(|(group, tag)| {
                let inside = part.inside(&tag);
                let named = |name: &str| inside.iter().find(|tag| local(tag.name) == name).copied();
                let place = named("sqref");
                let cell = place.and_then(|place| CellRef::parse(part.text.get(place.inside())?.trim()));
                One { group, tag, source: named("f"), place, cell }
            })
            .collect()
    }
    fn source(&self, part: &Part<'a>) -> &'a str {
        self.source.and_then(|source| part.text.get(source.inside())).unwrap_or_default().trim()
    }
    /// What this kit reads of its look.
    fn look(&self, part: &Part<'a>) -> Look<'a> {
        let color = part.inside(&self.group).into_iter().find(|tag| local(tag.name) == "colorSeries").map(|tag| part.said(&tag));
        Look {
            kind: self.group.attribute("type").unwrap_or("line"),
            markers: self.group.attribute("markers").unwrap_or("0"),
            color: color.and_then(|color| color.trim_end_matches("/>").split_once(' ')).map_or("", |(_, color)| color),
        }
    }
}

/// How this kit writes the look of a sparkline: the values of two attributes, and all of its colour's.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Look<'a> {
    kind: &'a str,
    markers: &'a str,
    color: &'a str,
}

/// Fills in which of `from`, by its number, each of `to` is that is not known yet: the first of those with
/// its key that is none of the others.
fn pair(from: usize, key: impl Fn(usize) -> Option<String>, to: &mut [Option<usize>], wanted: impl Fn(usize) -> Option<String>) {
    let taken: HashSet<usize> = to.iter().flatten().copied().collect();
    let mut left: HashMap<String, Vec<usize>> = HashMap::new();
    for at in (0..from).rev().filter(|at| !taken.contains(at)) {
        if let Some(key) = key(at) {
            left.entry(key).or_default().push(at);
        }
    }
    for (at, to) in to.iter_mut().enumerate().filter(|(_, to)| to.is_none()) {
        *to = wanted(at).and_then(|key| left.get_mut(&key)?.pop());
    }
}

/// The dates that a group is drawn by are where their cells are now; it has none where that is not known.
fn dates(part: &Part<'_>, group: &Tag<'_>, moves: Moves<'_>, instead: &mut Instead) {
    for place in part.inside(group).iter().filter(|tag| local(tag.name) == "f" && !moves.still()) {
        match moves.formula(part.text.get(place.inside()).unwrap_or_default()) {
            Some(now) => instead.put(place.inside(), &now),
            None => {
                instead.put(place.whole(), "");
                if let Some(said) = group.attribute("dateAxis") {
                    instead.put(part.place(said), "0");
                }
            }
        }
    }
}

/// `group` of the file once more, for `all`, sparklines of it that were read as `was` and look as `now`.
fn looking(part: &Part<'_>, group: &Tag<'_>, was: Look<'_>, now: Look<'_>, all: &str, moves: Moves<'_>) -> String {
    let mut instead = Instead::default();
    dates(part, group, moves, &mut instead);
    let (start, inside) = (group.whole().start, part.inside(group));
    for (name, was, now) in [("type", was.kind, now.kind), ("markers", was.markers, now.markers)] {
        if was == now {
            continue;
        }
        match group.attribute(name) {
            Some(said) => instead.put(part.place(said), now),
            None => {
                let at = start + 1 + group.name.len();
                instead.put(at..at, &format!(" {name}=\"{now}\""));
            }
        }
    }
    // The number that tells one group from all others is that one's.
    for name in ["xr2:uid", "xr:uid"] {
        let Some(said) = group.attribute(name).map(|said| part.place(said)) else { continue };
        let named = format!(" {name}=\"");
        let whole = said.start.saturating_sub(named.len())..said.end + 1;
        if part.text.get(whole.start..said.start) == Some(&named) {
            instead.put(whole, "");
        }
    }
    if was.color != now.color {
        let prefix = group.name.strip_suffix("sparklineGroup").unwrap_or_default();
        let place = inside.iter().find(|tag| local(tag.name) == "colorSeries").map(Tag::whole);
        instead.put(place.unwrap_or(group.inside().start..group.inside().start), &format!("<{prefix}colorSeries {}/>", now.color));
    }
    let mut all = Some(all);
    for list in inside.iter().filter(|tag| local(tag.name) == "sparklines") {
        instead.put(list.inside(), all.take().unwrap_or_default());
    }
    instead.piece(part.text, group.whole())
}

/// `merged`, a sheet that [`super::sheet`] made ready and that was merged, with the sparklines in the
/// groups of the file, which say more of them: each where its cell is now (`moves`), a changed one in a
/// group of its own that says all the rest, a new one as this kit writes it. `None` where the sheet stays
/// as it is.
pub(crate) fn sparklines(merged: &str, texts: [&str; 3], moves: Moves<'_>) -> Option<String> {
    if !texts[0].contains("sparklineGroups") {
        return None;
    }
    let [theirs, was, is] = three(texts, "worksheet")?;
    let merged = Part::of(merged, "worksheet")?;
    let same = |name: &str| was.named(&was.all, name) == is.named(&is.all, name);
    let moves = moves.seen(same("sheetData") && same("cols"));
    let [own, before, after] = [&theirs, &was, &is].map(One::all);
    let written = |part: &Part<'_>, all: &[One<'_>]| all.iter().map(|one| part.said(&one.group).to_owned()).collect::<Vec<_>>();
    if own.is_empty() || moves.still() && written(&was, &before) == written(&is, &after) {
        return None;
    }

    // Which of `before` each of the file's is, and which of the file's each of `after`.
    let cell = |one: Option<&One<'_>>| Some(one?.cell?.a1());
    let mut as_read: Vec<Option<usize>> = vec![None; own.len()];
    pair(before.len(), |at| cell(before.get(at)), &mut as_read, |at| cell(own.get(at)));
    let read = |at: usize| as_read.get(at).copied().flatten().and_then(|at| before.get(at));
    let mut known: Vec<Option<usize>> = vec![None; after.len()];
    pair(own.len(), |at| cell(own.get(at)).map(|cell| moves.cell(&cell)), &mut known, |at| cell(after.get(at)));
    // One that is in another cell shows the same cells, or looks the same where nothing is known of these.
    let shows = |look: Look<'_>, source: &str| format!("{} {} {} {source}", look.kind, look.markers, look.color);
    let source_now = |at: usize| {
        let one = read(at)?;
        let source = one.source(&was);
        Some(shows(one.look(&was), &moves.formula(source).unwrap_or_else(|| source.to_owned())))
    };
    pair(own.len(), source_now, &mut known, |at| after.get(at).map(|one| shows(one.look(&is), one.source(&is))));
    if moves.edits.is_none() {
        pair(own.len(), |at| read(at).map(|one| shows(one.look(&was), "")), &mut known, |at| after.get(at).map(|one| shows(one.look(&is), "")));
    }
    let mut now: Vec<Option<&One<'_>>> = vec![None; own.len()];
    for (one, known) in after.iter().zip(&known) {
        if let Some(slot) = known.and_then(|at| now.get_mut(at)) {
            *slot = Some(one);
        }
    }

    let mut instead = Instead::default();
    let mut new = String::new();
    let (mut at, mut any) = (0, false);
    while let Some(group) = own.get(at).map(|one| one.group) {
        let end = (at..own.len()).find(|at| own.get(*at).is_some_and(|one| one.group.whole() != group.whole())).unwrap_or(own.len());
        let mut stays = false;
        // The sparklines of the group that look otherwise now, by their look.
        let mut others: Vec<(Look<'_>, Look<'_>, String)> = Vec::new();
        for (at, one) in own.iter().enumerate().take(end).skip(at) {
            let mut inside = Instead::default();
            let (Some(read), Some(now)) = (read(at), now.get(at).copied().flatten()) else {
                // One that this kit does not read goes with its cells alone.
                if one.cell.is_none() && moves.follow(&theirs, &one.tag, 0, &mut inside) {
                    stays = true;
                    instead.0.append(&mut inside.0);
                } else {
                    instead.put(one.tag.whole(), "");
                }
                continue;
            };
            let source = now.source(&is);
            if read.source(&was) != source {
                match one.source.filter(|place| !place.inside().is_empty()) {
                    Some(place) => inside.put(place.inside(), source),
                    // It has none in the file, or an empty one: that stands before the cell it is in.
                    None => {
                        let cell = one.place.unwrap_or(one.tag);
                        let name =
                            one.source.map_or_else(|| format!("{}f", cell.name.strip_suffix("sqref").unwrap_or("xm:")), |tag| tag.name.to_owned());
                        let place = one.source.map_or(cell.whole().start..cell.whole().start, |tag| tag.whole());
                        // The namespace of the name may be said there alone.
                        let of = name.split_once(':').map_or_else(|| "xmlns".to_owned(), |(prefix, _)| format!("xmlns:{prefix}"));
                        let own = one.source.unwrap_or(cell).attribute(&of).map(|uri| format!(" {of}=\"{uri}\"")).unwrap_or_default();
                        inside.put(place, &format!("<{name}{own}>{source}</{name}>"));
                    }
                }
            }
            if let Some((place, cell)) = one.place.zip(now.cell).filter(|(_, cell)| one.cell != Some(*cell)) {
                inside.put(place.inside(), &cell.a1());
            }
            let (was, look) = (read.look(&was), now.look(&is));
            if was == look {
                stays = true;
                instead.0.append(&mut inside.0);
                continue;
            }
            instead.put(one.tag.whole(), "");
            let said = inside.piece(theirs.text, one.tag.whole());
            match others.iter_mut().find(|(_, other, _)| *other == look) {
                Some((_, _, all)) => all.push_str(&said),
                None => others.push((was, look, said)),
            }
        }
        for (was, look, all) in others {
            new.push_str(&looking(&theirs, &group, was, look, &all, moves));
        }
        if stays {
            dates(&theirs, &group, moves, &mut instead);
        } else {
            instead.put(group.whole(), "");
        }
        any |= stays;
        at = end;
    }

    // Those that are new, in the file's list: with what their prefixes stand for where it does not say so,
    // nor what it stands in does.
    let (there, place) = (lists(&theirs), lists(&merged));
    let (ext, list) = *there.first()?;
    let head = |tag: &Tag<'_>| theirs.text.get(tag.whole().start..tag.inside().start).unwrap_or_default();
    let heads = [&theirs.root, theirs.first("extLst")?, &ext, &list].map(head).concat();
    let open: String = NAMESPACES.into_iter().filter(|namespace| !heads.contains(namespace)).map(|namespace| format!(" {namespace}")).collect();
    for one in after.iter().zip(&known).filter(|(_, known)| known.is_none()).map(|(one, _)| one) {
        let (name, said) = (one.group.name, is.said(&one.group));
        let rest = said.strip_prefix('<').and_then(|said| said.strip_prefix(name)).unwrap_or_default();
        new.push_str(&["<", name, &open, rest].concat());
    }
    any |= !new.is_empty();
    instead.put(list.inside().end..list.inside().end, &new);

    let mut out = Instead::default();
    let all = merged.first("extLst")?;
    if !any && merged.inside(all).len() == place.len() {
        out.put(all.whole(), "");
    }
    let mut text: String = there.iter().filter(|_| any).map(|(ext, _)| instead.piece(theirs.text, ext.whole())).collect();
    for (ext, _) in &place {
        out.put(ext.whole(), &std::mem::take(&mut text));
    }
    Some(out.within(merged.text))
}
