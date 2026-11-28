//! Особенности мира, заданные при генерации: древние руины, аномалии и следы катастроф.
//! Катастрофы и аномалии меняют рельеф, климат, биомы, ресурсы и опасность местности
//! (`Biomes::hazard`), которую учитывают расселение и прокладка путей.

use crate::biomes::{Biome, Biomes};
use crate::climate::Climate;
use crate::grid::Grid;
use crate::hydrology::Hydrology;
use crate::rng::{Noise, Rng};
use crate::toponymy;
use std::collections::HashSet;

pub const ANOMALY_KINDS: usize = 6;
pub const CATASTROPHE_KINDS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnomalyKind {
    CrystalFields,
    Blight,
    GiantForest,
    EternalFrost,
    EternalStorm,
    Maelstrom,
}

impl AnomalyKind {
    pub const ALL: [AnomalyKind; ANOMALY_KINDS] = [
        Self::CrystalFields,
        Self::Blight,
        Self::GiantForest,
        Self::EternalFrost,
        Self::EternalStorm,
        Self::Maelstrom,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CatastropheKind {
    Meteor,
    Eruption,
    Sinking,
    Drought,
    Wildfire,
    Plague,
}

impl CatastropheKind {
    pub const ALL: [CatastropheKind; CATASTROPHE_KINDS] = [
        Self::Meteor,
        Self::Eruption,
        Self::Sinking,
        Self::Drought,
        Self::Wildfire,
        Self::Plague,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FeatureKind {
    Ruins,
    Anomaly(AnomalyKind),
    Catastrophe(CatastropheKind),
}

impl FeatureKind {
    pub fn slug(self) -> &'static str {
        use AnomalyKind as A;
        use CatastropheKind as C;
        match self {
            Self::Ruins => "ruins",
            Self::Anomaly(A::CrystalFields) => "crystal",
            Self::Anomaly(A::Blight) => "blight",
            Self::Anomaly(A::GiantForest) => "giantforest",
            Self::Anomaly(A::EternalFrost) => "frost",
            Self::Anomaly(A::EternalStorm) => "storm",
            Self::Anomaly(A::Maelstrom) => "maelstrom",
            Self::Catastrophe(C::Meteor) => "meteor",
            Self::Catastrophe(C::Eruption) => "eruption",
            Self::Catastrophe(C::Sinking) => "sinking",
            Self::Catastrophe(C::Drought) => "drought",
            Self::Catastrophe(C::Wildfire) => "wildfire",
            Self::Catastrophe(C::Plague) => "plague",
        }
    }

    pub fn name(self) -> &'static str {
        use AnomalyKind as A;
        use CatastropheKind as C;
        match self {
            Self::Ruins => "Древние руины",
            Self::Anomaly(A::CrystalFields) => "Кристальные поля",
            Self::Anomaly(A::Blight) => "Проклятая пустошь",
            Self::Anomaly(A::GiantForest) => "Исполинский лес",
            Self::Anomaly(A::EternalFrost) => "Вечная стужа",
            Self::Anomaly(A::EternalStorm) => "Вечная буря",
            Self::Anomaly(A::Maelstrom) => "Великий водоворот",
            Self::Catastrophe(C::Meteor) => "Падение небесного камня",
            Self::Catastrophe(C::Eruption) => "Великое извержение",
            Self::Catastrophe(C::Sinking) => "Ушедшие под воду земли",
            Self::Catastrophe(C::Drought) => "Великая засуха",
            Self::Catastrophe(C::Wildfire) => "Великий пожар",
            Self::Catastrophe(C::Plague) => "Моровое поветрие",
        }
    }

    pub fn description(self) -> &'static str {
        use AnomalyKind as A;
        use CatastropheKind as C;
        match self {
            Self::Ruins => "Остатки забытых поселений и святилищ.",
            Self::Anomaly(A::CrystalFields) => "Земля прорастает самоцветами: богатые залежи.",
            Self::Anomaly(A::Blight) => "Мёртвая почва, здесь не селятся; дороги обходят стороной.",
            Self::Anomaly(A::GiantForest) => "Деревья-великаны и обилие строевого леса.",
            Self::Anomaly(A::EternalFrost) => "Зима не отступает: холод, мерзлота и лёд.",
            Self::Anomaly(A::EternalStorm) => "Буря не утихает: ливни и опасные пути.",
            Self::Anomaly(A::Maelstrom) => "Морская воронка, корабли обходят её.",
            Self::Catastrophe(C::Meteor) => "Кратер с валом и небесное железо.",
            Self::Catastrophe(C::Eruption) => "Новый вулкан с кальдерой и плодородный пепел вокруг.",
            Self::Catastrophe(C::Sinking) => "Суша просела, море и озёра заняли низины.",
            Self::Catastrophe(C::Drought) => "Дожди ушли: степь и пустыня на месте полей.",
            Self::Catastrophe(C::Wildfire) => "Леса выгорели, строевого леса почти нет.",
            Self::Catastrophe(C::Plague) => "Обезлюдевший край с брошенными селениями.",
        }
    }

    fn radius_km(self) -> (f64, f64) {
        use AnomalyKind as A;
        use CatastropheKind as C;
        match self {
            Self::Ruins => (0.0, 0.0),
            Self::Anomaly(A::Maelstrom) => (180.0, 320.0),
            Self::Anomaly(_) => (320.0, 620.0),
            Self::Catastrophe(C::Meteor) => (230.0, 380.0),
            Self::Catastrophe(C::Eruption) => (230.0, 340.0),
            Self::Catastrophe(_) => (420.0, 750.0),
        }
    }
}

/// Сколько и каких особенностей создать.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FeatureParams {
    pub ruins: u8,
    /// Количество по `AnomalyKind::ALL`.
    pub anomalies: [u8; ANOMALY_KINDS],
    /// Количество по `CatastropheKind::ALL`.
    pub catastrophes: [u8; CATASTROPHE_KINDS],
}

impl Default for FeatureParams {
    fn default() -> Self {
        Self { ruins: 8, anomalies: [0; ANOMALY_KINDS], catastrophes: [0; CATASTROPHE_KINDS] }
    }
}

#[derive(Clone, Debug)]
pub struct WorldFeature {
    pub id: u32,
    pub kind: FeatureKind,
    pub name: String,
    pub cell: usize,
    /// Радиус зоны влияния (`0` у руин).
    pub radius_km: f64,
}

fn edge_wobble(noise: &Noise, u: [f64; 3]) -> f64 {
    (1.0 + 0.45 * noise.fbm(u[0] * 22.0, u[1] * 22.0, u[2] * 22.0, 3)).max(0.5)
}

/// Сила влияния особенности в клетке: `1` в центре, `0` за краем (край неровный).
fn each_cell(grid: &Grid, f: &WorldFeature, noise: &Noise, mut apply: impl FnMut(usize, f64, f64)) {
    let (cx, cy) = grid.xy(f.cell);
    let centre = grid.unit_vec(cx, cy);
    let km_per_deg = grid.radius_km * std::f64::consts::PI / 180.0;
    for y in 0..grid.h {
        // Быстрое отсечение строк по широте (максимальный edge_wobble = 1.45, с запасом 1.65).
        if (grid.lat_deg(y) - grid.lat_deg(cy)).abs() * km_per_deg > f.radius_km * 1.65 {
            continue;
        }
        for x in 0..grid.w {
            let u = grid.unit_vec(x, y);
            let d = grid.spherical_dist_km(centre, u);
            let rel = d / (f.radius_km * edge_wobble(noise, u));
            if rel < 1.0 {
                let t = ((1.0 - rel) / 0.35).min(1.0);
                apply(grid.idx(x, y), rel, t * t * (3.0 - 2.0 * t));
            }
        }
    }
}

fn edge_noise(seed: &str) -> Noise {
    Noise::new(&mut Rng::sub(seed, "features-edge"))
}

fn contains_with_noise(grid: &Grid, f: &WorldFeature, u: [f64; 3], noise: &Noise) -> bool {
    if f.radius_km <= 0.0 || f.kind == FeatureKind::Ruins {
        return false;
    }
    let (cx, cy) = grid.xy(f.cell);
    let centre = grid.unit_vec(cx, cy);
    let d = grid.spherical_dist_km(centre, u);
    d < f.radius_km * edge_wobble(noise, u)
}

/// Проверяет, попадает ли точка `u` (единичный вектор на сфере) в зону влияния особенности `f`.
pub fn contains_point(grid: &Grid, f: &WorldFeature, u: [f64; 3], seed: &str) -> bool {
    let noise = edge_noise(seed);
    contains_with_noise(grid, f, u, &noise)
}

/// Возвращает все зоны (кроме руин), накрывающие точку `u` с учётом неровного края.
pub fn features_at_point<'a>(grid: &Grid, features: &'a [WorldFeature], u: [f64; 3], seed: &str) -> Vec<&'a WorldFeature> {
    let noise = edge_noise(seed);
    features
        .iter()
        .filter(|f| contains_with_noise(grid, f, u, &noise))
        .collect()
}

/// Замкнутый контур фактической границы зоны `f` (`steps + 1` точек `(lat_deg, lon_deg)`).
pub fn boundary_ring(grid: &Grid, f: &WorldFeature, seed: &str, steps: usize) -> Vec<(f64, f64)> {
    if steps == 0 || f.radius_km <= 0.0 {
        return Vec::new();
    }
    let noise = edge_noise(seed);
    let (cx, cy) = grid.xy(f.cell);
    let p1 = grid.lat_deg(cy).to_radians();
    let l1 = grid.lon_deg(cx).to_radians();
    (0..=steps)
        .map(|step| {
            let b = (step % steps) as f64 / steps as f64 * std::f64::consts::TAU;
            let mut r = f.radius_km;
            let mut lat = grid.lat_deg(cy);
            let mut lon = grid.lon_deg(cx);
            for _ in 0..4 {
                let d = r / grid.radius_km;
                let p2 = (p1.sin() * d.cos() + p1.cos() * d.sin() * b.cos()).asin();
                let l2 = l1 + (b.sin() * d.sin() * p1.cos()).atan2(d.cos() - p1.sin() * p2.sin());
                let (cp, sp) = (p2.cos(), p2.sin());
                let (cl, sl) = (l2.cos(), l2.sin());
                let u = [cp * cl, cp * sl, sp];
                r = f.radius_km * edge_wobble(&noise, u);
                lat = p2.to_degrees();
                lon = (l2.to_degrees() + 540.0) % 360.0 - 180.0;
            }
            (lat, lon)
        })
        .collect()
}

/// Выбирает центры аномалий и катастроф по исходному рельефу и сразу меняет рельеф
/// (кратер, вулкан, проседание). Вызывается до расчёта климата и гидрологии.
pub fn place_and_shape(grid: &Grid, elevation_km: &mut [f32], params: &FeatureParams, seed: &str) -> Vec<WorldFeature> {
    let mut rng = Rng::sub(seed, "features-place");
    let mut used = HashSet::new();
    let mut out: Vec<WorldFeature> = Vec::new();
    let mut wanted: Vec<FeatureKind> = Vec::new();
    for (i, kind) in CatastropheKind::ALL.iter().enumerate() {
        wanted.extend((0..params.catastrophes[i]).map(|_| FeatureKind::Catastrophe(*kind)));
    }
    for (i, kind) in AnomalyKind::ALL.iter().enumerate() {
        wanted.extend((0..params.anomalies[i]).map(|_| FeatureKind::Anomaly(*kind)));
    }

    for kind in wanted {
        let (r_min, r_max) = kind.radius_km();
        let radius_km = rng.range(r_min, r_max);
        let at_sea = kind == FeatureKind::Anomaly(AnomalyKind::Maelstrom);
        let mut chosen = None;
        for attempt in 0..600 {
            let cell = rng.usize(grid.len());
            let (x, y) = grid.xy(cell);
            if grid.lat_deg(y).abs() > 68.0 {
                continue;
            }
            let e = elevation_km[cell];
            if (at_sea && e > -1.0) || (!at_sea && e < 0.08) {
                continue;
            }
            let u = grid.unit_vec(x, y);
            // Сначала держим зоны раздельно, при нехватке места разрешаем соседство.
            let gap = if attempt < 400 { 1.0 } else { 0.4 };
            let free = out.iter().all(|o| {
                let (ox, oy) = grid.xy(o.cell);
                grid.spherical_dist_km(u, grid.unit_vec(ox, oy)) > (o.radius_km + radius_km) * gap
            });
            if free {
                chosen = Some(cell);
                break;
            }
        }
        let Some(cell) = chosen else { continue };
        let name = toponymy::feature_name(kind, &mut rng, &mut used);
        out.push(WorldFeature { id: out.len() as u32, kind, name, cell, radius_km });
    }

    let noise = edge_noise(seed);
    for f in &out {
        match f.kind {
            FeatureKind::Catastrophe(CatastropheKind::Meteor) => each_cell(grid, f, &noise, |i, rel, _| {
                let bowl = if rel < 0.62 { -1.4 * (1.0 - (rel / 0.62).powi(2)) } else { 0.0 };
                let rim = 0.85 * (-((rel - 0.7) / 0.13).powi(2)).exp();
                elevation_km[i] += (bowl + rim) as f32;
            }),
            FeatureKind::Catastrophe(CatastropheKind::Eruption) => each_cell(grid, f, &noise, |i, rel, _| {
                let cone = 3.0 * (1.0 - rel).powf(1.5);
                let caldera = if rel < 0.2 { -1.3 * (1.0 - rel / 0.2) } else { 0.0 };
                elevation_km[i] += (cone + caldera) as f32;
            }),
            FeatureKind::Catastrophe(CatastropheKind::Sinking) => each_cell(grid, f, &noise, |i, _, s| {
                if elevation_km[i] > 0.0 {
                    // Низины уходят под воду, высокие места остаются островами.
                    elevation_km[i] -= (s * 0.75) as f32;
                }
            }),
            _ => {}
        }
    }
    out
}

/// Аномальный и катастрофический климат. Вызывается до гидрологии.
pub fn apply_climate(grid: &Grid, climate: &mut Climate, features: &[WorldFeature], seed: &str) {
    let noise = edge_noise(seed);
    for f in features {
        match f.kind {
            FeatureKind::Catastrophe(CatastropheKind::Drought) => each_cell(grid, f, &noise, |i, _, s| {
                let k = (1.0 - 0.85 * s) as f32;
                climate.precip_mm[i] *= k;
                climate.precip_jan_mm[i] *= k;
                climate.precip_jul_mm[i] *= k;
                climate.aridity_index[i] *= k;
                let warm = (3.0 * s) as f32;
                climate.temp_c[i] += warm;
                climate.temp_jan_c[i] += warm;
                climate.temp_jul_c[i] += warm;
            }),
            FeatureKind::Anomaly(AnomalyKind::EternalFrost) => each_cell(grid, f, &noise, |i, _, s| {
                let cold = (28.0 * s) as f32;
                climate.temp_c[i] -= cold;
                climate.temp_jan_c[i] -= cold;
                climate.temp_jul_c[i] -= cold;
                climate.permafrost[i] = climate.permafrost[i].max(s as f32);
                if climate.temp_c[i] < -8.0 {
                    climate.glacier[i] = climate.glacier[i].max((0.8 * s) as f32);
                }
            }),
            FeatureKind::Anomaly(AnomalyKind::EternalStorm) => each_cell(grid, f, &noise, |i, _, s| {
                let k = (1.0 + 1.2 * s) as f32;
                climate.precip_mm[i] *= k;
                climate.precip_jan_mm[i] *= k;
                climate.precip_jul_mm[i] *= k;
                climate.aridity_index[i] *= k;
            }),
            _ => {}
        }
    }
}

/// Меняет биомы и плодородие, заполняет карту опасности.
pub fn apply_biomes(grid: &Grid, biomes: &mut Biomes, hydrology: &Hydrology, climate: &Climate, features: &[WorldFeature], seed: &str) {
    use AnomalyKind as A;
    use CatastropheKind as C;
    let noise = edge_noise(seed);
    for f in features {
        if f.kind == FeatureKind::Ruins {
            continue;
        }
        each_cell(grid, f, &noise, |i, rel, s| {
            if f.kind == FeatureKind::Anomaly(A::Maelstrom) {
                if hydrology.is_ocean[i] != 0 {
                    biomes.hazard[i] = biomes.hazard[i].max(s as f32);
                }
                return;
            }
            if hydrology.is_ocean[i] != 0 || hydrology.is_lake[i] != 0 {
                return;
            }
            let t = climate.temp_c[i];
            let barren = if t > 14.0 { Biome::HotDesert } else { Biome::ColdDesert };
            let forest = matches!(
                biomes.biome[i],
                Biome::BorealForest
                    | Biome::TemperateForest
                    | Biome::TemperateRainforest
                    | Biome::TropicalRainforest
                    | Biome::TropicalSeasonalForest
            );
            let inner = s > 0.35;
            let hazard = match f.kind {
                FeatureKind::Anomaly(A::Blight) => {
                    if inner {
                        biomes.biome[i] = barren;
                        biomes.soil_fertility[i] = 0.0;
                    }
                    1.0
                }
                FeatureKind::Anomaly(A::GiantForest) => {
                    if inner && t > -4.0 {
                        biomes.biome[i] = if t > 20.0 {
                            Biome::TropicalRainforest
                        } else if t > 6.0 {
                            Biome::TemperateRainforest
                        } else {
                            Biome::BorealForest
                        };
                    }
                    0.2
                }
                FeatureKind::Anomaly(A::CrystalFields) => 0.2,
                FeatureKind::Anomaly(A::EternalFrost) => 0.6,
                FeatureKind::Anomaly(A::EternalStorm) => 0.85,
                FeatureKind::Catastrophe(C::Meteor) => {
                    if rel < 0.7 {
                        biomes.biome[i] = barren;
                        biomes.soil_fertility[i] *= 0.1;
                        0.8
                    } else {
                        0.2
                    }
                }
                FeatureKind::Catastrophe(C::Eruption) => {
                    if rel < 0.4 {
                        biomes.biome[i] = Biome::Alpine;
                        biomes.soil_fertility[i] = 0.0;
                        1.0
                    } else {
                        biomes.soil_fertility[i] = (biomes.soil_fertility[i] + 0.25).min(1.0);
                        0.1
                    }
                }
                FeatureKind::Catastrophe(C::Drought) => {
                    biomes.soil_fertility[i] *= (1.0 - 0.7 * s) as f32;
                    0.3
                }
                FeatureKind::Catastrophe(C::Wildfire) => {
                    if inner && forest {
                        biomes.biome[i] = if t > 18.0 { Biome::TropicalSavanna } else { Biome::TemperateGrassland };
                    }
                    0.15
                }
                FeatureKind::Catastrophe(C::Plague) => 0.92,
                _ => 0.0,
            };
            biomes.hazard[i] = biomes.hazard[i].max((hazard * s) as f32);
        });
    }
}

/// Залежи, появившиеся из-за особенностей. Поля — в порядке `ResourceKind`.
pub fn apply_resources(grid: &Grid, fields: &mut [&mut [f32]; 8], hydrology: &Hydrology, features: &[WorldFeature], seed: &str) {
    let noise = edge_noise(seed);
    for f in features {
        // (номер поля, добавка, множитель)
        let effects: &[(usize, f32, f32)] = match f.kind {
            FeatureKind::Anomaly(AnomalyKind::CrystalFields) => &[(2, 0.85, 1.0)],
            FeatureKind::Anomaly(AnomalyKind::GiantForest) => &[(6, 0.5, 1.0)],
            FeatureKind::Catastrophe(CatastropheKind::Meteor) => &[(0, 0.75, 1.0), (2, 0.4, 1.0)],
            FeatureKind::Catastrophe(CatastropheKind::Eruption) => &[(1, 0.6, 1.0)],
            FeatureKind::Catastrophe(CatastropheKind::Wildfire) => &[(6, 0.0, 0.1)],
            _ => continue,
        };
        each_cell(grid, f, &noise, |i, _, s| {
            if hydrology.is_ocean[i] != 0 || hydrology.is_lake[i] != 0 {
                return;
            }
            let s = s as f32;
            for &(k, add, mul) in effects {
                let v = fields[k][i] * (1.0 + (mul - 1.0) * s) + add * s;
                fields[k][i] = v.clamp(0.0, 1.0);
            }
        });
    }
}

/// Расставляет руины: заданное число по всей суше и брошенные селения в зонах мора.
pub fn place_ruins(grid: &Grid, hydrology: &Hydrology, climate: &Climate, params: &FeatureParams, features: &mut Vec<WorldFeature>, seed: &str) {
    let mut rng = Rng::sub(seed, "features-ruins");
    let mut used: HashSet<String> = features.iter().map(|f| f.name.clone()).collect();
    let land = |c: usize| hydrology.is_ocean[c] == 0 && hydrology.is_lake[c] == 0 && climate.glacier[c] < 0.5;
    let mut placed: Vec<[f64; 3]> = Vec::new();
    let unit = |c: usize| {
        let (x, y) = grid.xy(c);
        grid.unit_vec(x, y)
    };

    // (центр и радиус зоны поиска, сколько)
    let mut jobs: Vec<(Option<(usize, f64)>, usize)> = features
        .iter()
        .filter(|f| f.kind == FeatureKind::Catastrophe(CatastropheKind::Plague))
        .map(|f| (Some((f.cell, f.radius_km * 0.8)), 3))
        .collect();
    jobs.push((None, params.ruins as usize));

    for (zone, count) in jobs {
        let min_gap = if zone.is_some() { 120.0 } else { 420.0 };
        let mut added = 0;
        for _ in 0..6000 {
            if added >= count {
                break;
            }
            let cell = rng.usize(grid.len());
            let (x, y) = grid.xy(cell);
            // Равномерно по площади сферы, а не по клеткам сетки.
            if !land(cell) || rng.next() > grid.lat_deg(y).to_radians().cos() {
                continue;
            }
            let u = grid.unit_vec(x, y);
            if let Some((c, r)) = zone {
                if grid.spherical_dist_km(u, unit(c)) > r {
                    continue;
                }
            }
            if placed.iter().any(|&p| grid.spherical_dist_km(u, p) < min_gap) {
                continue;
            }
            placed.push(u);
            added += 1;
            let name = toponymy::feature_name(FeatureKind::Ruins, &mut rng, &mut used);
            features.push(WorldFeature { id: features.len() as u32, kind: FeatureKind::Ruins, name, cell, radius_km: 0.0 });
        }
    }
}
