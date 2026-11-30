//! Лист с планом поселения (SVG): сама карта, название, легенда, масштаб.
//! Единицы SVG — метры плана, поэтому приближать можно без потери чёткости.

use crate::terrain::Style;
use fms_core::civilization::{SettlementRole, SettlementTier};
use fms_core::townplan::{AreaKind, DotKind, LabelKind, LineKind, TownPlan, P};
use std::fmt::Write;

struct Ink {
    paper: &'static str,
    land: &'static str,
    ground: &'static str,
    block: &'static str,
    house: &'static str,
    manor: &'static str,
    works: &'static str,
    public: &'static str,
    park: &'static str,
    tree: &'static str,
    plaza: &'static str,
    water: &'static str,
    shore: &'static str,
    field: &'static str,
    field_pale: &'static str,
    furrow: &'static str,
    road: &'static str,
    road_edge: &'static str,
    wall: &'static str,
    text: &'static str,
    water_text: &'static str,
    marker: &'static str,
}

fn ink(style: Style) -> Ink {
    match style {
        Style::Sepia => Ink {
            paper: "#efe5ca", land: "#e4d8b6", ground: "#f3ead2", block: "#ddcda7", house: "#8f6f4e", manor: "#9c5b43",
            works: "#6f5b48", public: "#7d3b2d", park: "#bcc08a", tree: "#7d8650", plaza: "#f7efd9", water: "#a9c0bd",
            shore: "#5f7a78", field: "#dcc98f", field_pale: "#d5cd9f", furrow: "#a8925c", road: "#f7efd9",
            road_edge: "#8a7350", wall: "#4a3a2b", text: "#33271a", water_text: "#33595a", marker: "#7d2a1e",
        },
        Style::Ink => Ink {
            paper: "#fbfaf6", land: "#f1efe9", ground: "#fdfcf9", block: "#dedbd3", house: "#5b5853", manor: "#3f3c38",
            works: "#76726b", public: "#151413", park: "#d3d6ca", tree: "#6d7066", plaza: "#fdfcf9", water: "#cdd1d2",
            shore: "#44484a", field: "#e6e3d8", field_pale: "#ebe9e0", furrow: "#9d998d", road: "#fdfcf9",
            road_edge: "#5c5953", wall: "#111111", text: "#141414", water_text: "#2c3336", marker: "#141414",
        },
        Style::Color => Ink {
            paper: "#f4efe0", land: "#c9d99a", ground: "#efe6cf", block: "#ddd0ae", house: "#b9684a", manor: "#8c4a82",
            works: "#7b6a62", public: "#a83232", park: "#8fbf62", tree: "#4f8a3c", plaza: "#f6efda", water: "#7fb7da",
            shore: "#3d7ba6", field: "#e6cd74", field_pale: "#cfd57f", furrow: "#a8943f", road: "#f6efda",
            road_edge: "#93794d", wall: "#4f4438", text: "#2c2418", water_text: "#1d4f73", marker: "#9c2b1b",
        },
    }
}

/// Русское название специализации поселения.
pub fn role_name(role: SettlementRole) -> &'static str {
    match role {
        SettlementRole::Capital => "стольный град",
        SettlementRole::Port => "порт",
        SettlementRole::RiverHub => "речная пристань",
        SettlementRole::PassFortress => "крепость на перевале",
        SettlementRole::OasisTown => "оазис",
        SettlementRole::MiningTown => "горняцкое поселение",
        SettlementRole::MarketTown => "торжище",
    }
}

fn village_role(role: SettlementRole) -> &'static str {
    match role {
        SettlementRole::Port => "рыбацкая",
        SettlementRole::RiverHub => "речная",
        SettlementRole::OasisTown => "в оазисе",
        SettlementRole::MiningTown => "горняцкая",
        _ => "земледельческая",
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn path_d(d: &mut String, pts: &[P], close: bool) {
    for (i, p) in pts.iter().enumerate() {
        let _ = write!(d, "{}{:.1} {:.1}", if i == 0 { "M" } else { "L" }, p[0], p[1]);
    }
    if close {
        d.push('Z');
    }
}

fn circle_d(d: &mut String, c: P, r: f64) {
    let _ = write!(d, "M{:.1} {:.1}a{r:.1} {r:.1} 0 1 0 {:.1} 0a{r:.1} {r:.1} 0 1 0 {:.1} 0Z", c[0] - r, c[1], r * 2.0, -r * 2.0);
}

fn areas(out: &mut String, plan: &TownPlan, kind: AreaKind, attrs: &str) {
    let mut d = String::new();
    for a in plan.areas.iter().filter(|a| a.kind == kind) {
        path_d(&mut d, &a.pts, true);
    }
    if !d.is_empty() {
        let _ = write!(out, "<path d=\"{d}\" {attrs}/>");
    }
}

/// Линии одного вида; одинаковая ширина объединяется в один путь.
fn lines(out: &mut String, plan: &TownPlan, kind: LineKind, color: &str, extra: f64, dash: &str) {
    let mut widths: Vec<f64> = plan.lines.iter().filter(|l| l.kind == kind).map(|l| l.width).collect();
    widths.sort_by(f64::total_cmp);
    widths.dedup();
    for w in widths {
        let mut d = String::new();
        for l in plan.lines.iter().filter(|l| l.kind == kind && l.width == w) {
            path_d(&mut d, &l.pts, false);
        }
        let _ = write!(
            out,
            "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\" stroke-linecap=\"{}\"{dash}/>",
            w + extra,
            if kind == LineKind::Bridge { "butt" } else { "round" }
        );
    }
}

fn dots(out: &mut String, plan: &TownPlan, ink: &Ink, kind: DotKind) {
    let mut d = String::new();
    for p in plan.dots.iter().filter(|p| p.kind == kind) {
        let [x, y] = p.at;
        let r = p.r;
        match kind {
            DotKind::Tree | DotKind::Sand | DotKind::Tower | DotKind::Well => circle_d(&mut d, p.at, r),
            DotKind::Pine => path_d(&mut d, &[[x, y - r * 1.3], [x + r, y + r * 0.8], [x - r, y + r * 0.8]], true),
            DotKind::Palm => {
                for k in 0..5 {
                    let a = k as f64 * 1.2566;
                    path_d(&mut d, &[p.at, [x + (a - 0.25).cos() * r * 0.7, y + (a - 0.25).sin() * r * 0.7], [x + a.cos() * r * 1.4, y + a.sin() * r * 1.4]], true);
                }
            }
            DotKind::Rock => {
                path_d(&mut d, &[[x - r, y + r * 0.5], [x - r * 0.2, y - r * 0.7], [x + r, y + r * 0.5]], false);
            }
            DotKind::Stall => path_d(&mut d, &[[x - r, y - r * 0.7], [x + r, y - r * 0.7], [x + r, y + r * 0.7], [x - r, y + r * 0.7]], true),
            DotKind::Ship => path_d(&mut d, &[[x, y - r * 2.1], [x + r * 0.75, y - r * 0.4], [x + r * 0.6, y + r * 1.5], [x - r * 0.6, y + r * 1.5], [x - r * 0.75, y - r * 0.4]], true),
            DotKind::Grave => {
                path_d(&mut d, &[[x, y - r * 1.4], [x, y + r * 1.4]], false);
                path_d(&mut d, &[[x - r, y - r * 0.5], [x + r, y - r * 0.5]], false);
            }
        }
    }
    if d.is_empty() {
        return;
    }
    let attrs = match kind {
        DotKind::Tree | DotKind::Pine | DotKind::Palm => format!("fill=\"{}\"", ink.tree),
        DotKind::Sand => format!("fill=\"{}\" opacity=\"0.55\"", ink.furrow),
        DotKind::Rock => format!("fill=\"none\" stroke=\"{}\" stroke-width=\"2.5\"", ink.road_edge),
        DotKind::Tower => format!("fill=\"{}\"", ink.wall),
        DotKind::Well => format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1.5\"", ink.water, ink.wall),
        DotKind::Stall => format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"0.6\"", ink.field, ink.wall),
        DotKind::Ship => format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1.5\"", ink.paper, ink.wall),
        DotKind::Grave => format!("fill=\"none\" stroke=\"{}\" stroke-width=\"1.1\"", ink.wall),
    };
    let _ = write!(out, "<path d=\"{d}\" {attrs}/>");
}

fn text(out: &mut String, at: P, size: f64, fill: &str, extra: &str, s: &str) {
    let _ = write!(out, "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{size:.1}\" fill=\"{fill}\" {extra}>{}</text>", at[0], at[1], esc(s));
}

fn labels(out: &mut String, plan: &TownPlan, ink: &Ink, kind: LabelKind, size: f64) {
    for l in plan.labels.iter().filter(|l| l.kind == kind) {
        let fill = if kind == LabelKind::Water { ink.water_text } else { ink.text };
        let style = match kind {
            LabelKind::District => format!("font-weight=\"bold\" letter-spacing=\"{:.1}\"", size * 0.12),
            LabelKind::Water | LabelKind::Square => "font-style=\"italic\"".to_string(),
            _ => String::new(),
        };
        let halo = if kind == LabelKind::Water { ink.water } else { ink.paper };
        let extra = format!(
            "text-anchor=\"middle\" dominant-baseline=\"middle\" paint-order=\"stroke\" stroke=\"{halo}\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\" transform=\"rotate({:.1} {:.1} {:.1})\" {style}",
            size * 0.28,
            l.angle,
            l.at[0],
            l.at[1]
        );
        let content = if kind == LabelKind::District { l.text.to_uppercase() } else { l.text.clone() };
        text(out, l.at, size, fill, &extra, &content);
    }
}

fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Круглое значение для масштабной линейки.
fn nice_length(target: f64) -> f64 {
    let base = 10f64.powf(target.log10().floor());
    [5.0, 2.0, 1.0].into_iter().map(|k| k * base).find(|&v| v <= target).unwrap_or(base)
}

/// SVG-лист плана. Подписи мелких уровней помечены классами `lod1` (площади и парки)
/// и `lod2` (улицы) — интерфейс прячет их, пока лист мелко.
pub fn render_town_svg(plan: &TownPlan, style: Style) -> String {
    let ink = ink(style);
    let e = plan.extent_m;
    let u = e / 100.0;
    let (pad, head, side) = (u * 3.0, u * 15.0, u * 62.0);
    let (x0, y0) = (-e - pad, -e - head);
    let (w, h) = (e * 2.0 + pad * 3.0 + side, e * 2.0 + head + pad);
    let mut s = String::with_capacity(1 << 19);
    let _ = write!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x0:.0} {y0:.0} {w:.0} {h:.0}\" width=\"{:.0}\" height=\"{:.0}\" font-family=\"Georgia, 'Times New Roman', serif\">",
        2400.0,
        2400.0 * h / w
    );
    let _ = write!(s, "<rect x=\"{x0:.0}\" y=\"{y0:.0}\" width=\"{w:.0}\" height=\"{h:.0}\" fill=\"{}\"/>", ink.paper);
    let _ = write!(s, "<defs><clipPath id=\"town-clip\"><rect x=\"{:.0}\" y=\"{:.0}\" width=\"{:.0}\" height=\"{:.0}\"/></clipPath></defs>", -e, -e, e * 2.0, e * 2.0);

    s.push_str("<g clip-path=\"url(#town-clip)\">");
    let _ = write!(s, "<rect x=\"{:.0}\" y=\"{:.0}\" width=\"{:.0}\" height=\"{:.0}\" fill=\"{}\"/>", -e, -e, e * 2.0, e * 2.0, ink.land);
    areas(&mut s, plan, AreaKind::Field, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1.5\"", ink.field, ink.furrow));
    areas(&mut s, plan, AreaKind::FieldPale, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1.5\"", ink.field_pale, ink.furrow));
    lines(&mut s, plan, LineKind::Furrow, ink.furrow, 0.0, " opacity=\"0.5\"");
    areas(&mut s, plan, AreaKind::Spoil, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"3\"", ink.works, ink.wall));
    for k in [DotKind::Sand, DotKind::Rock] {
        dots(&mut s, plan, &ink, k);
    }
    areas(&mut s, plan, AreaKind::Ground, &format!("fill=\"{}\"", ink.ground));
    lines(&mut s, plan, LineKind::Road, ink.road_edge, 3.0, "");
    lines(&mut s, plan, LineKind::Road, ink.road, 0.0, "");
    areas(&mut s, plan, AreaKind::Block, &format!("fill=\"{}\"", ink.block));
    lines(&mut s, plan, LineKind::Street, ink.road, 0.0, "");
    lines(&mut s, plan, LineKind::MainStreet, ink.road_edge, 3.0, "");
    lines(&mut s, plan, LineKind::MainStreet, ink.road, 0.0, "");
    areas(&mut s, plan, AreaKind::Park, &format!("fill=\"{}\"", ink.park));
    lines(&mut s, plan, LineKind::Path, ink.road, 0.0, "");
    areas(&mut s, plan, AreaKind::Plaza, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1.2\"", ink.plaza, ink.road_edge));
    // Берег реки — до моря: тогда устье сливается с ним без перемычки.
    lines(&mut s, plan, LineKind::River, ink.shore, (u * 0.6).max(4.0), "");
    areas(&mut s, plan, AreaKind::Sea, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\"", ink.water, ink.shore, (u * 0.35).max(2.0)));
    lines(&mut s, plan, LineKind::River, ink.water, 0.0, "");
    areas(&mut s, plan, AreaKind::Pond, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"3\"", ink.water, ink.shore));
    lines(&mut s, plan, LineKind::Bridge, ink.wall, 4.0, "");
    lines(&mut s, plan, LineKind::Bridge, ink.road, 0.0, "");
    areas(&mut s, plan, AreaKind::Pier, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1.2\"", ink.block, ink.wall));
    let outline = format!("stroke=\"{}\" stroke-width=\"0.8\"", ink.wall);
    areas(&mut s, plan, AreaKind::House, &format!("fill=\"{}\" {outline}", ink.house));
    areas(&mut s, plan, AreaKind::Manor, &format!("fill=\"{}\" {outline}", ink.manor));
    areas(&mut s, plan, AreaKind::Works, &format!("fill=\"{}\" {outline}", ink.works));
    areas(&mut s, plan, AreaKind::Public, &format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"3\"", ink.public, ink.wall));
    // Внутренний двор главных зданий рисуется поверх них.
    let mut courts = String::new();
    let mut after_public: Option<&[P]> = None;
    for a in &plan.areas {
        if a.kind == AreaKind::Plaza && after_public.is_some() {
            path_d(&mut courts, &a.pts, true);
        }
        after_public = (a.kind == AreaKind::Public || a.kind == AreaKind::Works && a.pts.len() > 3).then_some(&a.pts[..]);
    }
    if !courts.is_empty() {
        let _ = write!(s, "<path d=\"{courts}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>", ink.plaza, ink.wall);
    }
    for k in [DotKind::Grave, DotKind::Tree, DotKind::Pine, DotKind::Palm, DotKind::Stall, DotKind::Well, DotKind::Ship] {
        dots(&mut s, plan, &ink, k);
    }
    lines(&mut s, plan, LineKind::Palisade, ink.wall, 0.0, " stroke-dasharray=\"4 3\"");
    lines(&mut s, plan, LineKind::Wall, ink.wall, 0.0, "");
    dots(&mut s, plan, &ink, DotKind::Tower);

    s.push_str("<g class=\"lod2\">");
    labels(&mut s, plan, &ink, LabelKind::Street, (u * 1.05).max(6.0));
    s.push_str("</g><g class=\"lod1\">");
    labels(&mut s, plan, &ink, LabelKind::Square, (u * 1.5).max(7.0));
    s.push_str("</g>");
    labels(&mut s, plan, &ink, LabelKind::Water, u * 3.4);
    labels(&mut s, plan, &ink, LabelKind::Road, u * 2.2);
    labels(&mut s, plan, &ink, LabelKind::District, u * 2.7);
    for m in &plan.landmarks {
        let r = u * 1.9;
        let _ = write!(s, "<g class=\"town-mark\" data-n=\"{}\"><circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\"/>", m.number, m.at[0], m.at[1], ink.marker, ink.paper, r * 0.18);
        text(&mut s, [m.at[0], m.at[1] + r * 0.08], r * 1.2, ink.paper, "text-anchor=\"middle\" dominant-baseline=\"middle\" font-weight=\"bold\"", &m.number.to_string());
        s.push_str("</g>");
    }
    s.push_str("</g>");
    let _ = write!(s, "<rect x=\"{:.0}\" y=\"{:.0}\" width=\"{:.0}\" height=\"{:.0}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.1}\"/>", -e, -e, e * 2.0, e * 2.0, ink.text, u * 0.5);

    // ── Заголовок.
    text(&mut s, [-e, -e - head * 0.48], u * 7.0, ink.text, "font-weight=\"bold\"", &plan.name);
    let summary = format!(
        "{} · {} · около {} жителей · зданий на плане: {}",
        plan.tier.name(),
        if plan.tier == SettlementTier::Village { village_role(plan.role) } else { role_name(plan.role) },
        thousands(plan.population),
        thousands(plan.buildings as u32)
    );
    text(&mut s, [-e, -e - head * 0.16], u * 2.8, ink.text, "", &summary);

    // ── Легенда справа.
    let lx = e + pad * 1.5;
    let mut y = -e + u * 3.5;
    let line = u * 4.4;
    if !plan.landmarks.is_empty() {
        text(&mut s, [lx, y], u * 3.4, ink.text, "font-weight=\"bold\"", "Примечательные места");
        y += line * 1.2;
        for m in &plan.landmarks {
            let _ = write!(s, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{}\"/>", lx + u * 1.9, y - u * 0.9, u * 1.8, ink.marker);
            text(&mut s, [lx + u * 1.9, y - u * 0.8], u * 2.1, ink.paper, "text-anchor=\"middle\" dominant-baseline=\"middle\"", &m.number.to_string());
            text(&mut s, [lx + u * 5.2, y], u * 2.8, ink.text, "", &m.name);
            y += line;
        }
        y += line * 0.6;
    }
    text(&mut s, [lx, y], u * 3.4, ink.text, "font-weight=\"bold\"", "Обозначения");
    y += line * 1.1;
    let has = |k: AreaKind| plan.areas.iter().any(|a| a.kind == k);
    let swatches: [(AreaKind, &str, &str); 7] = [
        (AreaKind::House, ink.house, "Жилые дома"),
        (AreaKind::Manor, ink.manor, "Усадьбы знати и купцов"),
        (AreaKind::Works, ink.works, "Мастерские и склады"),
        (AreaKind::Public, ink.public, "Главные здания"),
        (AreaKind::Plaza, ink.plaza, "Площади и рынки"),
        (AreaKind::Park, ink.park, "Парки и сады"),
        (AreaKind::Field, ink.field, "Поля"),
    ];
    for (kind, color, name) in swatches {
        if has(kind) {
            let _ = write!(s, "<rect x=\"{lx:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{color}\" stroke=\"{}\" stroke-width=\"{:.1}\"/>", y - u * 2.2, u * 3.8, u * 2.6, ink.wall, u * 0.2);
            text(&mut s, [lx + u * 5.2, y], u * 2.6, ink.text, "", name);
            y += line * 0.9;
        }
    }
    text(&mut s, [lx, y + u], u * 2.4, ink.text, "", &format!("Улиц и переулков: {}", thousands(plan.streets as u32)));
    text(&mut s, [lx, y + u * 4.4], u * 2.4, ink.text, "", &format!("Площадей: {} · парков: {}", plan.squares, plan.parks));

    // ── Масштаб и север.
    let bar = nice_length(side * 0.7);
    let by = e - u * 3.0;
    let _ = write!(s, "<rect x=\"{lx:.1}\" y=\"{by:.1}\" width=\"{bar:.1}\" height=\"{:.1}\" fill=\"{}\"/>", u, ink.text);
    let _ = write!(s, "<rect x=\"{:.1}\" y=\"{by:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\"/>", lx + bar * 0.5, bar * 0.5 - u * 0.2, u * 0.8, ink.paper);
    text(&mut s, [lx, by - u * 1.2], u * 2.5, ink.text, "", &format!("{} м", bar as u32));
    let (nx, ny) = (lx + side - u * 6.0, by - u * 2.0);
    let mut arrow = String::new();
    path_d(&mut arrow, &[[nx, ny - u * 7.0], [nx + u * 2.2, ny + u * 1.5], [nx, ny - u * 0.4], [nx - u * 2.2, ny + u * 1.5]], true);
    let _ = write!(s, "<path d=\"{arrow}\" fill=\"{}\"/>", ink.text);
    text(&mut s, [nx, ny - u * 8.2], u * 3.0, ink.text, "text-anchor=\"middle\" font-weight=\"bold\"", "С");
    s.push_str("</svg>");
    s
}
