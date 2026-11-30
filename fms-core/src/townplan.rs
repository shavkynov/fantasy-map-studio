//! План поселения: улицы, площади, кварталы, укрепления и окрестности.
//!
//! Берег, река и направления дорог берутся с карты мира, размер и устройство — из типа
//! и специализации поселения. Координаты — метры от центра: `x` на восток, `y` на юг.
//! Результат детерминирован по seed мира и поселению.

use crate::biomes::Biome;
use crate::civilization::{RouteKind, Settlement, SettlementRole, SettlementTier};
use crate::planet::Planet;
use crate::rng::{Noise, Rng};
use std::f64::consts::{PI, TAU};

pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaKind {
    Field,
    FieldPale,
    Spoil,
    /// Земля внутри поселения (по ней идут переулки).
    Ground,
    /// Двор квартала.
    Block,
    Park,
    Plaza,
    Pond,
    Sea,
    Pier,
    House,
    /// Богатые дома и усадьбы.
    Manor,
    /// Склады, мастерские, казармы.
    Works,
    /// Дворцы, храмы и прочие главные здания.
    Public,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Furrow,
    River,
    Road,
    MainStreet,
    Street,
    Path,
    Bridge,
    Wall,
    Palisade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DotKind {
    Tree,
    Pine,
    Palm,
    Rock,
    Sand,
    Tower,
    Well,
    Stall,
    Ship,
    Grave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelKind {
    District,
    Square,
    Street,
    Road,
    Water,
}

#[derive(Clone, Debug)]
pub struct Area {
    pub kind: AreaKind,
    pub pts: Vec<P>,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub kind: LineKind,
    pub width: f64,
    pub pts: Vec<P>,
}

#[derive(Clone, Copy, Debug)]
pub struct Dot {
    pub kind: DotKind,
    pub at: P,
    pub r: f64,
}

#[derive(Clone, Debug)]
pub struct Label {
    pub kind: LabelKind,
    pub text: String,
    pub at: P,
    /// Угол наклона в градусах (по часовой стрелке).
    pub angle: f64,
}

#[derive(Clone, Debug)]
pub struct Landmark {
    pub number: usize,
    pub name: String,
    pub at: P,
}

#[derive(Clone, Debug)]
pub struct TownPlan {
    pub name: String,
    pub tier: SettlementTier,
    pub role: SettlementRole,
    pub population: u32,
    /// Половина стороны квадрата плана, м.
    pub extent_m: f64,
    pub areas: Vec<Area>,
    pub lines: Vec<Line>,
    pub dots: Vec<Dot>,
    pub labels: Vec<Label>,
    pub landmarks: Vec<Landmark>,
    pub buildings: usize,
    pub streets: usize,
    pub squares: usize,
    pub parks: usize,
    pub walled: bool,
}

// ── Геометрия ───────────────────────────────────────────────────────

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}
fn unit(a: P) -> P {
    let l = len(a).max(1e-9);
    [a[0] / l, a[1] / l]
}
fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn polar(angle: f64, r: f64) -> P {
    [angle.cos() * r, angle.sin() * r]
}

fn signed_area(p: &[P]) -> f64 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
        * 0.5
}

fn centroid(p: &[P]) -> P {
    let n = p.len().max(1) as f64;
    p.iter().fold([0.0, 0.0], |s, &q| add(s, mul(q, 1.0 / n)))
}

/// Отсекает многоугольник полуплоскостью `dot(p, n) <= c`.
fn clip(poly: &[P], n: P, c: f64) -> Vec<P> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (da, db) = (dot(a, n) - c, dot(b, n) - c);
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            out.push(lerp(a, b, da / (da - db)));
        }
    }
    out
}

/// Сдвигает каждое ребро выпуклого многоугольника внутрь на свою величину.
fn inset(poly: &[P], widths: impl Fn(usize) -> f64) -> Vec<P> {
    let mut out = poly.to_vec();
    let sign = signed_area(poly).signum();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let d = unit(sub(b, a));
        if len(sub(b, a)) < 0.5 {
            continue;
        }
        // Внешняя нормаль ребра.
        let n = [d[1] * sign, -d[0] * sign];
        out = clip(&out, n, dot(a, n) - widths(i));
        if out.len() < 3 {
            return Vec::new();
        }
    }
    out
}

fn shrink(poly: &[P], d: f64) -> Vec<P> {
    inset(poly, |_| d)
}

/// Режет многоугольник поперёк длинной стороны, оставляя зазор `gap`.
fn split(poly: &[P], gap: f64, rng: &mut Rng) -> Option<(Vec<P>, Vec<P>)> {
    let mut best = (0.0, [1.0, 0.0]);
    for i in 0..poly.len() {
        let e = sub(poly[(i + 1) % poly.len()], poly[i]);
        if len(e) > best.0 {
            best = (len(e), unit(e));
        }
    }
    let d = best.1;
    let (lo, hi) = poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &p| {
        (lo.min(dot(p, d)), hi.max(dot(p, d)))
    });
    let at = lo + (hi - lo) * rng.range(0.4, 0.6);
    let skew = rng.range(-0.08, 0.08);
    let n = unit([d[0] - d[1] * skew, d[1] + d[0] * skew]);
    let c = dot(centroid(poly), n) + (at - dot(centroid(poly), d));
    let a = clip(poly, n, c - gap * 0.5);
    let b = clip(poly, mul(n, -1.0), -c - gap * 0.5);
    (a.len() >= 3 && b.len() >= 3).then_some((a, b))
}

fn subdivide(poly: Vec<P>, max_area: f64, gap: f64, rng: &mut Rng, out: &mut Vec<Vec<P>>, depth: u32) {
    if depth < 9 && signed_area(&poly).abs() > max_area * rng.range(0.8, 1.35) {
        if let Some((a, b)) = split(&poly, gap, rng) {
            subdivide(a, max_area, gap, rng, out, depth + 1);
            subdivide(b, max_area, gap, rng, out, depth + 1);
            return;
        }
    }
    out.push(poly);
}

fn cottage(lot: &[P], rng: &mut Rng) -> Vec<P> {
    let along = (0..lot.len())
        .map(|i| sub(lot[(i + 1) % lot.len()], lot[i]))
        .max_by(|a, b| len(*a).total_cmp(&len(*b)))
        .map_or([1.0, 0.0], unit);
    let c = centroid(lot);
    let (u, v) = (mul(along, rng.range(5.0, 7.5)), mul([-along[1], along[0]], rng.range(3.4, 4.6)));
    vec![add(add(c, u), v), add(sub(c, u), v), sub(sub(c, u), v), sub(add(c, u), v)]
}

fn dist_to_polyline(p: P, line: &[P]) -> f64 {
    line.windows(2)
        .map(|w| {
            let ab = sub(w[1], w[0]);
            let t = (dot(sub(p, w[0]), ab) / dot(ab, ab).max(1e-9)).clamp(0.0, 1.0);
            len(sub(p, lerp(w[0], w[1], t)))
        })
        .fold(f64::INFINITY, f64::min)
}

fn resample(line: &[P], step: f64) -> Vec<P> {
    let mut out = Vec::new();
    for w in line.windows(2) {
        let n = (len(sub(w[1], w[0])) / step).ceil().max(1.0) as usize;
        out.extend((0..n).map(|k| lerp(w[0], w[1], k as f64 / n as f64)));
    }
    out.extend(line.last().copied());
    out
}

// ── Местность из карты мира ─────────────────────────────────────────

/// Дорога, выходящая из поселения: направление (радианы в осях плана) и куда ведёт.
pub struct Road {
    pub angle: f64,
    pub to: String,
    pub sea: bool,
}

/// Местность вокруг поселения. Направления — в осях плана (восток, юг).
pub struct Site {
    /// Направление на море или озеро.
    pub coast: Option<P>,
    pub lake: bool,
    /// Направление течения реки.
    pub river: Option<P>,
    /// Направление от поселения на русло; без него сторона выбирается случайно.
    pub river_side: Option<P>,
    pub river_name: Option<String>,
    pub roads: Vec<Road>,
    pub hilly: bool,
    pub biome: Biome,
    pub cold: bool,
    pub dry: bool,
}

/// Вектор от клетки `a` к клетке `b` в осях плана (восток, юг).
fn heading(planet: &Planet, a: usize, b: usize) -> P {
    let g = &planet.grid;
    let ((ax, ay), (bx, by)) = (g.xy(a), g.xy(b));
    let dlon = (g.lon_deg(bx) - g.lon_deg(ax) + 540.0).rem_euclid(360.0) - 180.0;
    [dlon * g.lat_rad(ay).cos(), g.lat_deg(ay) - g.lat_deg(by)]
}

fn survey(planet: &Planet, st: &Settlement) -> Site {
    let g = &planet.grid;
    let hy = &planet.hydrology;
    let (x, y) = g.xy(st.cell);

    let mut water = [0.0, 0.0];
    let (mut near, mut lakes, mut seas) = (false, 0, 0);
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for dy in -2i64..=2 {
        for dx in -2i64..=2 {
            let yy = (y as i64 + dy).clamp(0, g.h as i64 - 1) as usize;
            let c = g.idx(g.wrap_x(x as isize + dx as isize), yy);
            if hy.is_ocean[c] != 0 || hy.is_lake[c] != 0 {
                let d = ((dx * dx + dy * dy) as f64).sqrt().max(0.5);
                water = add(water, mul(unit([dx as f64, dy as f64]), 1.0 / (d * d)));
                if dx.abs() <= 1 && dy.abs() <= 1 {
                    near = true;
                    if hy.is_lake[c] != 0 {
                        lakes += 1;
                    } else {
                        seas += 1;
                    }
                }
            } else if dx.abs() <= 1 && dy.abs() <= 1 {
                lo = lo.min(planet.erosion.elevation_km[c]);
                hi = hi.max(planet.erosion.elevation_km[c]);
            }
        }
    }
    let coast = (near || st.is_port) && len(water) > 1e-6;
    let coast = coast.then(|| unit(water));

    let river = st.river_access.then(|| {
        let mut c = st.cell;
        for _ in 0..4 {
            let r = hy.receiver[c];
            if r < 0 || r as usize == c {
                break;
            }
            c = r as usize;
        }
        let d = heading(planet, st.cell, c);
        if len(d) > 1e-6 {
            unit(d)
        } else {
            [0.3, 0.95]
        }
    });
    let river_name = planet
        .hydrology
        .rivers
        .iter()
        .position(|r| r.cells.contains(&st.cell))
        .and_then(|i| planet.names.rivers.get(i).map(|n| n.to_string()));

    let settlements = &planet.civilization.settlements;
    let name_of = |id: u32| settlements.get(id as usize).map(|s| s.name.clone()).unwrap_or_default();
    let mut roads: Vec<Road> = Vec::new();
    for route in &planet.civilization.trade_routes {
        let (other, cells): (u32, Vec<usize>) = if route.from_settlement == st.id {
            (route.to_settlement, route.cells.clone())
        } else if route.to_settlement == st.id {
            (route.from_settlement, route.cells.iter().rev().copied().collect())
        } else {
            continue;
        };
        if cells.len() < 2 {
            continue;
        }
        let d = heading(planet, st.cell, cells[3.min(cells.len() - 1)]);
        let kinds = if route.from_settlement == st.id {
            route.segments.first()
        } else {
            route.segments.last()
        };
        if len(d) > 1e-6 {
            roads.push(Road { angle: d[1].atan2(d[0]), to: name_of(other), sea: kinds == Some(&RouteKind::SeaLane) });
        }
    }
    if roads.iter().all(|r| r.sea) {
        // Путей нет (не построены) — тропы к ближайшим соседям.
        let here = g.unit_vec(x, y);
        let mut others: Vec<(f64, &Settlement)> = settlements
            .iter()
            .filter(|s| s.id != st.id)
            .map(|s| {
                let (sx, sy) = g.xy(s.cell);
                (g.spherical_dist_km(here, g.unit_vec(sx, sy)), s)
            })
            .collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, s) in others.into_iter().take(3) {
            let d = heading(planet, st.cell, s.cell);
            roads.push(Road { angle: d[1].atan2(d[0]), to: s.name.clone(), sea: false });
        }
    }

    let biome = planet.biomes.biome[st.cell];
    Site {
        coast,
        lake: lakes > seas,
        river,
        river_side: None,
        river_name,
        roads,
        hilly: hi - lo > 0.5 || planet.erosion.elevation_km[st.cell] > 1.4,
        biome,
        cold: matches!(biome, Biome::Tundra | Biome::PolarDesert | Biome::IceSheet | Biome::BorealForest | Biome::Alpine),
        dry: matches!(biome, Biome::HotDesert | Biome::ColdDesert | Biome::SaltFlat),
    }
}

/// Вода на плане: море по одну сторону берега, река, пруд оазиса.
struct Water {
    coast: Option<(P, f64)>,
    river: Option<(P, f64, f64)>,
    pond: Option<(P, f64)>,
    noise: Noise,
    radius: f64,
}

impl Water {
    /// Смещение берега или русла в точке с координатой `s` вдоль него.
    fn wobble(&self, s: f64, seed_row: f64) -> f64 {
        let k = self.radius;
        self.noise.fbm(s / (k * 0.55), seed_row, 0.5, 4) * k * 0.16
    }

    fn shore(&self, n: P, dist: f64, s: f64) -> P {
        let t = [-n[1], n[0]];
        add(mul(n, dist + self.wobble(s, 3.7)), mul(t, s))
    }

    fn river_at(&self, d: P, off: f64, s: f64) -> P {
        let n = [-d[1], d[0]];
        add(mul(d, s), mul(n, off + self.wobble(s, 9.1) * 1.6))
    }

    fn sea(&self, p: P, margin: f64) -> bool {
        self.coast.is_some_and(|(n, dist)| dot(p, n) > dist + self.wobble(dot(p, [-n[1], n[0]]), 3.7) - margin)
    }

    fn in_river(&self, p: P, margin: f64) -> bool {
        self.river.is_some_and(|(d, off, width)| {
            let n = [-d[1], d[0]];
            (dot(p, n) - off - self.wobble(dot(p, d), 9.1) * 1.6).abs() < width * 0.5 + margin
        })
    }

    fn wet(&self, p: P, margin: f64) -> bool {
        self.sea(p, margin)
            || self.in_river(p, margin)
            || self.pond.is_some_and(|(c, r)| len(sub(p, c)) < r + margin)
    }

    fn wet_poly(&self, poly: &[P], margin: f64) -> bool {
        let c = centroid(poly);
        (0..poly.len()).any(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let n = (len(sub(b, a)) / 12.0).ceil().clamp(1.0, 60.0) as usize;
            let m = (len(sub(a, c)) / 12.0).ceil().clamp(1.0, 60.0) as usize;
            (0..n).any(|k| self.wet(lerp(a, b, k as f64 / n as f64), margin))
                || (0..m).any(|k| self.wet(lerp(a, c, k as f64 / m as f64), margin))
        }) || self.wet(c, margin)
    }
}

// ── Устройство по типу поселения ────────────────────────────────────

struct Spec {
    /// Радиус застройки, м.
    radius: f64,
    /// Границы колец улиц в долях радиуса; первое — главная площадь.
    rings: &'static [f64],
    radials: usize,
    block_area: f64,
    lot_area: f64,
    main_w: f64,
    street_w: f64,
    lane_w: f64,
    markets: usize,
    parks: usize,
    districts: usize,
    extent_k: f64,
    population: (f64, f64),
}

fn spec(tier: SettlementTier) -> Spec {
    match tier {
        SettlementTier::Village => Spec {
            radius: 210.0, rings: &[0.15, 0.52, 1.0], radials: 6, block_area: 2600.0, lot_area: 330.0,
            main_w: 9.0, street_w: 6.0, lane_w: 3.5, markets: 0, parks: 0, districts: 0, extent_k: 2.0,
            population: (150.0, 700.0),
        },
        SettlementTier::Town => Spec {
            radius: 390.0, rings: &[0.11, 0.33, 0.63, 1.0], radials: 8, block_area: 3000.0, lot_area: 260.0,
            main_w: 12.0, street_w: 7.0, lane_w: 4.0, markets: 1, parks: 1, districts: 3, extent_k: 1.65,
            population: (900.0, 3500.0),
        },
        SettlementTier::City => Spec {
            radius: 700.0, rings: &[0.085, 0.23, 0.42, 0.66, 1.0], radials: 12, block_area: 3600.0, lot_area: 260.0,
            main_w: 15.0, street_w: 9.0, lane_w: 4.5, markets: 3, parks: 4, districts: 5, extent_k: 1.45,
            population: (6000.0, 16000.0),
        },
        SettlementTier::Metropolis => Spec {
            radius: 1050.0, rings: &[0.07, 0.18, 0.31, 0.47, 0.7, 1.0], radials: 16, block_area: 4600.0, lot_area: 330.0,
            main_w: 19.0, street_w: 11.0, lane_w: 5.0, markets: 6, parks: 9, districts: 7, extent_k: 1.35,
            population: (22000.0, 48000.0),
        },
        SettlementTier::Capital => Spec {
            radius: 1550.0, rings: &[0.065, 0.15, 0.25, 0.37, 0.52, 0.72, 1.0], radials: 22, block_area: 5600.0, lot_area: 420.0,
            main_w: 26.0, street_w: 14.0, lane_w: 6.0, markets: 8, parks: 18, districts: 10, extent_k: 1.3,
            population: (60000.0, 140000.0),
        },
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    Homes,
    Market,
    Park,
    Landmark(usize),
}

struct Cell {
    poly: Vec<P>,
    widths: Vec<f64>,
    ring: usize,
    mid: P,
    dry: bool,
    use_: Use,
}

struct Radial {
    angle: f64,
    /// С какого кольца начинается улица.
    from: usize,
    road: Option<usize>,
}

const STREET_NAMES: [&str; 36] = [
    "Кузнечная", "Соборная", "Торговая", "Гончарная", "Мельничная", "Садовая", "Ткацкая", "Пекарская",
    "Старая", "Княжья", "Колодезная", "Купеческая", "Плотницкая", "Кожевенная", "Свечная", "Медовая",
    "Стрелецкая", "Каменная", "Липовая", "Звонарская", "Бондарная", "Писчая", "Конюшенная", "Златарная",
    "Рыбная", "Соляная", "Оружейная", "Полевая", "Горшечная", "Лекарская", "Книжная", "Сенная",
    "Дубовая", "Вышняя", "Нижняя", "Посадская",
];

fn pick_unused<'a>(list: &[&'a str], used: &mut Vec<&'a str>, rng: &mut Rng) -> &'a str {
    let free: Vec<&str> = list.iter().copied().filter(|s| !used.contains(s)).collect();
    let pick = if free.is_empty() { list[rng.usize(list.len())] } else { free[rng.usize(free.len())] };
    used.push(pick);
    pick
}

/// Угол надписи вдоль отрезка так, чтобы текст не оказывался вверх ногами.
fn text_angle(a: P, b: P) -> f64 {
    let mut deg = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
    if deg > 90.0 {
        deg -= 180.0;
    } else if deg < -90.0 {
        deg += 180.0;
    }
    deg
}

/// Строит план поселения `id`. `None`, если такого поселения нет.
pub fn generate(planet: &Planet, id: u32) -> Option<TownPlan> {
    let st = planet.civilization.settlements.iter().find(|s| s.id == id)?;
    Some(generate_at(planet, st, survey(planet, st), None))
}

/// План по заранее известной местности; `people` задаёт число жителей явно.
pub fn generate_at(planet: &Planet, st: &Settlement, site: Site, people_known: Option<u32>) -> TownPlan {
    let sp = spec(st.tier);
    let mut rng = Rng::sub(&planet.seed, &format!("town|{}|{}", st.cell, st.name));
    let big = st.tier >= SettlementTier::City;
    let r = sp.radius;
    let extent = r * sp.extent_k;

    let mut water = Water {
        coast: None,
        river: None,
        pond: None,
        noise: Noise::new(&mut Rng::sub(&planet.seed, &format!("town-water|{}", st.cell))),
        radius: r,
    };
    if let Some(n) = site.coast {
        let port = st.role == SettlementRole::Port || st.is_port;
        water.coast = Some((n, r * if port { 0.56 } else { 0.86 }));
    }
    if let Some(flow) = site.river {
        // У моря река впадает в него.
        let d = site.coast.unwrap_or(flow);
        let width = match st.tier {
            SettlementTier::Village => 14.0,
            SettlementTier::Town => 24.0,
            SettlementTier::City => 42.0,
            SettlementTier::Metropolis => 62.0,
            SettlementTier::Capital => 84.0,
        };
        let random = if rng.next() < 0.5 { 1.0 } else { -1.0 };
        let side = site.river_side.map_or(random, |to| if dot(to, [-d[1], d[0]]) < 0.0 { -1.0 } else { 1.0 });
        water.river = Some((d, side * r * 0.3, width));
    }
    if st.role == SettlementRole::OasisTown && water.coast.is_none() && water.river.is_none() {
        water.pond = Some((polar(rng.range(0.0, TAU), r * 0.42), r * 0.17));
    }

    let mut plan = TownPlan {
        name: st.name.clone(),
        tier: st.tier,
        role: st.role,
        population: 0,
        extent_m: extent,
        areas: Vec::new(),
        lines: Vec::new(),
        dots: Vec::new(),
        labels: Vec::new(),
        landmarks: Vec::new(),
        buildings: 0,
        streets: 0,
        squares: 0,
        parks: 0,
        walled: false,
    };
    let (lo, hi) = sp.population;
    let t = (st.population_score as f64 / 100.0).clamp(0.0, 1.0);
    let people = lo + (hi - lo) * (0.65 * t + 0.35 * rng.next());
    plan.population = people_known.unwrap_or(((people / 50.0).round() * 50.0) as u32);

    // ── Радиальные улицы: сначала настоящие дороги, затем заполняем промежутки.
    let mut radials: Vec<Radial> = Vec::new();
    let diff = |a: f64, b: f64| ((a - b + PI).rem_euclid(TAU) - PI).abs();
    let seaward = |a: f64| water.coast.is_some_and(|(n, _)| diff(a, n[1].atan2(n[0])) < 0.95);
    for (i, road) in site.roads.iter().enumerate() {
        // Дорога, уходящая «в море», на деле идёт вдоль берега.
        let mut angle = road.angle;
        if let Some((n, _)) = water.coast.filter(|_| seaward(angle)) {
            let shore = n[1].atan2(n[0]);
            let side = if (angle - shore + PI).rem_euclid(TAU) >= PI { 1.0 } else { -1.0 };
            angle = shore + side * 1.05;
        }
        if !road.sea && radials.iter().all(|r| diff(r.angle, angle) > 0.45) && radials.len() < sp.radials - 2 {
            radials.push(Radial { angle: angle.rem_euclid(TAU), from: 0, road: Some(i) });
        }
    }
    // Тракты, ведущие в те же ворота или через воду, дополняем безымянными выездами.
    let min_roads = match st.tier {
        SettlementTier::Village => 2,
        SettlementTier::Town | SettlementTier::City => 3,
        SettlementTier::Metropolis => 4,
        SettlementTier::Capital => 5,
    };
    let start = rng.range(0.0, TAU);
    for k in 0..48 {
        if radials.len() >= min_roads {
            break;
        }
        let a = (start + k as f64 * 2.4).rem_euclid(TAU);
        let apart = if k < 24 { 1.1 } else { 0.7 };
        if !seaward(a) && radials.iter().all(|r| diff(r.angle, a) > apart) {
            radials.push(Radial { angle: a, from: 0, road: Some(usize::MAX) });
        }
    }
    while radials.len() < sp.radials {
        radials.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        let n = radials.len();
        let gap = |i: usize| (radials[(i + 1) % n].angle - radials[i].angle).rem_euclid(TAU);
        let i = (0..n).max_by(|&a, &b| {
            let (ga, gb) = (if n == 1 { TAU } else { gap(a) }, if n == 1 { TAU } else { gap(b) });
            ga.total_cmp(&gb)
        })
        .unwrap_or(0);
        let g = if n == 1 { TAU } else { gap(i) };
        let angle = (radials[i].angle + g * rng.range(0.42, 0.58)).rem_euclid(TAU);
        // Не все переулки доходят до самого центра.
        let from = if big && radials.len() >= sp.radials * 2 / 3 { 2 } else if big && radials.len() >= sp.radials / 2 { 1 } else { 0 };
        radials.push(Radial { angle, from, road: None });
    }
    radials.sort_by(|a, b| a.angle.total_cmp(&b.angle));
    let nr = radials.len();
    let nb = sp.rings.len();

    // ── Узлы уличной сети.
    let stretch = rng.range(0.0, TAU);
    let mut node = vec![vec![[0.0f64; 2]; nr]; nb];
    for (k, row) in node.iter_mut().enumerate() {
        for (j, p) in row.iter_mut().enumerate() {
            let base = radials[j].angle;
            let wob = if k == 0 { 0.0 } else { rng.range(-0.28, 0.28) / nr as f64 };
            let lumpy = 1.0 + 0.1 * (2.0 * (base - stretch)).cos() + rng.range(-0.055, 0.055);
            *p = polar(base + wob, r * sp.rings[k] * lumpy);
        }
    }
    // Узлы ещё не начавшихся улиц лежат на прямой между соседними.
    for k in 1..nb {
        let active: Vec<usize> = (0..nr).filter(|&j| radials[j].from < k).collect();
        for j in 0..nr {
            if radials[j].from < k || active.len() < 2 {
                continue;
            }
            let after = active.iter().position(|&a| a > j).unwrap_or(0);
            let (a, b) = (active[(after + active.len() - 1) % active.len()], active[after]);
            let span = (radials[b].angle - radials[a].angle).rem_euclid(TAU).max(1e-6);
            let t = (radials[j].angle - radials[a].angle).rem_euclid(TAU) / span;
            node[k][j] = lerp(node[k][a], node[k][b], t);
        }
    }

    // ── Ячейки между улицами.
    let mut cells: Vec<Cell> = Vec::new();
    for k in 0..nb - 1 {
        let active: Vec<usize> = (0..nr).filter(|&j| radials[j].from <= k).collect();
        for (ai, &a) in active.iter().enumerate() {
            let b = active[(ai + 1) % active.len()];
            let mut span = vec![a];
            let mut j = a;
            while j != b {
                j = (j + 1) % nr;
                span.push(j);
            }
            let mut poly = vec![node[k][a], node[k][b]];
            poly.extend(span.iter().rev().map(|&j| node[k + 1][j]));
            let w = |j: usize| if radials[j].road.is_some() { sp.main_w } else { sp.street_w };
            let mut widths = vec![sp.street_w * 0.5, w(b) * 0.5];
            widths.extend((0..span.len() - 1).map(|_| sp.street_w * 0.5));
            widths.push(w(a) * 0.5);
            let mid = centroid(&poly);
            let dry = !water.wet(mid, 8.0);
            cells.push(Cell { poly, widths, ring: k, mid, dry, use_: Use::Homes });
        }
    }

    // ── Назначение ячеек: достопримечательности, рынки, парки.
    let taken_dirs = |cells: &[Cell]| -> Vec<P> { cells.iter().filter(|c| c.use_ != Use::Homes).map(|c| c.mid).collect() };
    let choose = |cells: &[Cell], rings: (usize, usize), toward: Option<P>, rng: &mut Rng| -> Option<usize> {
        let used = taken_dirs(cells);
        let mut best = None;
        let mut best_score = f64::NEG_INFINITY;
        for (i, c) in cells.iter().enumerate() {
            if c.use_ != Use::Homes || !c.dry || water.wet_poly(&c.poly, 4.0) || c.ring < rings.0 || c.ring > rings.1 {
                continue;
            }
            let apart = used.iter().map(|&u| len(sub(u, c.mid))).fold(r, f64::min) / r;
            let pull = toward.map_or(0.0, |d| dot(unit(c.mid), d));
            let score = apart * 2.0 + pull * 1.5 + rng.next() * 0.5;
            if score > best_score {
                best_score = score;
                best = Some(i);
            }
        }
        best
    };

    let last = nb - 2;
    let inner = 1.min(last);
    let sea_dir = water.coast.map(|(n, _)| n);
    let river_dir = water.river.map(|(d, off, _)| mul([-d[1], d[0]], off.signum()));
    let high = sea_dir.map_or([0.0, -1.0], |n| mul(n, -1.0));
    let gate_dir = radials.iter().find(|r| r.road.is_some()).map(|r| polar(r.angle, 1.0));
    // (название, кольца, притяжение, парк вместо застройки)
    let mut wanted: Vec<(String, (usize, usize), Option<P>, bool)> = Vec::new();
    let mut want = |name: &str, rings: (usize, usize), toward: Option<P>, green: bool| {
        wanted.push((name.to_string(), rings, toward, green));
    };
    let temple = if site.dry { "Храм Солнца" } else if site.coast.is_some() { "Храм Прилива" } else { "Главный храм" };
    if st.tier == SettlementTier::Capital {
        want("Королевский дворец", (3, 4), Some(high), false);
        want("Кафедральный собор", (2, 3), None, false);
        want("Академия и библиотека", (3, 4), None, false);
        want("Большая арена", (4.min(last), last), None, false);
        want("Монетный двор", (2, 3), None, false);
        want("Арсенал и казармы", (last, last), gate_dir, false);
        want("Палата гильдий", (2, 3), None, false);
        want("Лечебница", (3.min(last), last), None, false);
        want("Городское кладбище", (last, last), Some(high), true);
    } else if st.tier == SettlementTier::Metropolis {
        want("Ратуша", (1, 1), None, false);
        want(temple, (1, 2), Some(high), false);
        want("Торговые палаты", (1, 2), None, false);
        want("Цитадель", (last, last), Some(high), false);
        want("Казармы стражи", (last, last), gate_dir, false);
        want("Театр", (2, 3), None, false);
        want("Кладбище", (last, last), None, true);
    } else if st.tier == SettlementTier::City {
        want("Ратуша", (inner, 1), None, false);
        want(temple, (1, 2), Some(high), false);
        want("Казармы стражи", (last, last), gate_dir, false);
        want("Гильдейский дом", (1, 2), None, false);
        want("Кладбище", (last, last), None, true);
    } else if st.tier == SettlementTier::Town {
        want(temple, (1, 1), Some(high), false);
        want("Управа", (1, 1), None, false);
        want("Постоялый двор", (last, last), gate_dir, false);
    } else {
        want("Святилище", (1, 1), Some(high), false);
        want("Дом старосты", (0, 0), None, false);
        want("Кузница", (1, 1), gate_dir, false);
    }
    // У деревни свой скромный набор построек.
    match st.role {
        SettlementRole::Port if st.tier == SettlementTier::Village && sea_dir.is_some() => want("Лодочный двор", (1, last), sea_dir, false),
        SettlementRole::RiverHub if st.tier == SettlementTier::Village && river_dir.is_some() => want("Водяная мельница", (1, last), river_dir, false),
        SettlementRole::MiningTown if st.tier == SettlementTier::Village => want("Рудный двор", (last, last), None, false),
        _ if st.tier == SettlementTier::Village && st.role != SettlementRole::PassFortress => {}
        SettlementRole::PassFortress => want("Крепость на перевале", (inner, last), Some(high), false),
        SettlementRole::MiningTown => {
            want("Плавильни", (last, last), river_dir, false);
            want("Рудный двор", (last, last), None, false);
        }
        SettlementRole::MarketTown => want("Торговые ряды", (inner, 2.min(last)), gate_dir, false),
        SettlementRole::OasisTown => want("Караван-сарай", (last, last), gate_dir, false),
        SettlementRole::Port if sea_dir.is_some() => {
            want("Портовые склады", (inner, last), sea_dir, false);
            want("Таможня", (inner, last), sea_dir, false);
        }
        SettlementRole::RiverHub if river_dir.is_some() => {
            want("Речные склады", (inner, last), river_dir, false);
            want("Водяная мельница", (inner, last), river_dir, false);
        }
        _ => {}
    }

    let mut names: Vec<(String, bool)> = Vec::new();
    for (name, rings, toward, green) in wanted {
        let rings = (rings.0.min(last), rings.1.min(last));
        let found = choose(&cells, rings, toward, &mut rng).or_else(|| choose(&cells, (inner, last), toward, &mut rng));
        if let Some(i) = found {
            cells[i].use_ = Use::Landmark(names.len());
            names.push((name, green));
        }
    }
    for m in 0..sp.markets {
        let rings = if m == 0 { (inner, inner) } else { (1.min(last), (2 + m / 2).min(last)) };
        if let Some(i) = choose(&cells, rings, None, &mut rng) {
            cells[i].use_ = Use::Market;
        }
    }
    for p in 0..sp.parks {
        let rings = ((1 + p % 3).min(last), last);
        if let Some(i) = choose(&cells, rings, None, &mut rng) {
            cells[i].use_ = Use::Park;
        }
    }

    // ── Окрестности: поля, лес, пустыня.
    let noise = Noise::new(&mut Rng::sub(&planet.seed, &format!("town-land|{}", st.cell)));
    let road_lines: Vec<Vec<P>> = radials
        .iter()
        .enumerate()
        .filter(|(_, rd)| rd.road.is_some())
        .map(|(j, rd)| {
            let mut pts: Vec<P> = (0..nb).map(|k| node[k][j]).collect();
            let mut dist = len(node[nb - 1][j]);
            let mut angle = rd.angle;
            while dist < extent * 1.5 {
                dist += r * 0.2;
                angle += rng.range(-0.045, 0.045);
                pts.push(polar(angle, dist));
            }
            pts
        })
        .collect();
    let field_size = if st.tier == SettlementTier::Village { r * 0.3 } else { 95.0 + r * 0.04 };
    let fertile = !site.dry && !matches!(site.biome, Biome::Tundra | Biome::PolarDesert | Biome::IceSheet | Biome::Alpine);
    let wooded = !site.dry && (st.timber_score > 0.35 || matches!(site.biome, Biome::BorealForest | Biome::TemperateForest | Biome::TemperateRainforest | Biome::TropicalSeasonalForest | Biome::TropicalRainforest));
    let steps = (extent * 2.0 / field_size).ceil() as i64;
    for gy in 0..steps {
        for gx in 0..steps {
            let c = [
                -extent + (gx as f64 + 0.5 + rng.range(-0.15, 0.15)) * field_size,
                -extent + (gy as f64 + 0.5 + rng.range(-0.15, 0.15)) * field_size,
            ];
            if len(c) < r * 1.18 || water.wet(c, field_size * 0.6) || road_lines.iter().any(|l| dist_to_polyline(c, l) < field_size * 0.45) {
                continue;
            }
            let n = noise.fbm(c[0] / (r * 0.8), c[1] / (r * 0.8), 0.3, 3);
            let green_near_water = water.wet(c, r * 0.35);
            if wooded && n > 0.08 {
                for _ in 0..14 {
                    let p = [c[0] + rng.range(-0.55, 0.55) * field_size, c[1] + rng.range(-0.55, 0.55) * field_size];
                    if !water.wet(p, 6.0) {
                        let kind = if site.cold { DotKind::Pine } else { DotKind::Tree };
                        plan.dots.push(Dot { kind, at: p, r: rng.range(4.0, 7.5) });
                    }
                }
            } else if site.hilly && n < -0.12 {
                for _ in 0..3 {
                    let p = [c[0] + rng.range(-0.5, 0.5) * field_size, c[1] + rng.range(-0.5, 0.5) * field_size];
                    plan.dots.push(Dot { kind: DotKind::Rock, at: p, r: rng.range(8.0, 17.0) });
                }
            } else if (fertile && len(c) < r * 1.9 && rng.next() < 0.8) || (site.dry && green_near_water) {
                let a = (c[1].atan2(c[0]) / 0.6).round() * 0.6 + rng.range(-0.12, 0.12);
                let (u, v) = (polar(a, field_size * 0.43), polar(a + PI * 0.5, field_size * rng.range(0.3, 0.43)));
                let quad = vec![add(add(c, u), v), add(sub(c, u), v), sub(sub(c, u), v), sub(add(c, u), v)];
                if water.wet_poly(&quad, 3.0) {
                    continue;
                }
                let kind = if rng.next() < 0.5 { AreaKind::Field } else { AreaKind::FieldPale };
                for s in [-0.6, -0.2, 0.2, 0.6] {
                    let o = mul(v, s);
                    plan.lines.push(Line { kind: LineKind::Furrow, width: 1.4, pts: vec![add(add(c, o), mul(u, 0.9)), add(sub(c, mul(u, 0.9)), o)] });
                }
                plan.areas.push(Area { kind, pts: quad });
            } else if site.dry {
                for _ in 0..6 {
                    let p = [c[0] + rng.range(-0.5, 0.5) * field_size, c[1] + rng.range(-0.5, 0.5) * field_size];
                    plan.dots.push(Dot { kind: DotKind::Sand, at: p, r: rng.range(2.0, 3.5) });
                }
            } else if rng.next() < 0.5 {
                let kind = if site.cold { DotKind::Pine } else { DotKind::Tree };
                plan.dots.push(Dot { kind, at: c, r: rng.range(3.5, 6.0) });
            }
        }
    }
    if st.role == SettlementRole::MiningTown {
        let a = radials[rng.usize(nr)].angle + 0.35;
        for k in 0..5 {
            let c = polar(a + rng.range(-0.3, 0.3), r * (1.2 + 0.07 * k as f64));
            if water.wet(c, r * 0.12) {
                continue;
            }
            let rad = r * rng.range(0.05, 0.1);
            let pts = (0..9).map(|i| add(c, polar(i as f64 / 9.0 * TAU, rad * rng.range(0.7, 1.2)))).collect();
            plan.areas.push(Area { kind: AreaKind::Spoil, pts });
            if k == 0 {
                plan.landmarks.push(Landmark { number: 0, name: "Шахты и отвалы".into(), at: c });
            }
        }
    }

    // ── Земля поселения и дороги за его пределами.
    let ground: Vec<P> = (0..nr).map(|j| mul(node[nb - 1][j], 1.035)).collect();
    plan.areas.push(Area { kind: AreaKind::Ground, pts: ground });
    for line in &road_lines {
        plan.lines.push(Line { kind: LineKind::Road, width: sp.main_w * 0.8, pts: line.clone() });
    }

    // ── Улицы.
    for (j, rd) in radials.iter().enumerate() {
        let pts: Vec<P> = (rd.from..nb).map(|k| node[k][j]).collect();
        let (kind, width) = if rd.road.is_some() { (LineKind::MainStreet, sp.main_w) } else { (LineKind::Street, sp.street_w) };
        plan.lines.push(Line { kind, width, pts });
        plan.streets += 1;
    }
    for row in node.iter().take(nb) {
        let mut pts = row.clone();
        pts.push(row[0]);
        plan.lines.push(Line { kind: LineKind::Street, width: sp.street_w, pts });
        plan.streets += 1;
    }

    // ── Застройка.
    let squares_names = ["Хлебная", "Рыбная", "Сенная", "Соляная", "Конная", "Мясная", "Цветочная", "Суконная", "Дровяная", "Гончарная"];
    let park_names = ["Княжий сад", "Липовый парк", "Старая роща", "Сад роз", "Вишнёвый сад", "Аптекарский огород", "Дубрава", "Лебяжий пруд", "Тихий сад", "Кедровый парк",
        "Яблоневый сад", "Берёзовая роща", "Звёздный сад", "Сад фонтанов", "Ивовый луг", "Оленья роща", "Сиреневый сад", "Соколиный парк"];
    let mut used_squares = Vec::new();
    let mut used_parks = Vec::new();
    let wealth_dir = high;
    for c in &cells {
        let land = inset(&c.poly, |i| c.widths[i.min(c.widths.len() - 1)]);
        if land.len() < 3 {
            continue;
        }
        let frac = sp.rings[c.ring + 1];
        // Под площадь, парк или здание в крупной ячейке берётся только часть.
        let cap = sp.block_area
            * match c.use_ {
                Use::Homes => f64::INFINITY,
                Use::Market => 3.2,
                Use::Park => 5.0,
                Use::Landmark(i) => {
                    let (name, green) = &names[i];
                    if st.tier <= SettlementTier::Town {
                        1.4
                    } else if name.contains("дворец") || name.contains("Крепость") || name.contains("Цитадель") {
                        11.0
                    } else if name.contains("собор") || name.contains("арена") || name.contains("Академия") || name.contains("храм") {
                        6.0
                    } else if *green {
                        4.5
                    } else {
                        3.2
                    }
                }
            };
        let mut homes: Vec<Vec<P>> = Vec::new();
        let mut special: Vec<P> = Vec::new();
        if c.use_ == Use::Homes {
            homes.push(land);
        } else {
            let mut pieces = Vec::new();
            if signed_area(&land).abs() > cap * 1.3 {
                subdivide(land, cap, sp.street_w * 0.8, &mut rng, &mut pieces, 0);
            } else {
                pieces.push(land);
            }
            let score = |q: &Vec<P>| {
                let wet = if water.wet_poly(q, 4.0) { 1e9 } else { 0.0 };
                wet + len(sub(centroid(q), c.mid)) - signed_area(q).abs().sqrt()
            };
            let best = (0..pieces.len()).min_by(|&a, &b| score(&pieces[a]).total_cmp(&score(&pieces[b]))).unwrap_or(0);
            for (i, q) in pieces.into_iter().enumerate() {
                if i == best {
                    special = q;
                } else {
                    homes.push(q);
                }
            }
        }
        let at = if special.is_empty() { c.mid } else { centroid(&special) };
        let area = signed_area(&special).abs();
        match c.use_ {
            Use::Market => {
                if water.wet_poly(&special, 3.0) {
                    homes.push(std::mem::take(&mut special));
                } else {
                let step = (area.sqrt() / 6.0).clamp(7.0, 22.0);
                plan.areas.push(Area { kind: AreaKind::Plaza, pts: special.clone() });
                let stalls = shrink(&special, step);
                if stalls.len() >= 3 {
                    for _ in 0..26 {
                        let (a, b) = (stalls[rng.usize(stalls.len())], stalls[rng.usize(stalls.len())]);
                        let p = lerp(at, lerp(a, b, rng.next()), rng.range(0.2, 0.95));
                        plan.dots.push(Dot { kind: DotKind::Stall, at: p, r: (step * 0.22).min(4.0) });
                    }
                }
                let name = pick_unused(&squares_names, &mut used_squares, &mut rng);
                plan.labels.push(Label { kind: LabelKind::Square, text: format!("{name} пл."), at: at, angle: 0.0 });
                plan.squares += 1;
                }
            }
            Use::Park => {
                if water.wet_poly(&special, 3.0) {
                    homes.push(std::mem::take(&mut special));
                } else {
                plan.areas.push(Area { kind: AreaKind::Park, pts: special.clone() });
                let n = special.len();
                plan.lines.push(Line { kind: LineKind::Path, width: sp.lane_w * 0.7, pts: vec![special[0], at, special[n / 2]] });
                for _ in 0..((area / 420.0) as usize).clamp(8, 90) {
                    let (a, b) = (special[rng.usize(n)], special[rng.usize(n)]);
                    let p = lerp(at, lerp(a, b, rng.next()), rng.range(0.1, 0.92));
                    let kind = if site.dry { DotKind::Palm } else if site.cold { DotKind::Pine } else { DotKind::Tree };
                    plan.dots.push(Dot { kind, at: p, r: rng.range(3.5, 6.5) });
                }
                let name = pick_unused(&park_names, &mut used_parks, &mut rng);
                plan.labels.push(Label { kind: LabelKind::Square, text: name.to_string(), at: at, angle: 0.0 });
                plan.parks += 1;
                }
            }
            Use::Landmark(i) => {
                let (name, green) = &names[i];
                plan.landmarks.push(Landmark { number: 0, name: name.clone(), at: at });
                if *green {
                    plan.areas.push(Area { kind: AreaKind::Park, pts: special.clone() });
                    for _ in 0..60 {
                        let (a, b) = (special[rng.usize(special.len())], special[rng.usize(special.len())]);
                        let p = lerp(at, lerp(a, b, rng.next()), rng.range(0.1, 0.9));
                        plan.dots.push(Dot { kind: DotKind::Grave, at: p, r: 2.2 });
                    }
                } else {
                    plan.areas.push(Area { kind: AreaKind::Plaza, pts: special.clone() });
                    // Главное здание с двором и пристройками.
                    let hall: Vec<P> = special.iter().map(|&p| lerp(at, p, 0.62)).collect();
                    let kind = if name.contains("склад") || name.contains("Плавиль") || name.ends_with(" двор") || name.contains("Казарм") || name.contains("Кузниц") || name.contains("мельниц") {
                        AreaKind::Works
                    } else {
                        AreaKind::Public
                    };
                    if !water.wet_poly(&hall, 2.0) {
                        plan.areas.push(Area { kind, pts: hall.clone() });
                        let court: Vec<P> = hall.iter().map(|&p| lerp(at, p, 0.38)).collect();
                        if area > 2500.0 {
                            plan.areas.push(Area { kind: AreaKind::Plaza, pts: court });
                        }
                        let fort = name.contains("Крепость") || name.contains("Цитадель") || name.contains("дворец");
                        if fort {
                            let mut ring: Vec<P> = special.iter().map(|&p| lerp(at, p, 0.93)).collect();
                            for &p in &ring {
                                plan.dots.push(Dot { kind: DotKind::Tower, at: p, r: sp.street_w * 0.6 });
                            }
                            ring.push(ring[0]);
                            plan.lines.push(Line { kind: LineKind::Wall, width: sp.lane_w * 0.8, pts: ring });
                        }
                    }
                }
            }
            Use::Homes => {}
        }
        for land in homes {
            if land.len() < 3 {
                continue;
            }
                let outer = c.ring == last;
                let rich = big && (frac < 0.3 || (frac < 0.7 && dot(unit(c.mid), wealth_dir) > 0.75));
                let works = big && outer && river_dir.or(sea_dir).is_some_and(|d| dot(unit(c.mid), d) > 0.8);
                let block_area = sp.block_area * if rich { 1.5 } else if outer { 1.25 } else { 1.0 };
                let mut blocks = Vec::new();
                subdivide(land, block_area, sp.lane_w, &mut rng, &mut blocks, 0);
                // Каждый разрез квартала — ещё один переулок.
                plan.streets += blocks.len().saturating_sub(1);
                for block in blocks {
                    if water.wet_poly(&block, 5.0) {
                        // У воды квартал неполный: оставляем только сухие дома.
                        if water.wet(centroid(&block), 5.0) {
                            continue;
                        }
                    } else {
                        plan.areas.push(Area { kind: AreaKind::Block, pts: block.clone() });
                    }
                    let front = shrink(&block, 1.0);
                    if front.len() < 3 {
                        continue;
                    }
                    let lot = sp.lot_area * if rich { 2.1 } else if works { 1.8 } else if outer { 0.85 } else { 1.0 };
                    let mut lots = Vec::new();
                    subdivide(front.clone(), lot, 0.0, &mut rng, &mut lots, 0);
                    let sparse = match st.tier {
                        SettlementTier::Village => 0.38 + 0.2 * frac,
                        SettlementTier::Town => 0.06 + 0.22 * frac * frac,
                        _ => 0.03 + 0.1 * frac * frac,
                    };
                    for l in lots {
                        // Дворы внутри квартала не выходят на улицу — там сады.
                        let mid = centroid(&l);
                        let mut edge = front.clone();
                        edge.push(front[0]);
                        let inside = dist_to_polyline(mid, &edge) > lot.sqrt() * 1.15;
                        if inside || rng.next() < sparse {
                            if !water.wet(mid, 6.0) && rng.next() < 0.35 {
                                let kind = if site.dry { DotKind::Palm } else { DotKind::Tree };
                                plan.dots.push(Dot { kind, at: mid, r: rng.range(2.5, 4.5) });
                            }
                            continue;
                        }
                        let house = if st.tier == SettlementTier::Village {
                            // Деревенские избы — отдельные прямоугольники вдоль улицы.
                            cottage(&l, &mut rng)
                        } else {
                            shrink(&l, if rich { 2.8 } else { 1.1 })
                        };
                        if house.len() < 3 || signed_area(&house).abs() < 25.0 || water.wet_poly(&house, 4.0) {
                            continue;
                        }
                        let kind = if rich { AreaKind::Manor } else if works { AreaKind::Works } else { AreaKind::House };
                        plan.areas.push(Area { kind, pts: house });
                        plan.buildings += 1;
                    }
                }
        }
    }

    // Главная площадь.
    let square = shrink(&node[0], sp.main_w * 0.3);
    if square.len() >= 3 && !water.wet_poly(&square, 2.0) {
        plan.areas.push(Area { kind: AreaKind::Plaza, pts: square });
        let (name, label) = match st.tier {
            SettlementTier::Village => ("Сельский сход", "Площадь схода"),
            SettlementTier::Capital => ("Тронная площадь", "Тронная пл."),
            _ => ("Главная площадь", "Главная пл."),
        };
        plan.dots.push(Dot { kind: DotKind::Well, at: [0.0, 0.0], r: (r * sp.rings[0] * 0.14).clamp(2.5, 11.0) });
        plan.labels.push(Label { kind: LabelKind::Square, text: label.into(), at: [0.0, r * sp.rings[0] * 0.45], angle: 0.0 });
        plan.landmarks.insert(0, Landmark { number: 0, name: name.into(), at: [0.0, -r * sp.rings[0] * 0.35] });
        plan.squares += 1;
    }

    // Предместья и хутора вдоль дорог.
    let suburb = if st.tier == SettlementTier::Village { 9 } else { 22 };
    for line in &road_lines {
        let pts = resample(line, 18.0);
        let mut placed = 0;
        for w in pts.windows(2) {
            let d = len(w[0]);
            if d < r * 1.12 || d > r * 1.7 || placed >= suburb || rng.next() < 0.5 {
                continue;
            }
            let along = unit(sub(w[1], w[0]));
            let side = if rng.next() < 0.5 { 1.0 } else { -1.0 };
            let c = add(w[0], mul([-along[1], along[0]], side * (sp.main_w * 0.5 + rng.range(11.0, 19.0))));
            let (u, v) = (mul(along, rng.range(5.0, 8.0)), mul([-along[1], along[0]], rng.range(4.0, 6.0)));
            let house = vec![add(add(c, u), v), add(sub(c, u), v), sub(sub(c, u), v), sub(add(c, u), v)];
            if !water.wet_poly(&house, 5.0) {
                plan.areas.push(Area { kind: AreaKind::House, pts: house });
                plan.buildings += 1;
                placed += 1;
            }
        }
    }

    // ── Вода поверх застройки и улиц.
    if let Some((n, dist)) = water.coast {
        let mut pts: Vec<P> = (-80..=80).map(|i| water.shore(n, dist, i as f64 / 80.0 * extent * 2.2)).collect();
        let t = [-n[1], n[0]];
        pts.push(add(mul(t, extent * 2.2), mul(n, extent * 3.0)));
        pts.push(add(mul(t, -extent * 2.2), mul(n, extent * 3.0)));
        plan.areas.push(Area { kind: AreaKind::Sea, pts });
        let at = add(mul(n, (dist + extent) * 0.5 + r * 0.06), mul(t, r * 0.25));
        let text = if site.lake { "Озеро" } else { "Море" };
        plan.labels.push(Label { kind: LabelKind::Water, text: text.into(), at, angle: text_angle([0.0, 0.0], t) });
    }
    if let Some((d, off, width)) = water.river {
        // У моря река заканчивается в устье.
        let mut pts: Vec<P> = (0..=200).map(|i| water.river_at(d, off, -extent * 1.5 + i as f64 / 200.0 * extent * 3.0)).collect();
        if let Some(mouth) = pts.iter().position(|&p| water.sea(p, width * 0.4)) {
            pts.truncate(mouth + 1);
        }
        plan.lines.push(Line { kind: LineKind::River, width, pts });
        let s = -r * 0.9;
        let (a, b) = (water.river_at(d, off, s - 40.0), water.river_at(d, off, s + 40.0));
        let text = site.river_name.clone().map_or("Река".to_string(), |n| format!("р. {}", n.trim_start_matches("р. ")));
        plan.labels.push(Label { kind: LabelKind::Water, text, at: lerp(a, b, 0.5), angle: text_angle(a, b) });
        // Мосты там, где улицы пересекают реку.
        let ring_bridges: &[usize] = match st.tier {
            SettlementTier::City => &[2],
            SettlementTier::Metropolis => &[2, 4],
            SettlementTier::Capital => &[1, 3, 5],
            _ => &[],
        };
        let mut crossing: Vec<(Vec<P>, f64)> = road_lines.iter().map(|l| (l.clone(), sp.main_w)).collect();
        for &k in ring_bridges {
            let mut pts = node[k.min(nb - 1)].clone();
            pts.push(pts[0]);
            crossing.push((pts, sp.street_w));
        }
        if road_lines.iter().all(|l| !resample(l, 6.0).iter().any(|&p| water.in_river(p, 0.0))) {
            let n = [-d[1], d[0]];
            let c = water.river_at(d, off, 0.0);
            crossing.push((vec![sub(c, mul(n, width)), add(c, mul(n, width))], sp.street_w));
        }
        let mut count = 0;
        for (line, w) in crossing {
            let mut span: Vec<P> = Vec::new();
            for p in resample(&line, 5.0) {
                if water.in_river(p, 6.0) && !water.sea(p, 0.0) {
                    span.push(p);
                } else if !span.is_empty() {
                    if span.len() > 1 {
                        plan.lines.push(Line { kind: LineKind::Bridge, width: w, pts: std::mem::take(&mut span) });
                        count += 1;
                    }
                    span.clear();
                }
            }
        }
        if count > 0 && st.tier != SettlementTier::Village {
            if let Some(b) = plan.lines.iter().find(|l| l.kind == LineKind::Bridge) {
                let at = b.pts[b.pts.len() / 2];
                plan.landmarks.push(Landmark { number: 0, name: "Большой мост".into(), at });
            }
        }
    }
    if let Some((c, rad)) = water.pond {
        let pts = (0..28).map(|i| add(c, polar(i as f64 / 28.0 * TAU, rad * (1.0 + 0.16 * noise.fbm(i as f64 * 0.4, 2.0, 0.0, 2))))).collect();
        plan.areas.push(Area { kind: AreaKind::Pond, pts });
        for _ in 0..40 {
            let p = add(c, polar(rng.range(0.0, TAU), rad * rng.range(1.08, 1.5)));
            plan.dots.push(Dot { kind: DotKind::Palm, at: p, r: rng.range(4.0, 7.0) });
        }
        plan.labels.push(Label { kind: LabelKind::Water, text: "Оазис".into(), at: c, angle: 0.0 });
    }

    // ── Порт: причалы и суда.
    if let Some((n, dist)) = water.coast {
        let t = [-n[1], n[0]];
        let piers: i32 = match (st.role == SettlementRole::Port || st.is_port, st.tier) {
            (false, _) => 1,
            (true, SettlementTier::Village) => 2,
            (true, SettlementTier::Town) => 4,
            (true, SettlementTier::City) => 7,
            (true, SettlementTier::Metropolis) => 11,
            (true, SettlementTier::Capital) => 13,
        };
        let length = (r * 0.13).clamp(28.0, 130.0);
        let width = (r * 0.012).clamp(4.0, 11.0);
        for i in 0..piers {
            let s = (i as f64 - (piers - 1) as f64 * 0.5) * (r * 1.1 / piers.max(6) as f64);
            if water.in_river(water.shore(n, dist, s), width * 2.0) {
                continue;
            }
            let root = sub(water.shore(n, dist, s), mul(n, 6.0));
            let tip = add(root, mul(n, length * rng.range(0.7, 1.15)));
            let side = mul(t, width * 0.5);
            plan.areas.push(Area { kind: AreaKind::Pier, pts: vec![add(root, side), add(tip, side), sub(tip, side), sub(root, side)] });
            if rng.next() < 0.7 {
                let at = add(lerp(root, tip, rng.range(0.55, 0.95)), mul(t, width * 1.9));
                plan.dots.push(Dot { kind: DotKind::Ship, at, r: width * 1.5 });
            }
        }
        if piers > 1 {
            let at = water.shore(n, dist + length * 0.5, 0.0);
            plan.landmarks.push(Landmark { number: 0, name: "Гавань".into(), at });
        }
    }

    // ── Стены.
    let wall_kind = match (st.tier, st.role) {
        (SettlementTier::Village, SettlementRole::PassFortress) | (SettlementTier::Town, _) => Some(LineKind::Palisade),
        (SettlementTier::Village, _) => None,
        _ => Some(LineKind::Wall),
    };
    let mut walls: Vec<(usize, LineKind)> = wall_kind.map(|k| (nb - 1, k)).into_iter().collect();
    if st.tier == SettlementTier::Capital {
        walls.push((3, LineKind::Wall));
    }
    for (level, kind) in walls {
        plan.walled = true;
        let wall: Vec<P> = (0..nr).map(|j| mul(node[level][j], 1.03)).collect();
        let width = if kind == LineKind::Wall { (r * 0.006).clamp(4.0, 8.5) } else { 3.0 };
        let gate = sp.main_w * 1.3;
        let gates: Vec<P> = (0..nr).filter(|&j| radials[j].road.is_some()).map(|j| wall[j]).collect();
        let mut closed = wall.clone();
        closed.push(wall[0]);
        let mut run: Vec<P> = Vec::new();
        for p in resample(&closed, 4.0) {
            let open = water.wet(p, 3.0) || gates.iter().any(|&g| len(sub(g, p)) < gate);
            if !open {
                run.push(p);
            } else if !run.is_empty() {
                if run.len() > 1 {
                    plan.lines.push(Line { kind, width, pts: std::mem::take(&mut run) });
                }
                run.clear();
            }
        }
        if run.len() > 1 {
            plan.lines.push(Line { kind, width, pts: run });
        }
        let tower = width * 1.15;
        for (j, &p) in wall.iter().enumerate() {
            if radials[j].road.is_some() {
                // Две башни по сторонам ворот.
                let t = unit([-p[1], p[0]]);
                for s in [-1.0, 1.0] {
                    let at = add(p, mul(t, s * gate));
                    if !water.wet(at, 3.0) {
                        plan.dots.push(Dot { kind: DotKind::Tower, at, r: tower * 1.25 });
                    }
                }
            } else if !water.wet(p, 3.0) {
                plan.dots.push(Dot { kind: DotKind::Tower, at: p, r: tower });
            }
        }
    }

    // ── Названия: дороги, улицы, районы.
    let mut used_streets: Vec<&str> = Vec::new();
    let mut line_i = 0;
    for (j, rd) in radials.iter().enumerate() {
        if let Some(ri) = rd.road {
            let line = &road_lines[line_i];
            line_i += 1;
            // Подпись дороги — там, где она выходит из застройки, но ещё на листе.
            let fits = |p: P| p[0].abs() < extent * 0.84 && p[1].abs() < extent * 0.9 && !water.wet(p, 12.0);
            let pts = resample(line, 10.0);
            if let Some(k) = (0..pts.len().saturating_sub(4)).filter(|&k| len(pts[k]) > r * 1.12 && fits(pts[k])).max_by(|&a, &b| {
                len(pts[a]).min(r * 1.3).total_cmp(&len(pts[b]).min(r * 1.3)).then(b.cmp(&a))
            }) {
                if let Some(to) = site.roads.get(ri).map(|r| &r.to).filter(|t| !t.is_empty()) {
                    plan.labels.push(Label { kind: LabelKind::Road, text: format!("Дорога · {to}"), at: pts[k], angle: text_angle(pts[k], pts[k + 4]) });
                }
            }
        }
        let k = (rd.from + nb) / 2;
        let (a, b) = (node[k.min(nb - 2)][j], node[k.min(nb - 2) + 1][j]);
        let at = lerp(a, b, 0.5);
        if !water.wet(at, 6.0) {
            let name = pick_unused(&STREET_NAMES, &mut used_streets, &mut rng);
            plan.labels.push(Label { kind: LabelKind::Street, text: format!("{name} ул."), at, angle: text_angle(a, b) });
        }
    }
    if big {
        let ring_names = ["Внутреннее кольцо", "Старое кольцо", "Средний вал", "Купеческое кольцо", "Новое кольцо", "Стенная ул."];
        for (k, row) in node.iter().enumerate().skip(1) {
            let j = (k * 5) % nr;
            let (a, b) = (row[j], row[(j + 1) % nr]);
            if len(sub(a, b)) > 90.0 && !water.wet(lerp(a, b, 0.5), 6.0) {
                let name = ring_names[(k - 1).min(ring_names.len() - 1)];
                plan.labels.push(Label { kind: LabelKind::Street, text: name.into(), at: lerp(a, b, 0.5), angle: text_angle(a, b) });
            }
        }
    }
    if sp.districts > 0 {
        let mut pool: Vec<(&str, Option<P>)> = Vec::new();
        if let Some(d) = sea_dir {
            pool.push(("Портовая слобода", Some(d)));
        }
        if let Some(d) = river_dir {
            pool.push(("Заречье", Some(d)));
        }
        if st.role == SettlementRole::MiningTown {
            pool.push(("Рудничный посад", None));
        }
        if big {
            pool.push(("Верхний город", Some(wealth_dir)));
        }
        for n in ["Ремесленный конец", "Торговая сторона", "Кузнечная слобода", "Гончарный конец", "Посад", "Ткацкий двор", "Стрелецкая слобода", "Новый город", "Кожевники", "Садовая сторона"] {
            pool.push((n, None));
        }
        plan.labels.push(Label { kind: LabelKind::District, text: "Старый город".into(), at: [0.0, -r * sp.rings[1] * 0.85], angle: 0.0 });
        let mut taken: Vec<f64> = Vec::new();
        let start = rng.range(0.0, TAU);
        for (i, (name, dir)) in pool.into_iter().take(sp.districts - 1).enumerate() {
            let want = dir.map_or(start + i as f64 * 2.4, |d| d[1].atan2(d[0]));
            let angle = (0..24)
                .map(|k| want + (if k % 2 == 0 { 1.0 } else { -1.0 }) * ((k + 1) / 2) as f64 * 0.27)
                .find(|&a| {
                    let at = polar(a, r * if i % 2 == 0 { 0.74 } else { 0.55 });
                    taken.iter().all(|&t| diff(a, t) > TAU / sp.districts as f64 * 0.7)
                        && !water.wet(at, 20.0)
                        && plan.landmarks.iter().all(|l| len(sub(l.at, at)) > r * 0.13)
                });
            let Some(angle) = angle else { continue };
            let dist = r * if i % 2 == 0 { 0.74 } else { 0.55 };
            let at = polar(angle, dist);
            taken.push(angle);
            plan.labels.push(Label { kind: LabelKind::District, text: name.into(), at, angle: 0.0 });
        }
    }
    for (i, l) in plan.landmarks.iter_mut().enumerate() {
        l.number = i + 1;
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inset_and_clip_keep_polygons_inside() {
        let sq = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        let s = shrink(&sq, 10.0);
        assert!((signed_area(&s).abs() - 6400.0).abs() < 1e-6);
        let rev: Vec<P> = sq.iter().rev().copied().collect();
        assert!((signed_area(&shrink(&rev, 10.0)).abs() - 6400.0).abs() < 1e-6);
        assert!(shrink(&sq, 60.0).is_empty());
    }
}
