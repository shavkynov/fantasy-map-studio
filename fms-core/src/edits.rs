//! Ручные правки рельефа: пользователь грубо мажет кистью, а здесь мазок превращается
//! в изрезанный природный берег, шельф или хребет. Климат, реки, биомы и ресурсы
//! затем считаются конвейером заново, поэтому правка не отличается от родного рельефа.
//! Всё детерминировано по seed и самим мазкам.

use crate::grid::Grid;
use crate::rng::{Noise, Rng};

/// Наибольшее число мазков в одном мире.
pub const MAX_STROKES: usize = 120;
/// Наибольшее суммарное число точек во всех мазках.
pub const MAX_POINTS: usize = 2000;
/// Пределы радиуса кисти, км.
pub const RADIUS_KM: (f64, f64) = (50.0, 1200.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Нарастить сушу.
    Land,
    /// Затопить: заливы, проливы, озёра.
    Water,
    /// Россыпь островов.
    Islands,
    /// Горный хребет (только по суше).
    Mountains,
    /// Сгладить горы до равнины.
    Plain,
}

impl Tool {
    pub fn code(self) -> char {
        match self {
            Tool::Land => 'l',
            Tool::Water => 'w',
            Tool::Islands => 'i',
            Tool::Mountains => 'm',
            Tool::Plain => 'p',
        }
    }

    pub fn from_code(s: &str) -> Option<Tool> {
        Some(match s {
            "l" => Tool::Land,
            "w" => Tool::Water,
            "i" => Tool::Islands,
            "m" => Tool::Mountains,
            "p" => Tool::Plain,
            _ => return None,
        })
    }
}

/// Один мазок кистью: ломаная по широте и долготе.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub tool: Tool,
    pub radius_km: f64,
    /// Точки `(широта, долгота)` в градусах.
    pub points: Vec<(f64, f64)>,
}

/// Разбирает строку правок: мазки через `~`, внутри `инструмент.радиус.широта.долгота…`,
/// координаты — целые десятые доли градуса. Испорченные мазки пропускаются.
pub fn parse(text: &str) -> Vec<Stroke> {
    let mut out = Vec::new();
    let mut total = 0usize;
    for part in text.split('~') {
        if out.len() >= MAX_STROKES || total >= MAX_POINTS {
            break;
        }
        let mut it = part.split('.');
        let Some(tool) = it.next().and_then(Tool::from_code) else { continue };
        let Some(radius) = it.next().and_then(|v| v.parse::<i32>().ok()) else { continue };
        let nums: Vec<i32> = it.map_while(|v| v.parse::<i32>().ok()).collect();
        let points: Vec<(f64, f64)> = nums
            .chunks_exact(2)
            .take(MAX_POINTS - total)
            .map(|p| (p[0].clamp(-900, 900) as f64 / 10.0, p[1].clamp(-1800, 1800) as f64 / 10.0))
            .collect();
        if points.is_empty() {
            continue;
        }
        total += points.len();
        out.push(Stroke { tool, radius_km: (radius as f64).clamp(RADIUS_KM.0, RADIUS_KM.1), points });
    }
    out
}

/// Обратное к [`parse`] — каноническая запись правок.
pub fn encode(strokes: &[Stroke]) -> String {
    let parts: Vec<String> = strokes
        .iter()
        .map(|s| {
            let mut t = format!("{}.{}", s.tool.code(), s.radius_km.round() as i32);
            for &(lat, lon) in &s.points {
                t.push_str(&format!(".{}.{}", (lat * 10.0).round() as i32, (lon * 10.0).round() as i32));
            }
            t
        })
        .collect();
    parts.join("~")
}

fn unit(lat: f64, lon: f64) -> [f64; 3] {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()]
}

fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn to_geo(u: [f64; 3]) -> (f64, f64) {
    (u[2].clamp(-1.0, 1.0).asin().to_degrees(), u[1].atan2(u[0]).to_degrees())
}

fn smooth01(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Точки вдоль ломаной с шагом не больше `step_km`.
fn densify(grid: &Grid, points: &[(f64, f64)], step_km: f64) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    for &(lat, lon) in points {
        let b = unit(lat, lon);
        if let Some(&a) = out.last() {
            let n = (grid.spherical_dist_km(a, b) / step_km).ceil().clamp(1.0, 400.0) as usize;
            for k in 1..n {
                let t = k as f64 / n as f64;
                out.push(norm([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]));
            }
        }
        out.push(b);
    }
    out
}

/// Расстояние (км) до ближайшей из точек для клеток не дальше `reach_km`.
fn near_cells(grid: &Grid, samples: &[[f64; 3]], reach_km: f64) -> Vec<(usize, f64)> {
    let mut dist = vec![f64::INFINITY; grid.len()];
    let mut touched = Vec::new();
    let (w, h) = (grid.w as isize, grid.h as isize);
    for &s in samples {
        let (lat, lon) = to_geo(s);
        let cy = ((90.0 - lat) / 180.0 * grid.h as f64 - 0.5).round() as isize;
        let cx = ((lon + 180.0) / 360.0 * grid.w as f64 - 0.5).round() as isize;
        let ry = (reach_km / grid.dy_km()).ceil() as isize + 1;
        for y in (cy - ry).max(0)..=(cy + ry).min(h - 1) {
            let rx = ((reach_km / grid.dx_km(y as usize)).ceil() as isize + 1).min(w / 2);
            for x in (cx - rx)..=(cx + rx) {
                let xx = x.rem_euclid(w) as usize;
                let i = grid.idx(xx, y as usize);
                let d = grid.spherical_dist_km(s, grid.unit_vec(xx, y as usize));
                if d <= reach_km && d < dist[i] {
                    if dist[i].is_infinite() {
                        touched.push(i);
                    }
                    dist[i] = d;
                }
            }
        }
    }
    touched.sort_unstable();
    touched.into_iter().map(|i| (i, dist[i])).collect()
}

/// Применяет один «мазок-пятно» выбранного инструмента.
fn paint(grid: &Grid, elev: &mut [f32], tool: Tool, radius_km: f64, points: &[(f64, f64)], noise: &Noise) {
    let cell_km = grid.dy_km();
    let r = radius_km.max(cell_km * 0.9);
    let mut samples = densify(grid, points, (r * 0.25).max(cell_km * 0.35));
    // Ровно проведённые проливы и хребты чуть извиваются.
    if points.len() > 1 && matches!(tool, Tool::Water | Tool::Mountains) {
        let amp = (r * 0.9).min(cell_km * 1.6) / grid.radius_km;
        let f = grid.radius_km / (cell_km * 5.0);
        for p in samples.iter_mut() {
            let [x, y, z] = [p[0] * f, p[1] * f, p[2] * f];
            *p = norm([
                p[0] + amp * 1.6 * noise.fbm(x + 3.1, y, z, 2),
                p[1] + amp * 1.6 * noise.fbm(x, y + 7.7, z, 2),
                p[2] + amp * 1.6 * noise.fbm(x, y, z - 5.3, 2),
            ]);
        }
    }
    // Крупные выступы берега сравнимы с кистью, мелкие — с клеткой сетки.
    let freq = grid.radius_km / (r * 0.9).max(cell_km * 3.0);
    for (i, d) in near_cells(grid, &samples, r * 2.1) {
        let (x, y) = grid.xy(i);
        let u = grid.unit_vec(x, y);
        let n1 = noise.fbm(u[0] * freq, u[1] * freq, u[2] * freq, 4);
        let fine = grid.radius_km / (cell_km * 2.0);
        let n2 = noise.fbm(u[0] * fine + 11.3, u[1] * fine - 4.7, u[2] * fine + 2.9, 3);
        let t = d / r;
        // Середина мазка применяется всегда, край — изрезан шумом.
        let s = t + (1.15 * n1 + 0.8 * n2) * (0.15 + t).min(1.0);
        let inside = smooth01((1.0 - s) / 0.7);
        let e = elev[i] as f64;
        let new = match tool {
            Tool::Land | Tool::Islands => {
                if s < 1.0 {
                    // Купол с уклоном к берегу даёт стоки рекам.
                    let target = 0.03 + 0.55 * inside + (0.16 * n2 + 0.10 * n1) * inside;
                    e.max(target.max(0.015))
                } else if s < 1.6 && e < 0.0 {
                    // Шельф вокруг новой суши.
                    let k = smooth01((s - 1.0) / 0.6);
                    e.max(-0.08 - 0.9 * k)
                } else {
                    e
                }
            }
            Tool::Water => {
                if s < 1.0 {
                    e.min(-0.06 - 0.85 * inside + 0.05 * n2)
                } else if s < 1.4 && e > 0.0 {
                    // Низменный берег вместо обрыва.
                    let k = smooth01((s - 1.0) / 0.4);
                    e * (0.45 + 0.55 * k)
                } else {
                    e
                }
            }
            Tool::Mountains => {
                if s < 1.0 && e > 0.0 {
                    let ridge = 1.0 - (n2 * 2.2).abs().min(1.0);
                    let lift = smooth01(1.0 - s) * (1.2 + 1.7 * ridge);
                    e.max((e + lift).min(4.8 + 0.8 * n1))
                } else {
                    e
                }
            }
            Tool::Plain => {
                if s < 1.0 && e > 0.0 {
                    let k = smooth01((1.0 - s) / 0.45);
                    let target = e.min(0.22 + 0.12 * n2 + 0.08 * inside);
                    e + (target.max(0.02) - e) * k
                } else {
                    e
                }
            }
        };
        elev[i] = new as f32;
    }
}

/// Накладывает мазки на высоты рельефа по порядку.
pub fn apply(grid: &Grid, elevation_km: &mut [f32], strokes: &[Stroke], seed: &str) {
    if strokes.is_empty() {
        return;
    }
    let noise = Noise::new(&mut Rng::sub(seed, "edits-noise"));
    for st in strokes {
        if st.tool != Tool::Islands {
            paint(grid, elevation_km, st.tool, st.radius_km, &st.points, &noise);
            continue;
        }
        // Архипелаг: цепочка пятен разного размера вокруг линии мазка.
        // Затравка зависит от самого мазка, поэтому отмена других не двигает острова.
        let mut rng = Rng::sub(seed, &format!("edits-islands|{}", encode(std::slice::from_ref(st))));
        let cell_km = grid.dy_km();
        let r = st.radius_km.max(cell_km * 2.0);
        let anchors = densify(grid, &st.points, r * 0.9);
        let step = (anchors.len() / 60).max(1);
        for a in anchors.iter().step_by(step) {
            let (lat, lon) = to_geo(*a);
            let count = 3 + rng.usize(3);
            for k in 0..count {
                let angle = rng.range(0.0, std::f64::consts::TAU);
                let away = if k == 0 { rng.range(0.0, 0.2) } else { rng.range(0.45, 1.15) } * r;
                let size = if k == 0 { rng.range(0.34, 0.48) } else { rng.range(0.14, 0.28) } * r;
                let dlat = (away * angle.sin() / grid.radius_km).to_degrees();
                let dlon = (away * angle.cos() / grid.radius_km).to_degrees() / lat.to_radians().cos().max(0.2);
                let p = ((lat + dlat).clamp(-89.0, 89.0), (lon + dlon + 540.0).rem_euclid(360.0) - 180.0);
                paint(grid, elevation_km, Tool::Islands, size, &[p], &noise);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_encode_round_trip() {
        let text = "l.300.105.-200.110.-210~w.150.0.0";
        let strokes = parse(text);
        assert_eq!(strokes.len(), 2);
        assert_eq!(encode(&strokes), text);
        assert!(parse("x.1.2.3~l~l.abc~l.200").is_empty());
    }

    #[test]
    fn land_and_water_strokes_change_only_their_surroundings() {
        let grid = Grid::new(180, 90, 6371.0);
        let mut e = vec![-3.0f32; grid.len()];
        apply(&grid, &mut e, &parse("l.700.100.200.100.400"), "t");
        let at = |e: &[f32], lat: f64, lon: f64| {
            let y = ((90.0 - lat) / 2.0) as usize;
            let x = ((lon + 180.0) / 2.0) as usize;
            e[grid.idx(x, y)]
        };
        assert!(at(&e, 10.0, 30.0) > 0.0, "середина мазка — суша");
        assert_eq!(at(&e, -40.0, -120.0), -3.0, "далёкий океан не тронут");
        apply(&grid, &mut e, &parse("w.500.100.300"), "t");
        assert!(at(&e, 10.0, 30.0) < 0.0, "вода затапливает сушу");

        let mut again = vec![-3.0f32; grid.len()];
        apply(&grid, &mut again, &parse("l.700.100.200.100.400~w.500.100.300"), "t");
        assert_eq!(e, again, "детерминированность");
    }
}
