//! Деревни: мелкие поселения вокруг городов, видимые только на крупном плане.
//!
//! Расположение проверяется по тому, что действительно нарисовано на тайлах (берег, озёра,
//! русла, горы), а не по грубым ячейкам мира, и по жёстким условиям жизни: пресная вода,
//! пригодный климат и почва, безопасность, связь с городом по суше.

use crate::tiles::{river_course, sphere, Sampler, TilePrep};
use fms_core::biomes::Biome;
use fms_core::civilization::{Settlement, SettlementRole, SettlementTier};
use fms_core::features;
use fms_core::planet::Planet;
use fms_core::rng::Rng;
use fms_core::toponymy;
use fms_core::townplan::{self, Road, Site, TownPlan};
use std::collections::{HashMap, HashSet};

/// Идентификаторы деревень начинаются отсюда и не пересекаются с городами.
pub const VILLAGE_ID_BASE: u32 = 100_000;

/// Наименьшее расстояние до воды, км: берег, озеро.
pub const SHORE_CLEARANCE_KM: f64 = 8.0;
/// Наименьшее расстояние до русла, км.
pub const RIVER_CLEARANCE_KM: f64 = 6.0;
/// Наименьшее расстояние между деревнями и до городов, км.
pub const SPACING_KM: f64 = 55.0;
/// Дальше этого от своего города деревни не ставятся, км.
pub const HINTERLAND_KM: f64 = 220.0;
/// Рыбацкая деревня — не дальше этого от воды, речная — от русла, км.
pub const FISHING_REACH_KM: f64 = 16.0;
pub const RIVER_REACH_KM: f64 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageKind {
    Farm,
    Fishing,
    River,
    Oasis,
    Mining,
}

impl VillageKind {
    pub fn name(self) -> &'static str {
        match self {
            VillageKind::Farm => "Земледельческая деревня",
            VillageKind::Fishing => "Рыбацкая деревня",
            VillageKind::River => "Речная деревня",
            VillageKind::Oasis => "Деревня в оазисе",
            VillageKind::Mining => "Горняцкая деревня",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Village {
    pub id: u32,
    pub name: String,
    pub kind: VillageKind,
    pub lat: f64,
    pub lon: f64,
    pub parent_id: u32,
    pub parent_name: String,
    pub parent_km: f64,
    pub population: u32,
    pub river_name: Option<String>,
    /// Направление и расстояние до воды в осях плана (восток, юг).
    pub coast: Option<([f64; 2], f64)>,
    pub lake: bool,
    /// Направление течения и направление на русло.
    pub river: Option<([f64; 2], [f64; 2], f64)>,
}

struct RiverNode {
    unit: [f64; 3],
    lat: f64,
    lon: f64,
    next: (f64, f64),
    river: usize,
    flow: f32,
}

/// Точки всех нарисованных русел, разложенные по градусным корзинам.
struct Rivers {
    bins: HashMap<(i32, i32), Vec<RiverNode>>,
}

fn bin(lat: f64, lon: f64) -> (i32, i32) {
    ((lat / 2.0).floor() as i32, ((lon + 180.0).rem_euclid(360.0) / 2.0).floor() as i32)
}

impl Rivers {
    fn new(planet: &Planet, prep: &TilePrep) -> Self {
        let mut bins: HashMap<(i32, i32), Vec<RiverNode>> = HashMap::new();
        for (ri, river) in planet.hydrology.rivers.iter().enumerate() {
            let geo: Vec<(f64, f64)> = river_course(planet, prep, river)
                .into_iter()
                .filter_map(|p| prep.proj.inverse(p[0], p[1]))
                .collect();
            for w in geo.windows(2) {
                let ((lat, lon), next) = (w[0], w[1]);
                bins.entry(bin(lat, lon)).or_default().push(RiverNode {
                    unit: sphere(lat, lon),
                    lat,
                    lon,
                    next,
                    river: ri,
                    flow: river.max_discharge_m3s,
                });
            }
        }
        Self { bins }
    }

    /// Ближайшая точка русла не дальше ~2° с расходом не меньше `min_flow`.
    fn nearest(&self, planet: &Planet, lat: f64, lon: f64, min_flow: f32) -> Option<(f64, &RiverNode)> {
        let here = sphere(lat, lon);
        let (by, bx) = bin(lat, lon);
        let reach = (1.0 / lat.to_radians().cos().max(0.15)).ceil() as i32;
        let mut best: Option<(f64, &RiverNode)> = None;
        for y in by - 1..=by + 1 {
            for x in bx - reach..=bx + reach {
                for n in self.bins.get(&(y, x.rem_euclid(180))).into_iter().flatten() {
                    if n.flow < min_flow {
                        continue;
                    }
                    let d = planet.grid.spherical_dist_km(here, n.unit);
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, n));
                    }
                }
            }
        }
        best
    }
}

fn offset(planet: &Planet, lat: f64, lon: f64, east_km: f64, south_km: f64) -> (f64, f64) {
    let r = planet.grid.radius_km;
    let la = (lat - (south_km / r).to_degrees()).clamp(-89.0, 89.0);
    let lo = lon + (east_km / r).to_degrees() / lat.to_radians().cos().max(0.15);
    (la, (lo + 540.0).rem_euclid(360.0) - 180.0)
}

/// Направление от первой точки ко второй в осях плана.
fn bearing(from: (f64, f64), to: (f64, f64)) -> [f64; 2] {
    let dlon = (to.1 - from.1 + 540.0).rem_euclid(360.0) - 180.0;
    let v = [dlon * from.0.to_radians().cos(), from.0 - to.0];
    let l = v[0].hypot(v[1]).max(1e-9);
    [v[0] / l, v[1] / l]
}

struct World<'a> {
    planet: &'a Planet,
    /// Два уровня детализации берега: дальний и самый близкий.
    near: [Sampler<'a>; 2],
    rivers: Rivers,
}

impl World<'_> {
    fn dry(&self, lat: f64, lon: f64) -> bool {
        self.near.iter().all(|s| {
            let (p, c) = (sphere(lat, lon), s.corners(lat, lon));
            s.land(p, &c) > 0.0 && !s.is_lake(p, &c)
        })
    }

    /// Ближайшая вода: расстояние, направление, озеро ли это.
    fn shore(&self, lat: f64, lon: f64, limit_km: f64) -> Option<(f64, [f64; 2], bool)> {
        let mut radius = 2.0;
        while radius <= limit_km {
            let mut sum = [0.0, 0.0];
            let mut lake = false;
            let mut wet = 0;
            for k in 0..24 {
                let a = k as f64 / 24.0 * std::f64::consts::TAU;
                let (la, lo) = offset(self.planet, lat, lon, a.cos() * radius, a.sin() * radius);
                if !self.dry(la, lo) {
                    sum = [sum[0] + a.cos(), sum[1] + a.sin()];
                    wet += 1;
                    let (c, p) = (self.near[1].corners(la, lo), sphere(la, lo));
                    lake |= self.near[1].is_lake(p, &c);
                }
            }
            if wet > 0 {
                let l = f64::hypot(sum[0], sum[1]);
                let dir = if l > 1e-6 { [sum[0] / l, sum[1] / l] } else { [1.0, 0.0] };
                return Some((radius, dir, lake));
            }
            radius += 2.0;
        }
        None
    }

    /// Высота нарисованного рельефа: выше `0.8` начинаются значки гор.
    fn relief(&self, lat: f64, lon: f64) -> f64 {
        self.near[1].height(sphere(lat, lon), lat, lon)
    }
}

struct Candidate {
    village: Village,
    cell: usize,
    score: f64,
}

/// Проверяет точку по всем правилам и оценивает её. `None` — здесь не живут.
fn judge(w: &World, parent: &Settlement, parent_at: (f64, f64), lat: f64, lon: f64, edge_seed: &str) -> Option<Candidate> {
    let planet = w.planet;
    let g = &planet.grid;
    let x = ((lon + 180.0).rem_euclid(360.0) / 360.0 * g.w as f64).floor() as usize % g.w;
    let y = (((90.0 - lat) / 180.0 * g.h as f64).floor() as usize).min(g.h - 1);
    let cell = g.idx(x, y);
    let here = sphere(lat, lon);
    let parent_km = g.spherical_dist_km(here, sphere(parent_at.0, parent_at.1));
    if !(SPACING_KM..=HINTERLAND_KM).contains(&parent_km) || lat.abs() > 75.0 {
        return None;
    }

    // Климат, земля и безопасность — дёшево, поэтому сначала.
    let biome = planet.biomes.biome[cell];
    let temp = planet.climate.temp_c[cell];
    if matches!(biome, Biome::Ocean | Biome::Shelf | Biome::Lake | Biome::SaltFlat | Biome::IceSheet | Biome::PolarDesert | Biome::Wetland | Biome::Alpine)
        || temp < -4.0
        || planet.climate.glacier[cell] > 0.1
        || planet.erosion.elevation_km[cell] > 2.2
        || planet.biomes.hazard[cell] > 0.6
    {
        return None;
    }
    let civ = &planet.civilization;
    if civ.is_wild.get(cell).is_some_and(|&v| v != 0) {
        return None;
    }
    // Чужая земля не годится: деревня принадлежит державе своего города.
    let realm = civ.realm_id.get(cell).copied().unwrap_or(-1);
    if realm >= 0 && parent.realm_id != u32::MAX && realm as u32 != parent.realm_id {
        return None;
    }
    if !features::features_at_point(g, &planet.features, here, edge_seed).is_empty() {
        return None;
    }

    // Нарисованная местность.
    if !w.dry(lat, lon) {
        return None;
    }
    let water = w.shore(lat, lon, 30.0);
    if water.is_some_and(|(d, _, _)| d <= SHORE_CLEARANCE_KM) {
        return None;
    }
    let river_any = w.rivers.nearest(planet, lat, lon, 0.0);
    if river_any.as_ref().is_some_and(|r| r.0 < RIVER_CLEARANCE_KM) {
        return None;
    }
    // Деревне нужна река, которую видно уже на среднем приближении.
    let river = w.rivers.nearest(planet, lat, lon, 180.0).filter(|r| r.0 <= RIVER_REACH_KM);
    let well_river = w.rivers.nearest(planet, lat, lon, 60.0).filter(|r| r.0 <= 40.0);

    let center = w.relief(lat, lon);
    if center > 0.8 {
        return None;
    }
    let mut rough: f64 = 0.0;
    for (dx, dy) in [(12.0, 0.0), (-12.0, 0.0), (0.0, 12.0), (0.0, -12.0)] {
        let (la, lo) = offset(planet, lat, lon, dx, dy);
        let h = w.relief(la, lo);
        if h > 0.86 {
            return None;
        }
        // Соседняя вода даёт нулевую высоту в сетке — это не уклон.
        if w.dry(la, lo) {
            rough = rough.max((h - center).abs());
        }
    }
    if rough > 0.22 {
        return None;
    }

    let precip = planet.climate.precip_mm[cell];
    let fresh = river.is_some() || well_river.is_some() || water.is_some_and(|(d, _, lake)| lake && d <= 30.0) || (precip >= 500.0 && planet.climate.aridity_index[cell] >= 0.5);
    if !fresh {
        return None;
    }
    let desert = matches!(biome, Biome::HotDesert | Biome::ColdDesert);
    if desert && river.is_none() && !water.is_some_and(|(d, _, lake)| lake && d <= 20.0) {
        return None;
    }
    let soil = planet.biomes.soil_fertility[cell] as f64;
    let fishing = water.is_some_and(|(d, _, _)| d <= FISHING_REACH_KM);
    let mining = parent.mineral_score > 0.45 && center > 0.45;
    if soil < 0.22 && river.is_none() && !fishing && !mining {
        return None;
    }
    // По суше до своего города, без переправы через море.
    for k in 1..24 {
        let t = k as f64 / 24.0;
        let dlon = (parent_at.1 - lon + 540.0).rem_euclid(360.0) - 180.0;
        let (la, lo) = (lat + (parent_at.0 - lat) * t, (lon + dlon * t + 540.0).rem_euclid(360.0) - 180.0);
        let s = &w.near[0];
        let (p, c) = (sphere(la, lo), s.corners(la, lo));
        if s.land(p, &c) <= 0.0 {
            return None;
        }
    }

    let kind = if desert {
        VillageKind::Oasis
    } else if fishing {
        VillageKind::Fishing
    } else if river.is_some() {
        VillageKind::River
    } else if mining {
        VillageKind::Mining
    } else {
        VillageKind::Farm
    };
    let score = soil * 1.5
        + if river.is_some() { 1.0 } else { 0.0 }
        + if fishing { 0.5 } else { 0.0 }
        - rough * 2.0
        - parent_km / HINTERLAND_KM;

    let river_plan = river.as_ref().map(|(d, n)| {
        let flow = bearing((n.lat, n.lon), n.next);
        (flow, bearing((lat, lon), (n.lat, n.lon)), *d)
    });
    let river_name = river.as_ref().and_then(|(_, n)| planet.names.rivers.get(n.river).cloned());
    Some(Candidate {
        village: Village {
            id: 0,
            name: String::new(),
            kind,
            lat,
            lon,
            parent_id: parent.id,
            parent_name: parent.name.clone(),
            parent_km,
            population: 0,
            river_name,
            coast: water.filter(|_| fishing).map(|(d, dir, _)| (dir, d)),
            lake: water.is_some_and(|(_, _, lake)| lake),
            river: river_plan,
        },
        cell,
        score,
    })
}

/// Расставляет деревни по округам городов. Детерминировано по миру.
pub fn place_villages(planet: &Planet, prep: &TilePrep) -> Vec<Village> {
    let g = &planet.grid;
    let civ = &planet.civilization;
    if civ.settlements.is_empty() {
        return Vec::new();
    }
    let world = World {
        planet,
        near: [Sampler::from_prep(planet, prep, 2), Sampler::from_prep(planet, prep, 7)],
        rivers: Rivers::new(planet, prep),
    };
    let at = |cell: usize| {
        let (x, y) = g.xy(cell);
        (g.lat_deg(y), g.lon_deg(x))
    };
    let unit_of = |cell: usize| {
        let (lat, lon) = at(cell);
        sphere(lat, lon)
    };
    // Занятые места: города и временные лагеря.
    let mut taken: Vec<([f64; 3], f64)> = civ.settlements.iter().map(|s| (unit_of(s.cell), SPACING_KM)).collect();
    taken.extend(civ.wild_sites.iter().map(|s| (unit_of(s.cell), SPACING_KM * 0.5)));

    let mut used: HashSet<String> = civ.settlements.iter().map(|s| s.name.clone()).collect();
    let mut out: Vec<Village> = Vec::new();
    for parent in &civ.settlements {
        let want = match parent.tier {
            SettlementTier::Capital => 12,
            SettlementTier::Metropolis => 9,
            SettlementTier::City => 6,
            SettlementTier::Town => 3,
            SettlementTier::Village => 0,
        };
        if want == 0 {
            continue;
        }
        let home = at(parent.cell);
        let mut rng = Rng::sub(&planet.seed, &format!("villages|{}|{}", parent.cell, parent.name));
        let mut found: Vec<Candidate> = Vec::new();
        for _ in 0..want * 40 {
            let a = rng.range(0.0, std::f64::consts::TAU);
            let d = rng.range(SPACING_KM, HINTERLAND_KM);
            let (lat, lon) = offset(planet, home.0, home.1, a.cos() * d, a.sin() * d);
            if let Some(c) = judge(&world, parent, home, lat, lon, &planet.seed) {
                found.push(c);
            }
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut placed = 0;
        for c in found {
            if placed >= want {
                break;
            }
            let u = sphere(c.village.lat, c.village.lon);
            if taken.iter().any(|&(t, gap)| g.spherical_dist_km(u, t) < gap) {
                continue;
            }
            taken.push((u, SPACING_KM));
            let mut v = c.village;
            let profile = civ.cultures.get(parent.culture_id as usize).map_or(0, |k| k.phonology_profile);
            let mut names = Rng::sub(&planet.seed, &format!("village-name|{}|{}", c.cell, out.len()));
            v.name = toponymy::settlement_name(profile, SettlementRole::MarketTown, &mut names, &mut used);
            v.id = VILLAGE_ID_BASE + out.len() as u32;
            // Столько, сколько вмещают дома на плане деревни.
            v.population = 400 + (rng.next() * 7.0) as u32 * 50;
            out.push(v);
            placed += 1;
        }
    }
    out
}

/// План деревни по той самой местности, на которой она стоит на карте.
pub fn village_plan(planet: &Planet, v: &Village) -> Option<TownPlan> {
    let parent = planet.civilization.settlements.iter().find(|s| s.id == v.parent_id)?;
    let g = &planet.grid;
    let x = ((v.lon + 180.0).rem_euclid(360.0) / 360.0 * g.w as f64).floor() as usize % g.w;
    let y = (((90.0 - v.lat) / 180.0 * g.h as f64).floor() as usize).min(g.h - 1);
    let cell = g.idx(x, y);
    let st = Settlement {
        id: v.id,
        name: v.name.clone(),
        cell,
        role: match v.kind {
            VillageKind::Fishing => SettlementRole::Port,
            VillageKind::River => SettlementRole::RiverHub,
            VillageKind::Oasis => SettlementRole::OasisTown,
            VillageKind::Mining => SettlementRole::MiningTown,
            VillageKind::Farm => SettlementRole::MarketTown,
        },
        tier: SettlementTier::Village,
        population_score: (v.population as f32 - 400.0) / 3.0,
        is_port: v.kind == VillageKind::Fishing,
        river_access: v.river.is_some(),
        trade_degree: 0,
        ..parent.clone()
    };
    let (gx, gy) = g.xy(parent.cell);
    let home = bearing((v.lat, v.lon), (g.lat_deg(gy), g.lon_deg(gx)));
    let biome = planet.biomes.biome[cell];
    let site = Site {
        coast: v.coast.map(|(dir, _)| dir),
        lake: v.lake,
        river: v.river.map(|(flow, _, _)| flow),
        river_side: v.river.map(|(_, toward, _)| toward),
        river_name: v.river_name.clone(),
        roads: vec![Road { angle: home[1].atan2(home[0]), to: v.parent_name.clone(), sea: false }],
        hilly: v.kind == VillageKind::Mining,
        biome,
        cold: matches!(biome, Biome::Tundra | Biome::BorealForest),
        dry: matches!(biome, Biome::HotDesert | Biome::ColdDesert),
    };
    Some(townplan::generate_at(planet, &st, site, Some(v.population)))
}
