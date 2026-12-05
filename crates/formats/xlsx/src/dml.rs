//! DrawingML values as the shared stored office types (`kition_office_core::stored`): a shape's
//! colours, fills, pen and effects read from its `xdr:spPr` and written back. The file's units are
//! converted here and only here: EMU to points, 1/60,000 degree to degrees, 1/1000 percent
//! (1/100,000) to fractions, each value put on the grid the file holds it on, so a value read and
//! written back is the number the file had.

use std::fmt::Write as _;

use kition_office_core::geom::emu_to_pt;
use kition_office_core::stored::{
    Color, ColorBase, ColorMod, Compound, Crop, Dash, DashPreset, Effects, Fill, Glow, Gradient, GradientPath, GradientStop, Line, LineCap, LineEnd,
    LineEndKind, LineEndSize, LineJoin, NO_CROP, PatternFill, PenAlign, PictureAdjust, RectAlign, Rgb, SchemeSlot, Shadow, quant,
};
use kition_sheet_model::GradientKept;

use crate::xml::{El, dml_xml, esc_attr};

/// The colour elements this reader takes (`a:scrgbClr` and `a:hslClr` are not read).
const COLORS: [&str; 4] = ["srgbClr", "schemeClr", "prstClr", "sysClr"];

/// The fill elements DrawingML puts in a shape's properties or a pen.
pub const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

/// A length in EMU as points.
fn pt(emu: Option<i64>) -> f64 {
    emu_to_pt(emu.unwrap_or(0).clamp(-quant::MAX_EMU, quant::MAX_EMU))
}

/// A whole number of 1/100,000 as a fraction.
fn fraction(units: i64) -> f64 {
    quant::fraction(units.clamp(-2_000_000_000, 2_000_000_000) as f64 / 100_000.0)
}

/// An angle in 1/60,000 degree as degrees in 0 to 360.
fn direction(units: i64) -> f64 {
    quant::angle(units as f64 / 60_000.0)
}

/// The colour chosen inside `e` (a `solidFill`, a gradient stop, a shadow, a style reference):
/// its base, its transforms in order and its opacity (`a:alpha`).
pub fn read_color(e: &El) -> Option<Color> {
    read_color_element(e.children.iter().find(|c| COLORS.contains(&c.name.as_str()))?)
}

/// A colour element (`a:srgbClr`, `a:schemeClr`, `a:prstClr`, `a:sysClr`) itself.
fn read_color_element(c: &El) -> Option<Color> {
    let base = match c.name.as_str() {
        "srgbClr" => ColorBase::Rgb(Rgb::parse(c.attr("val")?)?),
        "schemeClr" => ColorBase::Theme(SchemeSlot::parse(c.attr("val")?)?),
        "prstClr" => ColorBase::Preset(c.attr("val")?.to_string()),
        _ => ColorBase::System { name: c.attr("val")?.to_string(), last: c.attr("lastClr").and_then(Rgb::parse).unwrap_or(Rgb(0, 0, 0)) },
    };
    let mut alpha = None;
    let mut mods = Vec::new();
    for m in c.children.iter().take(64) {
        let units = m.attr_i64("val").unwrap_or(0).clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        if m.name == "alpha" {
            alpha = Some(fraction(units.clamp(0, 100_000)));
        } else if let Some(m) = ColorMod::from_units(&m.name, i32::try_from(units).unwrap_or(0)) {
            mods.push(m);
        }
    }
    Some(Color { base, alpha: alpha.filter(|a| *a < 1.0), mods })
}

/// A colour element for a stored colour: its base, its transforms, then its opacity. `None` for
/// the automatic colour, which DrawingML has no element for.
pub fn color_xml(c: &Color) -> Option<String> {
    let mut inner = String::new();
    for m in &c.mods {
        match m.units() {
            Some(v) => {
                let _ = write!(inner, "<a:{} val=\"{v}\"/>", m.name());
            }
            None => {
                let _ = write!(inner, "<a:{}/>", m.name());
            }
        }
    }
    if let Some(a) = c.alpha.filter(|a| *a < 1.0) {
        let _ = write!(inner, "<a:alpha val=\"{}\"/>", quant::fraction_units(a).clamp(0, 100_000));
    }
    let hex = |r: &Rgb| format!("{:02X}{:02X}{:02X}", r.0, r.1, r.2);
    let (tag, attrs) = match &c.base {
        ColorBase::Rgb(rgb) => ("srgbClr", format!(" val=\"{}\"", hex(rgb))),
        ColorBase::Theme(slot) => ("schemeClr", format!(" val=\"{}\"", slot.name())),
        ColorBase::Preset(name) => ("prstClr", format!(" val=\"{}\"", esc_attr(name))),
        ColorBase::System { name, last } => ("sysClr", format!(" val=\"{}\" lastClr=\"{}\"", esc_attr(name), hex(last))),
        ColorBase::Auto => return None,
    };
    Some(if inner.is_empty() { format!("<a:{tag}{attrs}/>") } else { format!("<a:{tag}{attrs}>{inner}</a:{tag}>") })
}

/// The fill element inside `e` (a shape's `spPr`, a pen's `a:ln`), with how a gradient's
/// attributes were spelled. `None` when it has none this reader takes (none at all, a picture
/// fill, a solid fill of a colour it does not read).
pub fn read_fill(e: &El) -> Option<(Fill, Option<GradientKept>)> {
    let f = e.children.iter().find(|c| FILLS.contains(&c.name.as_str()))?;
    match f.name.as_str() {
        "noFill" => Some((Fill::None, None)),
        "solidFill" => read_color(f).map(|c| (Fill::Solid(c), None)),
        "gradFill" => {
            let (g, kept) = read_gradient(f);
            (!g.stops.is_empty()).then_some((Fill::Gradient(g), kept.some()))
        }
        "pattFill" => {
            let preset = f.attr("prst").unwrap_or("pct5").to_string();
            let fg = f.child("fgClr").and_then(read_color).unwrap_or_else(|| Color::rgb(Rgb(0, 0, 0)));
            let bg = f.child("bgClr").and_then(read_color).unwrap_or_else(|| Color::rgb(Rgb(255, 255, 255)));
            Some((Fill::Pattern(PatternFill { preset, fg, bg }), None))
        }
        "grpFill" => Some((Fill::Group, None)),
        _ => None,
    }
}

/// Insets `l t r b` in 1/100,000 of the box as fractions.
fn rect_of(e: &El) -> [f64; 4] {
    ["l", "t", "r", "b"].map(|k| fraction(e.attr_i64(k).unwrap_or(0)))
}

fn read_gradient(g: &El) -> (Gradient, GradientKept) {
    let stops = g
        .child("gsLst")
        .map(|l| {
            l.kids("gs")
                .take(64)
                .filter_map(|gs| Some(GradientStop { pos: fraction(gs.attr_i64("pos").unwrap_or(0).clamp(0, 100_000)), color: read_color(gs)? }))
                .collect()
        })
        .unwrap_or_default();
    let lin = g.child("lin");
    let shade = g.child("path");
    let mut gradient = Gradient::linear(stops, lin.and_then(|l| l.attr_i64("ang")).map_or(0.0, direction));
    gradient.path = shade.and_then(|p| p.attr("path")).and_then(GradientPath::parse);
    if let Some(r) = shade.and_then(|p| p.child("fillToRect")) {
        gradient.focus = rect_of(r);
    }
    gradient.scaled = lin.and_then(|l| l.attr_bool("scaled")).unwrap_or(false);
    gradient.tile_rect = g.child("tileRect").map(rect_of);
    gradient.rotate_with_shape = g.attr_bool("rotWithShape").unwrap_or(true);
    let kept =
        GradientKept { rot_with_shape_absent: g.attr("rotWithShape").is_none(), scaled_absent: lin.is_some_and(|l| l.attr("scaled").is_none()) };
    (gradient, kept)
}

fn rect_attrs(r: &[f64; 4]) -> String {
    format!(
        " l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"",
        quant::fraction_units(r[0]),
        quant::fraction_units(r[1]),
        quant::fraction_units(r[2]),
        quant::fraction_units(r[3])
    )
}

/// A gradient's `a:gradFill`: `rotWithShape` and a linear gradient's `scaled` are written unless
/// the file left them out (`kept`) and they still say what their absence does.
fn gradient_xml(g: &Gradient, kept: Option<&GradientKept>) -> String {
    let kept = kept.copied().unwrap_or_default();
    let mut s = String::from("<a:gradFill");
    if !(kept.rot_with_shape_absent && g.rotate_with_shape) {
        let _ = write!(s, " rotWithShape=\"{}\"", u8::from(g.rotate_with_shape));
    }
    s.push_str("><a:gsLst>");
    for stop in &g.stops {
        let c = color_xml(&stop.color).unwrap_or_else(|| "<a:srgbClr val=\"FFFFFF\"/>".into());
        let _ = write!(s, "<a:gs pos=\"{}\">{c}</a:gs>", quant::fraction_units(stop.pos).clamp(0, 100_000));
    }
    s.push_str("</a:gsLst>");
    match g.path {
        Some(p) if g.focus == kition_office_core::stored::CENTRE => {
            let _ = write!(s, "<a:path path=\"{}\"/>", p.name());
        }
        Some(p) => {
            let _ = write!(s, "<a:path path=\"{}\"><a:fillToRect{}/></a:path>", p.name(), rect_attrs(&g.focus));
        }
        None => {
            let _ = write!(s, "<a:lin ang=\"{}\"", quant::angle_units(g.angle));
            if !(kept.scaled_absent && !g.scaled) {
                let _ = write!(s, " scaled=\"{}\"", u8::from(g.scaled));
            }
            s.push_str("/>");
        }
    }
    if let Some(r) = &g.tile_rect {
        let _ = write!(s, "<a:tileRect{}/>", rect_attrs(r));
    }
    s.push_str("</a:gradFill>");
    s
}

/// A fill element for a stored fill. A picture fill (never read into a shape by this kit) and a
/// background fill are written as no fill.
pub fn fill_xml(f: &Fill, kept: Option<&GradientKept>) -> String {
    match f {
        Fill::Solid(c) => match color_xml(c) {
            Some(x) => format!("<a:solidFill>{x}</a:solidFill>"),
            None => "<a:noFill/>".into(),
        },
        Fill::Gradient(g) if !g.stops.is_empty() => gradient_xml(g, kept),
        Fill::Pattern(p) => format!(
            "<a:pattFill prst=\"{}\"><a:fgClr>{}</a:fgClr><a:bgClr>{}</a:bgClr></a:pattFill>",
            esc_attr(&p.preset),
            color_xml(&p.fg).unwrap_or_else(|| "<a:srgbClr val=\"000000\"/>".into()),
            color_xml(&p.bg).unwrap_or_else(|| "<a:srgbClr val=\"FFFFFF\"/>".into())
        ),
        Fill::Group => "<a:grpFill/>".into(),
        Fill::None | Fill::Gradient(_) | Fill::Picture(_) | Fill::Background => "<a:noFill/>".into(),
    }
}

fn line_end(e: Option<&El>) -> Option<LineEnd> {
    let e = e?;
    let kind = match e.attr("type").unwrap_or("none") {
        "triangle" => LineEndKind::Triangle,
        "stealth" => LineEndKind::Stealth,
        "diamond" => LineEndKind::Diamond,
        "oval" => LineEndKind::Oval,
        "arrow" => LineEndKind::Arrow,
        _ => LineEndKind::None,
    };
    let size = |k: &str| match e.attr(k) {
        Some("sm") => LineEndSize::Sm,
        Some("lg") => LineEndSize::Lg,
        _ => LineEndSize::Med,
    };
    Some(LineEnd { kind, w: size("w"), len: size("len") })
}

/// Its name as DrawingML writes it.
pub fn line_end_name(k: LineEndKind) -> &'static str {
    match k {
        LineEndKind::None => "none",
        LineEndKind::Triangle => "triangle",
        LineEndKind::Stealth => "stealth",
        LineEndKind::Diamond => "diamond",
        LineEndKind::Oval => "oval",
        LineEndKind::Arrow => "arrow",
    }
}

fn line_end_xml(tag: &str, e: &LineEnd) -> String {
    let size = |s: LineEndSize| match s {
        LineEndSize::Sm => "sm",
        LineEndSize::Med => "med",
        LineEndSize::Lg => "lg",
    };
    let mut x = format!("<a:{tag} type=\"{}\"", line_end_name(e.kind));
    if e.w != LineEndSize::Med {
        let _ = write!(x, " w=\"{}\"", size(e.w));
    }
    if e.len != LineEndSize::Med {
        let _ = write!(x, " len=\"{}\"", size(e.len));
    }
    x.push_str("/>");
    x
}

/// A pen (`a:ln`): its paint, width, cap, compound lines, alignment, dash, join and arrowheads.
pub fn read_line(l: &El) -> (Line, Option<GradientKept>) {
    let (fill, kept) = match read_fill(l) {
        Some((f, k)) => (Some(f), k),
        None => (None, None),
    };
    let dash = match (l.child("prstDash"), l.child("custDash")) {
        (Some(d), _) => d.attr("val").and_then(DashPreset::parse).map(Dash::Preset),
        (None, Some(c)) => Some(Dash::Custom(
            c.kids("ds").take(64).map(|ds| [fraction(ds.attr_i64("d").unwrap_or(0)), fraction(ds.attr_i64("sp").unwrap_or(0))]).collect(),
        )),
        (None, None) => None,
    };
    let (join, miter_limit) = if l.child("round").is_some() {
        (Some(LineJoin::Round), None)
    } else if l.child("bevel").is_some() {
        (Some(LineJoin::Bevel), None)
    } else if let Some(m) = l.child("miter") {
        (Some(LineJoin::Miter), m.attr_i64("lim").map(fraction))
    } else {
        (None, None)
    };
    let line = Line {
        fill,
        width: l.attr_i64("w").map(|w| pt(Some(w.max(0)))),
        dash,
        cap: match l.attr("cap") {
            Some("rnd") => Some(LineCap::Round),
            Some("sq") => Some(LineCap::Square),
            Some("flat") => Some(LineCap::Flat),
            _ => None,
        },
        join,
        compound: match l.attr("cmpd") {
            Some("sng") => Some(Compound::Single),
            Some("dbl") => Some(Compound::Double),
            Some("thickThin") => Some(Compound::ThickThin),
            Some("thinThick") => Some(Compound::ThinThick),
            Some("tri") => Some(Compound::Triple),
            _ => None,
        },
        head: line_end(l.child("headEnd")),
        tail: line_end(l.child("tailEnd")),
        pen_align: match l.attr("algn") {
            Some("ctr") => Some(PenAlign::Ctr),
            Some("in") => Some(PenAlign::In),
            _ => None,
        },
        miter_limit,
    };
    (line, kept)
}

/// The `a:ln` of a stored pen. A pen whose paint is not set is written without one (`a:noFill`):
/// its paint, when the shape's style gives one, was read into it.
pub fn line_xml(l: &Line, kept: Option<&GradientKept>) -> String {
    let mut s = String::from("<a:ln");
    if let Some(w) = l.width {
        let _ = write!(s, " w=\"{}\"", quant::length_units(w).max(0));
    }
    if let Some(cap) = l.cap {
        s.push_str(match cap {
            LineCap::Flat => " cap=\"flat\"",
            LineCap::Round => " cap=\"rnd\"",
            LineCap::Square => " cap=\"sq\"",
        });
    }
    if let Some(c) = l.compound {
        s.push_str(match c {
            Compound::Single => " cmpd=\"sng\"",
            Compound::Double => " cmpd=\"dbl\"",
            Compound::ThickThin => " cmpd=\"thickThin\"",
            Compound::ThinThick => " cmpd=\"thinThick\"",
            Compound::Triple => " cmpd=\"tri\"",
        });
    }
    if let Some(a) = l.pen_align {
        s.push_str(match a {
            PenAlign::Ctr => " algn=\"ctr\"",
            PenAlign::In => " algn=\"in\"",
        });
    }
    s.push('>');
    match &l.fill {
        Some(f) => s.push_str(&fill_xml(f, kept)),
        None => s.push_str("<a:noFill/>"),
    }
    match &l.dash {
        Some(Dash::Preset(p)) => {
            let _ = write!(s, "<a:prstDash val=\"{}\"/>", p.name());
        }
        Some(Dash::Custom(parts)) => {
            s.push_str("<a:custDash>");
            for [d, sp] in parts {
                let _ = write!(s, "<a:ds d=\"{}\" sp=\"{}\"/>", quant::fraction_units(*d), quant::fraction_units(*sp));
            }
            s.push_str("</a:custDash>");
        }
        None => {}
    }
    match l.join {
        Some(LineJoin::Round) => s.push_str("<a:round/>"),
        Some(LineJoin::Bevel) => s.push_str("<a:bevel/>"),
        Some(LineJoin::Miter) => match l.miter_limit {
            Some(m) => {
                let _ = write!(s, "<a:miter lim=\"{}\"/>", quant::fraction_units(m).max(0));
            }
            None => s.push_str("<a:miter/>"),
        },
        None => {}
    }
    if let Some(h) = &l.head {
        s.push_str(&line_end_xml("headEnd", h));
    }
    if let Some(t) = &l.tail {
        s.push_str(&line_end_xml("tailEnd", t));
    }
    s.push_str("</a:ln>");
    s
}

fn rect_align(name: &str) -> Option<RectAlign> {
    Some(match name {
        "tl" => RectAlign::Tl,
        "t" => RectAlign::T,
        "tr" => RectAlign::Tr,
        "l" => RectAlign::L,
        "ctr" => RectAlign::Ctr,
        "r" => RectAlign::R,
        "bl" => RectAlign::Bl,
        "b" => RectAlign::B,
        "br" => RectAlign::Br,
        _ => return None,
    })
}

fn rect_align_name(a: RectAlign) -> &'static str {
    match a {
        RectAlign::Tl => "tl",
        RectAlign::T => "t",
        RectAlign::Tr => "tr",
        RectAlign::L => "l",
        RectAlign::Ctr => "ctr",
        RectAlign::R => "r",
        RectAlign::Bl => "bl",
        RectAlign::B => "b",
        RectAlign::Br => "br",
    }
}

fn read_shadow(o: &El) -> Option<Shadow> {
    let mut s = Shadow::new(read_color(o)?);
    s.blur = pt(o.attr_i64("blurRad")).max(0.0);
    s.distance = pt(o.attr_i64("dist")).max(0.0);
    s.angle = direction(o.attr_i64("dir").unwrap_or(0));
    s.sx = o.attr_i64("sx").map_or(1.0, fraction);
    s.sy = o.attr_i64("sy").map_or(1.0, fraction);
    s.kx = o.attr_i64("kx").map_or(0.0, |v| quant::angle_offset(v as f64 / 60_000.0));
    s.ky = o.attr_i64("ky").map_or(0.0, |v| quant::angle_offset(v as f64 / 60_000.0));
    s.align = o.attr("algn").and_then(rect_align);
    s.rotate_with_shape = o.attr_bool("rotWithShape").unwrap_or(true);
    Some(s)
}

fn shadow_xml(tag: &str, sd: &Shadow, outer: bool) -> String {
    let c = color_xml(&sd.color).unwrap_or_else(|| "<a:srgbClr val=\"000000\"/>".into());
    let mut s = format!(
        "<a:{tag} blurRad=\"{}\" dist=\"{}\" dir=\"{}\"",
        quant::length_units(sd.blur).max(0),
        quant::length_units(sd.distance).max(0),
        quant::angle_units(sd.angle)
    );
    if outer {
        if sd.sx != 1.0 {
            let _ = write!(s, " sx=\"{}\"", quant::fraction_units(sd.sx));
        }
        if sd.sy != 1.0 {
            let _ = write!(s, " sy=\"{}\"", quant::fraction_units(sd.sy));
        }
        if sd.kx != 0.0 {
            let _ = write!(s, " kx=\"{}\"", quant::angle_offset_units(sd.kx));
        }
        if sd.ky != 0.0 {
            let _ = write!(s, " ky=\"{}\"", quant::angle_offset_units(sd.ky));
        }
        if let Some(a) = sd.align {
            let _ = write!(s, " algn=\"{}\"", rect_align_name(a));
        }
        if !sd.rotate_with_shape {
            s.push_str(" rotWithShape=\"0\"");
        }
    }
    let _ = write!(s, ">{c}</a:{tag}>");
    s
}

/// A shape's effects (`a:effectLst`: outer and inner shadow, glow, soft edges) and its 3-D
/// settings as written (`a:scene3d`, `a:sp3d`, kept as `raw3d`).
pub fn read_effects(sp: &El) -> Effects {
    let mut e = Effects::default();
    if let Some(fx) = sp.child("effectLst") {
        e.shadow = fx.child("outerShdw").and_then(read_shadow);
        e.inner_shadow = fx.child("innerShdw").and_then(read_shadow);
        e.glow = fx.child("glow").and_then(|g| Some(Glow { color: read_color(g)?, size: pt(g.attr_i64("rad")).max(0.0) }));
        e.soft_edge = fx.child("softEdge").map(|s| pt(s.attr_i64("rad")).max(0.0));
    }
    let raw: String = sp.children.iter().filter(|c| c.name == "scene3d" || c.name == "sp3d").map(|c| dml_xml(c, &format!("a:{}", c.name))).collect();
    e.raw3d = (!raw.is_empty()).then_some(raw);
    e
}

/// The `a:effectLst` of stored effects (when there are any), then the kept 3-D settings.
pub fn effects_xml(e: &Effects) -> String {
    let mut s = String::new();
    if e.glow.is_some() || e.inner_shadow.is_some() || e.shadow.is_some() || e.soft_edge.is_some() {
        s.push_str("<a:effectLst>");
        if let Some(g) = &e.glow {
            let c = color_xml(&g.color).unwrap_or_else(|| "<a:srgbClr val=\"000000\"/>".into());
            let _ = write!(s, "<a:glow rad=\"{}\">{c}</a:glow>", quant::length_units(g.size).max(0));
        }
        if let Some(sd) = &e.inner_shadow {
            s.push_str(&shadow_xml("innerShdw", sd, false));
        }
        if let Some(sd) = &e.shadow {
            s.push_str(&shadow_xml("outerShdw", sd, true));
        }
        if let Some(r) = e.soft_edge {
            let _ = write!(s, "<a:softEdge rad=\"{}\"/>", quant::length_units(r).max(0));
        }
        s.push_str("</a:effectLst>");
    }
    if let Some(raw) = &e.raw3d {
        s.push_str(raw);
    }
    s
}

/// A picture's crop (`a:srcRect`, left, top, right, bottom as fractions cut off) and its
/// corrections on its `a:blip` (`a:lum` brightness and contrast, `a:grayscl`, `a:biLevel`,
/// `a:duotone`, `a:clrChange` to clear, `a:alphaModFix`), from its `blipFill`.
pub fn read_picture(blip_fill: &El) -> (Crop, PictureAdjust) {
    let crop = blip_fill.child("srcRect").map_or(NO_CROP, rect_of);
    let mut adjust = PictureAdjust::default();
    for e in blip_fill.child("blip").map(|b| b.children.as_slice()).unwrap_or_default() {
        match e.name.as_str() {
            "lum" => {
                adjust.brightness = fraction(e.attr_i64("bright").unwrap_or(0).clamp(-100_000, 100_000));
                adjust.contrast = fraction(e.attr_i64("contrast").unwrap_or(0).clamp(-100_000, 100_000));
            }
            "grayscl" => adjust.grayscale = true,
            "biLevel" => adjust.bi_level = Some(fraction(e.attr_i64("thresh").unwrap_or(50_000).clamp(0, 100_000))),
            "alphaModFix" => adjust.alpha = fraction(e.attr_i64("amt").unwrap_or(100_000).clamp(0, 100_000)),
            "duotone" => {
                let colors: Vec<Color> = e.children.iter().filter_map(read_color_element).take(2).collect();
                if let [dark, light] = colors.as_slice() {
                    adjust.duotone = Some([dark.clone(), light.clone()]);
                }
            }
            "clrChange" => {
                adjust.clear_color = e.child("clrFrom").and_then(read_color).and_then(|c| match c.base {
                    ColorBase::Rgb(rgb) => Some(rgb),
                    _ => None,
                });
            }
            _ => {}
        }
    }
    (crop, adjust)
}

/// The `a:srcRect` of a crop (its sides that cut something); empty for no crop.
pub fn src_rect_xml(crop: &Crop) -> String {
    if *crop == NO_CROP {
        return String::new();
    }
    let mut s = String::from("<a:srcRect");
    for (k, v) in ["l", "t", "r", "b"].iter().zip(crop) {
        let units = quant::fraction_units(*v);
        if units != 0 {
            let _ = write!(s, " {k}=\"{units}\"");
        }
    }
    s.push_str("/>");
    s
}

/// A picture's corrections as the effects of its `a:blip`; empty when it has none.
pub fn picture_adjust_xml(a: &PictureAdjust) -> String {
    let mut s = String::new();
    if a.alpha != 1.0 {
        let _ = write!(s, "<a:alphaModFix amt=\"{}\"/>", quant::fraction_units(a.alpha).clamp(0, 100_000));
    }
    if let Some(t) = a.bi_level {
        let _ = write!(s, "<a:biLevel thresh=\"{}\"/>", quant::fraction_units(t).clamp(0, 100_000));
    }
    if let Some(rgb) = a.clear_color {
        let _ = write!(
            s,
            "<a:clrChange><a:clrFrom><a:srgbClr val=\"{0:02X}{1:02X}{2:02X}\"/></a:clrFrom><a:clrTo><a:srgbClr val=\"{0:02X}{1:02X}{2:02X}\"><a:alpha val=\"0\"/></a:srgbClr></a:clrTo></a:clrChange>",
            rgb.0, rgb.1, rgb.2
        );
    }
    if let Some([dark, light]) = &a.duotone
        && let (Some(d), Some(l)) = (color_xml(dark), color_xml(light))
    {
        let _ = write!(s, "<a:duotone>{d}{l}</a:duotone>");
    }
    if a.grayscale {
        s.push_str("<a:grayscl/>");
    }
    if a.brightness != 0.0 || a.contrast != 0.0 {
        s.push_str("<a:lum");
        if a.brightness != 0.0 {
            let _ = write!(s, " bright=\"{}\"", quant::fraction_units(a.brightness));
        }
        if a.contrast != 0.0 {
            let _ = write!(s, " contrast=\"{}\"", quant::fraction_units(a.contrast));
        }
        s.push_str("/>");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    #[test]
    fn colours_keep_their_base_transforms_and_opacity() {
        let e = parse(br#"<a:solidFill xmlns:a="x"><a:schemeClr val="accent2"><a:lumMod val="60000"/><a:lumOff val="40000"/><a:alpha val="35000"/></a:schemeClr></a:solidFill>"#).unwrap();
        let c = read_color(&e).unwrap();
        assert_eq!(c.base, ColorBase::Theme(SchemeSlot::Accent2));
        assert_eq!((c.mods.clone(), c.alpha), (vec![ColorMod::LumMod(60_000), ColorMod::LumOff(40_000)], Some(0.35)));
        assert_eq!(
            color_xml(&c).unwrap(),
            r#"<a:schemeClr val="accent2"><a:lumMod val="60000"/><a:lumOff val="40000"/><a:alpha val="35000"/></a:schemeClr>"#
        );
        let e = parse(br#"<a:solidFill xmlns:a="x"><a:sysClr val="windowText" lastClr="000000"/></a:solidFill>"#).unwrap();
        assert_eq!(color_xml(&read_color(&e).unwrap()).unwrap(), r#"<a:sysClr val="windowText" lastClr="000000"/>"#);
        assert_eq!(color_xml(&Color::auto()), None);
    }

    /// Test markup without its namespace declaration, as the writer writes it.
    fn plain(x: &[u8]) -> String {
        String::from_utf8_lossy(x).replace(" xmlns:a=\"x\"", "")
    }

    #[test]
    fn a_pen_reads_in_points_and_writes_back() {
        let x = br#"<a:ln xmlns:a="x" w="28575" cap="rnd" cmpd="dbl"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill><a:prstDash val="sysDash"/><a:miter lim="800000"/><a:headEnd type="oval"/><a:tailEnd type="stealth" w="lg"/></a:ln>"#;
        let (l, kept) = read_line(&parse(x).unwrap());
        assert_eq!((l.width, l.cap, l.compound, l.miter_limit), (Some(2.25), Some(LineCap::Round), Some(Compound::Double), Some(8.0)));
        assert_eq!(l.tail, Some(LineEnd { kind: LineEndKind::Stealth, w: LineEndSize::Lg, len: LineEndSize::Med }));
        assert_eq!(kept, None);
        assert_eq!(line_xml(&l, None), plain(x));
    }

    #[test]
    fn gradients_keep_how_their_attributes_were_spelled() {
        let x = br#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="000000"/></a:gs><a:gs pos="100000"><a:srgbClr val="FFFFFF"><a:alpha val="0"/></a:srgbClr></a:gs></a:gsLst><a:lin ang="5400000"/></a:gradFill>"#;
        let host = parse(format!("<a:spPr xmlns:a=\"x\">{}</a:spPr>", String::from_utf8_lossy(x)).as_bytes()).unwrap();
        let (fill, kept) = read_fill(&host).unwrap();
        let Fill::Gradient(g) = &fill else { panic!("{fill:?}") };
        assert_eq!((g.angle, g.scaled, g.rotate_with_shape, g.stops[1].color.alpha), (90.0, false, true, Some(0.0)));
        assert_eq!(kept, Some(GradientKept { rot_with_shape_absent: true, scaled_absent: true }));
        assert_eq!(fill_xml(&fill, kept.as_ref()), plain(x));
        // Without what was kept, the attributes are written.
        let regenerated = fill_xml(&fill, None);
        assert!(regenerated.contains(r#"<a:gradFill rotWithShape="1">"#) && regenerated.contains(r#"scaled="0""#), "{regenerated}");
    }

    #[test]
    fn a_pictures_crop_and_corrections_read_as_fractions_and_write_back() {
        let x = br#"<xdr:blipFill xmlns:xdr="y" xmlns:a="x" xmlns:r="z"><a:blip r:embed="rId1"><a:grayscl/><a:lum bright="20000" contrast="-10000"/></a:blip><a:srcRect l="10000" b="25000"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>"#;
        let (crop, adjust) = read_picture(&parse(x).unwrap());
        assert_eq!(crop, [0.1, 0.0, 0.0, 0.25]);
        assert_eq!((adjust.brightness, adjust.contrast, adjust.grayscale), (0.2, -0.1, true));
        assert_eq!(src_rect_xml(&crop), r#"<a:srcRect l="10000" b="25000"/>"#);
        assert_eq!(picture_adjust_xml(&adjust), r#"<a:grayscl/><a:lum bright="20000" contrast="-10000"/>"#);
        assert_eq!((src_rect_xml(&NO_CROP), picture_adjust_xml(&PictureAdjust::default())), (String::new(), String::new()));
    }

    #[test]
    fn effects_read_in_points_and_degrees() {
        let x = br#"<a:spPr xmlns:a="x"><a:effectLst><a:glow rad="76200"><a:srgbClr val="5645D4"><a:alpha val="60000"/></a:srgbClr></a:glow><a:outerShdw blurRad="50800" dist="38100" dir="2700000" algn="ctr" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw></a:effectLst></a:spPr>"#;
        let e = read_effects(&parse(x).unwrap());
        let sd = e.shadow.clone().unwrap();
        assert_eq!(
            (sd.blur, sd.distance, sd.angle, sd.color.alpha, sd.align, sd.rotate_with_shape),
            (4.0, 3.0, 45.0, Some(0.4), Some(RectAlign::Ctr), false)
        );
        assert_eq!(e.glow.as_ref().map(|g| g.size), Some(6.0));
        assert_eq!(effects_xml(&e), String::from_utf8_lossy(x).replace("<a:spPr xmlns:a=\"x\">", "").replace("</a:spPr>", ""));
    }
}
