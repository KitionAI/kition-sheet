//! DrawingML values as the shared stored office types (`kition_sheet_model::stored`): a shape's
//! colours, fills, pen and effects read from its `xdr:spPr` and written back. The file's units are
//! converted here and only here: EMU to points, 1/60,000 degree to degrees, 1/1000 percent
//! (1/100,000) to fractions, each value put on the grid the file holds it on, so a value read and
//! written back is the number the file had.

use std::fmt::Write as _;

use kition_office_core::drawingml::{self, preset_color_from_ooxml, preset_color_ooxml, scheme_slot_from_ooxml, scheme_slot_ooxml};
use kition_office_core::geom::emu_to_pt;
use kition_sheet_model::GradientKept;
use kition_sheet_model::stored::{
    Autofit, Bullet, Caps, Color, ColorBase, ColorMod, Compound, Crop, Dash, DashPreset, Effects, Fill, FontAlign, Glow, Gradient, GradientPath,
    GradientStop, LevelStyle, Line, LineCap, LineEnd, LineEndKind, LineEndSize, LineJoin, ListStyle, NO_CROP, ParaProps, Paragraph, PatternFill,
    PenAlign, PictureAdjust, RectAlign, Rgb, Run, RunKind, RunProps, Shadow, Spacing, Strikethrough, TabAlign, TabStop, TextBody, TextDirection,
    Underline, VerticalAlign, Warp, quant,
};

use crate::xml::{El, dml_xml, esc, esc_attr};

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
        "schemeClr" => ColorBase::Theme(scheme_slot_from_ooxml(c.attr("val")?)?),
        "prstClr" => ColorBase::Preset(preset_color_from_ooxml(c.attr("val")?)),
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
        ColorBase::Theme(slot) => ("schemeClr", format!(" val=\"{}\"", scheme_slot_ooxml(*slot))),
        ColorBase::Preset(name) => ("prstClr", format!(" val=\"{}\"", esc_attr(&preset_color_ooxml(name)))),
        ColorBase::System { name, last } => ("sysClr", format!(" val=\"{}\" lastClr=\"{}\"", esc_attr(name), hex(last))),
        // A spreadsheet's drawing has no element for these: the nearest sRGB colour.
        ColorBase::RgbFloat(rgb) => ("srgbClr", format!(" val=\"{}\"", hex(&Rgb::from_float(*rgb)))),
        ColorBase::Gray(level) => ("srgbClr", format!(" val=\"{}\"", hex(&Rgb::from_float([*level; 3])))),
        ColorBase::Auto
        | ColorBase::Cmyk(_)
        | ColorBase::Lab(_)
        | ColorBase::Spot { .. }
        | ColorBase::Index(_)
        | ColorBase::ByLayer
        | ColorBase::ByBlock => {
            return None;
        }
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
            // The pattern in plain words (`percent5` for `pct5`); a code the file format lacks reads as the default.
            let preset = kition_office_core::drawingml::pattern_preset_from_ooxml(f.attr("prst").unwrap_or("pct5")).unwrap_or("percent5").to_string();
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
    gradient.path = shade.and_then(|p| p.attr("path")).and_then(GradientPath::from_ooxml);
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
        Some(p) if g.focus == kition_sheet_model::stored::CENTRE => {
            let _ = write!(s, "<a:path path=\"{}\"/>", p.ooxml());
        }
        Some(p) => {
            let _ = write!(s, "<a:path path=\"{}\"><a:fillToRect{}/></a:path>", p.ooxml(), rect_attrs(&g.focus));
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
            kition_office_core::drawingml::pattern_preset_ooxml(&p.preset).unwrap_or("pct5"),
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
    let size = |k: &str| e.attr(k).and_then(LineEndSize::from_ooxml).unwrap_or(LineEndSize::Medium);
    Some(LineEnd { kind, width: size("w"), length: size("len") })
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
    let mut x = format!("<a:{tag} type=\"{}\"", line_end_name(e.kind));
    if e.width != LineEndSize::Medium {
        let _ = write!(x, " w=\"{}\"", e.width.ooxml());
    }
    if e.length != LineEndSize::Medium {
        let _ = write!(x, " len=\"{}\"", e.length.ooxml());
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
        (Some(d), _) => d.attr("val").and_then(DashPreset::from_ooxml).map(Dash::Preset),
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
        cap: l.attr("cap").and_then(LineCap::from_ooxml),
        join,
        compound: l.attr("cmpd").and_then(Compound::from_ooxml),
        head: line_end(l.child("headEnd")),
        tail: line_end(l.child("tailEnd")),
        pen_align: l.attr("algn").and_then(PenAlign::from_ooxml),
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
        let _ = write!(s, " cap=\"{}\"", cap.ooxml());
    }
    if let Some(c) = l.compound {
        let _ = write!(s, " cmpd=\"{}\"", c.ooxml());
    }
    if let Some(a) = l.pen_align {
        let _ = write!(s, " algn=\"{}\"", a.ooxml());
    }
    s.push('>');
    match &l.fill {
        Some(f) => s.push_str(&fill_xml(f, kept)),
        None => s.push_str("<a:noFill/>"),
    }
    match &l.dash {
        Some(Dash::Preset(p)) => {
            let _ = write!(s, "<a:prstDash val=\"{}\"/>", p.ooxml());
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

fn read_shadow(o: &El) -> Option<Shadow> {
    let mut s = Shadow::new(read_color(o)?);
    s.blur = pt(o.attr_i64("blurRad")).max(0.0);
    s.distance = pt(o.attr_i64("dist")).max(0.0);
    s.angle = direction(o.attr_i64("dir").unwrap_or(0));
    s.sx = o.attr_i64("sx").map_or(1.0, fraction);
    s.sy = o.attr_i64("sy").map_or(1.0, fraction);
    s.kx = o.attr_i64("kx").map_or(0.0, |v| quant::angle_offset(v as f64 / 60_000.0));
    s.ky = o.attr_i64("ky").map_or(0.0, |v| quant::angle_offset(v as f64 / 60_000.0));
    s.align = o.attr("algn").and_then(RectAlign::from_ooxml);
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
            let _ = write!(s, " algn=\"{}\"", RectAlign::ooxml(a));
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
            "alphaModFix" => adjust.opacity = fraction(e.attr_i64("amt").unwrap_or(100_000).clamp(0, 100_000)),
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
    if a.opacity != 1.0 {
        let _ = write!(s, "<a:alphaModFix amt=\"{}\"/>", quant::fraction_units(a.opacity).clamp(0, 100_000));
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

// ---------------------------------------------------------------------------------------------
// Text: a shape's `xdr:txBody` as the shared text (`kition_sheet_model::stored::TextBody`)

/// A length attribute (EMU) as points; `None` when it is not written.
fn pt_attr(e: &El, k: &str) -> Option<f64> {
    e.attr_i64(k).map(|v| pt(Some(v)))
}

/// A text size attribute (1/100 point) as points.
fn text_pt_attr(e: &El, k: &str) -> Option<f64> {
    e.attr_i64(k).map(|v| v.clamp(-400_000, 400_000) as f64 / 100.0)
}

const TAB_ALIGNS: [(&str, TabAlign); 4] = [("l", TabAlign::Left), ("ctr", TabAlign::Center), ("r", TabAlign::Right), ("dec", TabAlign::Decimal)];

fn word<T: Copy + PartialEq>(table: &[(&'static str, T)], name: &str) -> Option<T> {
    table.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

fn word_name<T: Copy + PartialEq>(table: &[(&'static str, T)], v: T) -> &'static str {
    table.iter().find(|(_, w)| *w == v).map_or("", |(n, _)| n)
}

/// A shape's text body (`xdr:txBody`, `a:txBody`): the body's properties, its list style, its
/// paragraphs with their properties, runs, breaks, fields and end-of-paragraph properties; DrawingML's
/// units as points, degrees and fractions. A paragraph's default run properties (`a:pPr/a:defRPr`)
/// are put into its runs. Not read: hyperlinks (`a:hlinkClick`, which name a relationship), picture
/// bullets and equations. The runs are in one form (`kition_sheet_model::shape_text::normalize`).
pub fn read_text_body(tb: &El) -> TextBody {
    let mut body = tb.child("bodyPr").map(read_body_pr).unwrap_or_default();
    body.list_style = tb.child("lstStyle").map(read_list_style).unwrap_or_default();
    body.paragraphs = tb.kids("p").take(100_000).map(read_paragraph).collect();
    kition_sheet_model::shape_text::normalize(&mut body);
    body
}

fn read_body_pr(b: &El) -> TextBody {
    let mut body = TextBody {
        rotation: b.attr_i64("rot").map(|v| quant::angle_offset(v as f64 / 60_000.0)),
        direction: b.attr("vert").and_then(TextDirection::from_ooxml),
        wrap: b.attr("wrap").map(|w| w != "none"),
        insets: [pt_attr(b, "lIns"), pt_attr(b, "tIns"), pt_attr(b, "rIns"), pt_attr(b, "bIns")],
        columns: b.attr_u32("numCol").map(|n| n.clamp(1, 16)),
        column_spacing: pt_attr(b, "spcCol"),
        rtl_columns: b.attr_bool("rtlCol"),
        vertical_align: b.attr("anchor").and_then(VerticalAlign::from_ooxml),
        horizontal_center: b.attr_bool("anchorCtr"),
        upright: b.attr_bool("upright"),
        compat_line_spacing: b.attr_bool("compatLnSpc"),
        ..TextBody::default()
    };
    for e in &b.children {
        match e.name.as_str() {
            "prstTxWarp" => {
                body.warp = e.attr("prst").map(|preset| Warp {
                    preset: preset.to_string(),
                    adjust: e
                        .child("avLst")
                        .map(|av| {
                            av.kids("gd")
                                .take(8)
                                .filter_map(|gd| {
                                    let v = gd.attr("fmla")?.strip_prefix("val ")?.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
                                    Some((gd.attr("name")?.to_string(), v))
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
            }
            "noAutofit" => body.autofit = Some(Autofit::None),
            "spAutoFit" => body.autofit = Some(Autofit::Resize),
            "normAutofit" => {
                body.autofit = Some(Autofit::Shrink {
                    font_scale: e.attr_i64("fontScale").map_or(1.0, |v| fraction(v.clamp(1_000, 100_000))),
                    line_spacing_reduction: e.attr_i64("lnSpcReduction").map_or(0.0, |v| fraction(v.clamp(0, 100_000))),
                })
            }
            "scene3d" => body.raw_scene3d = Some(dml_xml(e, "a:scene3d")),
            "sp3d" | "flatTx" => body.raw_text3d = Some(dml_xml(e, &format!("a:{}", e.name))),
            _ => {}
        }
    }
    body
}

fn read_spacing(e: &El) -> Option<Spacing> {
    if let Some(p) = e.child("spcPct") {
        return Some(Spacing::Lines { value: fraction(p.attr_i64("val").unwrap_or(100_000).clamp(0, 13_200_000)) });
    }
    e.child("spcPts").map(|p| Spacing::Points { value: p.attr_i64("val").unwrap_or(0).clamp(0, 158_400) as f64 / 100.0 })
}

/// `a:pPr`, `a:lvlNpPr`, `a:defPPr`: the outline level, the paragraph's properties and its
/// default run properties.
fn read_ppr(p: &El) -> (u8, ParaProps, Option<RunProps>) {
    let mut pp = ParaProps {
        margin_left: pt_attr(p, "marL"),
        margin_right: pt_attr(p, "marR"),
        indent: pt_attr(p, "indent"),
        default_tab: pt_attr(p, "defTabSz"),
        rtl: p.attr_bool("rtl"),
        east_asian_line_break: p.attr_bool("eaLnBrk"),
        font_align: p.attr("fontAlgn").and_then(FontAlign::from_ooxml),
        latin_line_break: p.attr_bool("latinLnBrk"),
        hanging_punct: p.attr_bool("hangingPunct"),
        ..ParaProps::default()
    };
    if let Some((align, align_last, justify_by)) = p.attr("algn").and_then(drawingml::paragraph_align_from_ooxml) {
        (pp.align, pp.align_last, pp.justify_by) = (Some(align), align_last, justify_by);
    }
    let level = p.attr_u32("lvl").map_or(0, |l| l.min(8) as u8);
    let mut def = None;
    for e in &p.children {
        match e.name.as_str() {
            "lnSpc" => pp.line_spacing = read_spacing(e),
            "spcBef" => pp.space_before = read_spacing(e),
            "spcAft" => pp.space_after = read_spacing(e),
            "buClr" => pp.bullet_color = read_color(e),
            "buSzPct" => pp.bullet_size = e.attr_i64("val").map(|v| fraction(v.clamp(25_000, 400_000))),
            "buFont" => pp.bullet_font_family = e.attr("typeface").map(str::to_string),
            "buNone" => pp.bullet = Some(Bullet::None),
            "buChar" => pp.bullet = Some(Bullet::Char { char: e.attr("char").unwrap_or("\u{2022}").chars().take(4).collect() }),
            "buAutoNum" => {
                pp.bullet = Some(Bullet::AutoNum {
                    // The numbering style in plain words (`upperRomanPeriod` for `romanUcPeriod`).
                    scheme: kition_office_core::drawingml::numbering_style_from_ooxml(e.attr("type").unwrap_or("arabicPeriod"))
                        .unwrap_or("arabicPeriod")
                        .to_string(),
                    start_at: e.attr_u32("startAt").unwrap_or(1).clamp(1, 32_767),
                })
            }
            "tabLst" => {
                pp.tabs = Some(
                    e.kids("tab")
                        .take(64)
                        .map(|t| TabStop {
                            pos: pt_attr(t, "pos").unwrap_or(0.0),
                            align: t.attr("algn").and_then(|a| word(&TAB_ALIGNS, a)).unwrap_or_default(),
                        })
                        .collect(),
                )
            }
            "defRPr" => def = Some(read_rpr(e)),
            _ => {}
        }
    }
    (level, pp, def)
}

/// `a:rPr`, `a:defRPr`, `a:endParaRPr`.
fn read_rpr(r: &El) -> RunProps {
    let mut p = RunProps {
        lang: r.attr("lang").map(str::to_string),
        alt_lang: r.attr("altLang").map(str::to_string),
        font_size: r.attr_i64("sz").map(|v| v.clamp(100, 400_000) as f64 / 100.0),
        bold: r.attr_bool("b"),
        italic: r.attr_bool("i"),
        underline: r.attr("u").and_then(Underline::from_ooxml),
        strikethrough: r.attr("strike").map(|s| Strikethrough::from_ooxml(s).unwrap_or(Strikethrough::None)),
        kern: text_pt_attr(r, "kern"),
        caps: r.attr("cap").map(|c| match c {
            "small" => Caps::Small,
            "all" => Caps::All,
            _ => Caps::None,
        }),
        spacing: text_pt_attr(r, "spc"),
        baseline: r.attr_i64("baseline").map(fraction),
        no_proof: r.attr_bool("noProof"),
        dirty: r.attr_bool("dirty"),
        smt_clean: r.attr_bool("smtClean"),
        ..RunProps::default()
    };
    p.fill = read_fill(r).map(|(f, _)| f);
    for e in &r.children {
        match e.name.as_str() {
            "ln" => p.stroke = Some(read_line(e).0),
            "effectLst" => p.effects = Some(read_effects(r)),
            "highlight" => p.highlight = read_color(e),
            "uFill" => p.underline_color = e.child("solidFill").and_then(read_color),
            "latin" | "ea" | "cs" | "sym" => {
                let face = e.attr("typeface").filter(|t| !t.is_empty()).map(str::to_string);
                match e.name.as_str() {
                    "latin" => p.font_family = face,
                    "ea" => p.font_family_east_asian = face,
                    "cs" => p.font_family_complex_script = face,
                    _ => p.font_family_symbol = face,
                }
            }
            _ => {}
        }
    }
    p
}

fn read_list_style(ls: &El) -> ListStyle {
    let mut out = ListStyle::default();
    for e in &ls.children {
        let (_, para, run) = read_ppr(e);
        let style = LevelStyle { para, run: run.unwrap_or_default() };
        if e.name == "defPPr" {
            out.default_level = Some(Box::new(style));
        } else if let Some(level) =
            e.name.strip_prefix("lvl").and_then(|r| r.strip_suffix("pPr")).and_then(|d| d.parse::<u8>().ok()).filter(|l| (1..=9).contains(l))
        {
            out.set(level - 1, style);
        }
    }
    out
}

fn read_paragraph(p: &El) -> Paragraph {
    let mut para = Paragraph::default();
    let mut defaults = None;
    for e in &p.children {
        let props = || e.child("rPr").map(read_rpr).unwrap_or_default();
        match e.name.as_str() {
            "pPr" => {
                let (level, props, def) = read_ppr(e);
                para.level = level;
                para.props = props;
                defaults = def;
            }
            "r" => {
                let props = props();
                let text = e.child("t").map(|t| t.text.as_str()).unwrap_or_default();
                // A line feed or vertical tab inside a run is a line break.
                for (i, piece) in text.split(['\u{b}', '\n']).enumerate() {
                    if i > 0 {
                        para.runs.push(Run { kind: RunKind::Break, props: props.clone(), ..Run::default() });
                    }
                    para.runs.push(Run::with(piece, props.clone()));
                }
            }
            "br" => para.runs.push(Run { kind: RunKind::Break, props: props(), ..Run::default() }),
            "fld" => {
                let props = props();
                // A date code (`datetime4`) is the field `datetime` with the pattern it stands for
                // in the run's language.
                let (field, format) = drawingml::field_from_ooxml(e.attr("type").unwrap_or_default(), props.lang.as_deref());
                para.runs.push(Run { text: e.child("t").map(|t| t.text.clone()).unwrap_or_default(), kind: RunKind::Field { field, format }, props });
            }
            "endParaRPr" => para.end_props = read_rpr(e),
            _ => {}
        }
    }
    if let Some(defaults) = defaults {
        for run in &mut para.runs {
            run.props.inherit(&defaults);
        }
        para.end_props.inherit(&defaults);
    }
    para
}

/// Attributes written in order, each only when it has a value.
#[derive(Default)]
struct Attrs(String);

impl Attrs {
    fn o(mut self, k: &str, v: Option<impl std::fmt::Display>) -> Attrs {
        if let Some(v) = v {
            let _ = write!(self.0, " {k}=\"{}\"", esc_attr(&v.to_string()));
        }
        self
    }
    fn b(self, k: &str, v: Option<bool>) -> Attrs {
        self.o(k, v.map(u8::from))
    }
}

/// `<tag attrs/>` or `<tag attrs>inner</tag>`.
fn element(tag: &str, attrs: &Attrs, inner: &str) -> String {
    if inner.is_empty() { format!("<{tag}{}/>", attrs.0) } else { format!("<{tag}{}>{inner}</{tag}>", attrs.0) }
}

/// The `xdr:txBody` of a shape's text: what [`read_text_body`] reads back as the same body.
pub fn text_body_xml(tb: &TextBody) -> String {
    let mut s = String::from("<xdr:txBody>");
    s.push_str(&body_pr_xml(tb));
    s.push_str(&list_style_xml(&tb.list_style));
    if tb.paragraphs.is_empty() {
        s.push_str("<a:p/>");
    }
    for (pi, p) in tb.paragraphs.iter().enumerate() {
        s.push_str(&paragraph_xml(p, pi));
    }
    s.push_str("</xdr:txBody>");
    s
}

fn body_pr_xml(b: &TextBody) -> String {
    let len = |v: Option<f64>| v.map(quant::length_units);
    let a = Attrs::default()
        .o("rot", b.rotation.map(quant::angle_offset_units))
        .o("vert", b.direction.map(TextDirection::ooxml))
        .o("wrap", b.wrap.map(|w| if w { "square" } else { "none" }))
        .o("lIns", len(b.insets[0]))
        .o("tIns", len(b.insets[1]))
        .o("rIns", len(b.insets[2]))
        .o("bIns", len(b.insets[3]))
        .o("numCol", b.columns.map(|c| c.clamp(1, 16)))
        .o("spcCol", b.column_spacing.map(|v| quant::length_units(v).max(0)))
        .b("rtlCol", b.rtl_columns)
        .o("anchor", b.vertical_align.map(VerticalAlign::ooxml))
        .b("anchorCtr", b.horizontal_center)
        .b("upright", b.upright)
        .b("compatLnSpc", b.compat_line_spacing);
    let mut inner = String::new();
    if let Some(w) = b.warp.as_ref().filter(|w| !w.preset.is_empty()) {
        let gds: String = w
            .adjust
            .iter()
            .filter(|(_, v)| v.is_finite())
            .map(|(n, v)| format!("<a:gd name=\"{}\" fmla=\"val {}\"/>", esc_attr(n), v.round() as i64))
            .collect();
        let _ = write!(inner, "<a:prstTxWarp prst=\"{}\">{}</a:prstTxWarp>", esc_attr(&w.preset), element("a:avLst", &Attrs::default(), &gds));
    }
    match b.autofit {
        Some(Autofit::None) => inner.push_str("<a:noAutofit/>"),
        Some(Autofit::Resize) => inner.push_str("<a:spAutoFit/>"),
        Some(Autofit::Shrink { font_scale, line_spacing_reduction }) => {
            let (fs, lr) = (quant::fraction_units(font_scale), quant::fraction_units(line_spacing_reduction));
            let a = Attrs::default().o("fontScale", (fs != 100_000).then_some(fs)).o("lnSpcReduction", (lr != 0).then_some(lr));
            inner.push_str(&element("a:normAutofit", &a, ""));
        }
        None => {}
    }
    for raw in [&b.raw_scene3d, &b.raw_text3d].into_iter().flatten() {
        inner.push_str(raw);
    }
    element("a:bodyPr", &a, &inner)
}

fn list_style_xml(ls: &ListStyle) -> String {
    let mut inner = String::new();
    if let Some(l) = &ls.default_level {
        inner.push_str(&ppr_xml("a:defPPr", 0, &l.para, Some(&l.run)));
    }
    for (i, l) in ls.levels.iter().enumerate().take(9) {
        if let Some(l) = l {
            inner.push_str(&ppr_xml(&format!("a:lvl{}pPr", i + 1), 0, &l.para, Some(&l.run)));
        }
    }
    element("a:lstStyle", &Attrs::default(), &inner)
}

fn spacing_xml(tag: &str, s: &Spacing) -> String {
    // DrawingML has no "at least": it is written as its points.
    let (element, val) = kition_office_core::drawingml::spacing_ooxml(*s);
    format!("<{tag}><a:{element} val=\"{}\"/></{tag}>", val.max(0))
}

/// A paragraph's properties as `tag` (`a:pPr`, `a:lvlNpPr`, `a:defPPr`), with default run
/// properties when `def` sets any.
fn ppr_xml(tag: &str, level: u8, p: &ParaProps, def: Option<&RunProps>) -> String {
    let len = |v: Option<f64>| v.map(quant::length_units);
    let a = Attrs::default()
        .o("marL", len(p.margin_left))
        .o("marR", len(p.margin_right))
        .o("lvl", (level > 0).then_some(level.min(8)))
        .o("indent", len(p.indent))
        .o("algn", drawingml::paragraph_align_ooxml(p.align, p.align_last, p.justify_by, p.rtl == Some(true)))
        .o("defTabSz", len(p.default_tab))
        .b("rtl", p.rtl)
        .b("eaLnBrk", p.east_asian_line_break)
        .o("fontAlgn", p.font_align.map(FontAlign::ooxml))
        .b("latinLnBrk", p.latin_line_break)
        .b("hangingPunct", p.hanging_punct);
    let mut inner = String::new();
    for (tag, s) in [("a:lnSpc", &p.line_spacing), ("a:spcBef", &p.space_before), ("a:spcAft", &p.space_after)] {
        if let Some(s) = s {
            inner.push_str(&spacing_xml(tag, s));
        }
    }
    if let Some(x) = p.bullet_color.as_ref().and_then(color_xml) {
        let _ = write!(inner, "<a:buClr>{x}</a:buClr>");
    }
    if let Some(v) = p.bullet_size {
        let _ = write!(inner, "<a:buSzPct val=\"{}\"/>", quant::fraction_units(v));
    }
    if let Some(f) = &p.bullet_font_family {
        let _ = write!(inner, "<a:buFont typeface=\"{}\"/>", esc_attr(f));
    }
    match &p.bullet {
        Some(Bullet::None) => inner.push_str("<a:buNone/>"),
        Some(Bullet::Char { char }) => {
            let _ = write!(inner, "<a:buChar char=\"{}\"/>", esc_attr(char));
        }
        Some(Bullet::AutoNum { scheme, start_at }) => {
            let code = kition_office_core::drawingml::numbering_style_ooxml(scheme).unwrap_or("arabicPeriod");
            let a = Attrs::default().o("type", Some(code)).o("startAt", (*start_at != 1).then_some(start_at));
            inner.push_str(&element("a:buAutoNum", &a, ""));
        }
        // A picture bullet names a picture this kit does not write: a plain bullet.
        Some(Bullet::Picture { .. }) => inner.push_str("<a:buChar char=\"\u{2022}\"/>"),
        None => {}
    }
    if let Some(tabs) = &p.tabs {
        let t: String = tabs
            .iter()
            .take(64)
            .map(|t| {
                element("a:tab", &Attrs::default().o("pos", Some(quant::length_units(t.pos))).o("algn", Some(word_name(&TAB_ALIGNS, t.align))), "")
            })
            .collect();
        inner.push_str(&element("a:tabLst", &Attrs::default(), &t));
    }
    if let Some(d) = def.filter(|d| !d.is_empty()) {
        inner.push_str(&rpr_xml("a:defRPr", d));
    }
    element(tag, &a, &inner)
}

/// A run's properties as `tag` (`a:rPr`, `a:defRPr`, `a:endParaRPr`).
fn rpr_xml(tag: &str, r: &RunProps) -> String {
    let a = Attrs::default()
        .o("lang", r.lang.as_deref())
        .o("altLang", r.alt_lang.as_deref())
        .o("sz", r.font_size.map(quant::text_points_units))
        .b("b", r.bold)
        .b("i", r.italic)
        .o("u", r.underline.map(Underline::ooxml))
        .o("strike", r.strikethrough.map(Strikethrough::ooxml))
        .o("kern", r.kern.map(quant::text_points_units))
        .o(
            "cap",
            r.caps.map(|c| match c {
                Caps::None => "none",
                Caps::Small => "small",
                Caps::All => "all",
            }),
        )
        .o("spc", r.spacing.map(quant::text_points_units))
        .o("baseline", r.baseline.map(quant::fraction_units))
        .b("noProof", r.no_proof)
        .b("dirty", r.dirty)
        .b("smtClean", r.smt_clean);
    let mut inner = String::new();
    if let Some(l) = &r.stroke {
        inner.push_str(&line_xml(l, None));
    }
    if let Some(f) = &r.fill {
        inner.push_str(&fill_xml(f, None));
    }
    if let Some(e) = &r.effects {
        let x = effects_xml(&Effects { raw3d: None, ..e.clone() });
        inner.push_str(if x.is_empty() { "<a:effectLst/>" } else { &x });
    }
    if let Some(x) = r.highlight.as_ref().and_then(color_xml) {
        let _ = write!(inner, "<a:highlight>{x}</a:highlight>");
    }
    if let Some(x) = r.underline_color.as_ref().and_then(color_xml) {
        let _ = write!(inner, "<a:uFill><a:solidFill>{x}</a:solidFill></a:uFill>");
    }
    for (slot, face) in
        [("latin", &r.font_family), ("ea", &r.font_family_east_asian), ("cs", &r.font_family_complex_script), ("sym", &r.font_family_symbol)]
    {
        if let Some(f) = face {
            let _ = write!(inner, "<a:{slot} typeface=\"{}\"/>", esc_attr(f));
        }
    }
    element(tag, &a, &inner)
}

fn paragraph_xml(p: &Paragraph, index: usize) -> String {
    let mut inner = String::new();
    if p.level > 0 || !p.props.is_empty() {
        inner.push_str(&ppr_xml("a:pPr", p.level, &p.props, None));
    }
    let props = |r: &RunProps| if r.is_empty() { String::new() } else { rpr_xml("a:rPr", r) };
    for (ri, r) in p.runs.iter().enumerate() {
        match &r.kind {
            RunKind::Break => inner.push_str(&element("a:br", &Attrs::default(), &props(&r.props))),
            RunKind::Field { field, format } => {
                // A field's id is a GUID the file needs; a fixed one for its place does.
                let id = format!("{{{index:08X}-0000-4000-8000-{ri:012X}}}");
                let code = drawingml::field_ooxml(field, format.as_deref(), r.props.lang.as_deref());
                let a = Attrs::default().o("id", Some(id)).o("type", Some(code).filter(|f| !f.is_empty()));
                let _ = write!(inner, "<a:fld{}>{}<a:t>{}</a:t></a:fld>", a.0, props(&r.props), esc(&r.text));
            }
            RunKind::Text | RunKind::Math(_) => {
                let _ = write!(inner, "<a:r>{}<a:t>{}</a:t></a:r>", props(&r.props), esc(&r.text));
            }
        }
    }
    if !p.end_props.is_empty() {
        inner.push_str(&rpr_xml("a:endParaRPr", &p.end_props));
    }
    element("a:p", &Attrs::default(), &inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;
    use kition_sheet_model::stored::SchemeSlot;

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
        assert_eq!(l.tail, Some(LineEnd { kind: LineEndKind::Stealth, width: LineEndSize::Large, length: LineEndSize::Medium }));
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
            (4.0, 3.0, 45.0, Some(0.4), Some(RectAlign::Center), false)
        );
        assert_eq!(e.glow.as_ref().map(|g| g.size), Some(6.0));
        assert_eq!(effects_xml(&e), String::from_utf8_lossy(x).replace("<a:spPr xmlns:a=\"x\">", "").replace("</a:spPr>", ""));
    }

    #[test]
    fn paragraph_alignment_date_fields_and_path_gradients_read_as_stored_and_write_back() {
        use kition_sheet_model::stored::{AlignLast, JustifyBy};
        let x = br#"<xdr:txBody xmlns:xdr="y" xmlns:a="x"><a:bodyPr/><a:p><a:pPr algn="dist"/><a:fld id="{1}" type="datetime4"><a:rPr lang="en-US"/><a:t>December 8, 2026</a:t></a:fld></a:p><a:p><a:pPr algn="justLow"/><a:fld id="{2}" type="datetime1"><a:t>12/8/2026</a:t></a:fld></a:p></xdr:txBody>"#;
        let body = read_text_body(&parse(x).unwrap());
        let (a, b) = (&body.paragraphs[0], &body.paragraphs[1]);
        assert_eq!(
            (a.props.align, a.props.align_last, a.props.justify_by),
            (Some(kition_sheet_model::stored::Align::Justify), Some(AlignLast::Justify), Some(JustifyBy::Character))
        );
        assert_eq!(
            (b.props.align, b.props.align_last, b.props.justify_by),
            (Some(kition_sheet_model::stored::Align::Justify), None, Some(JustifyBy::Kashida))
        );
        assert_eq!(a.runs[0].kind, RunKind::Field { field: "datetime".into(), format: Some("MMMM d, yyyy".into()) });
        assert_eq!(b.runs[0].kind, RunKind::Field { field: "datetime".into(), format: None });
        let out = text_body_xml(&body);
        for part in [r#"algn="dist""#, r#"algn="justLow""#, r#"type="datetime4""#, r#"type="datetime1""#] {
            assert!(out.contains(part), "{part} in {out}");
        }
        assert_eq!(read_text_body(&parse(out.replace("<xdr:txBody>", r#"<xdr:txBody xmlns:xdr="y" xmlns:a="x">"#).as_bytes()).unwrap()), body);

        let g = br#"<a:spPr xmlns:a="x"><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="000000"/></a:gs><a:gs pos="100000"><a:srgbClr val="FFFFFF"/></a:gs></a:gsLst><a:path path="rect"/></a:gradFill></a:spPr>"#;
        let (fill, kept) = read_fill(&parse(g).unwrap()).unwrap();
        let Fill::Gradient(gradient) = &fill else { panic!("{fill:?}") };
        assert_eq!(gradient.path, Some(GradientPath::Rectangle));
        assert!(fill_xml(&fill, kept.as_ref()).contains(r#"<a:path path="rect""#));
    }
}
