//! Единый связанный конвейер генерации планеты:
//! тектоника -> океан и климат -> флювиально-ледниковая эрозия -> обновлённый климат ->
//! гидрология -> биомы и почвы -> геоморфология -> ресурсы -> цивилизации и торговые пути.

use crate::biomes::{self, Biomes};
use crate::civilization::{self, Civilization, CivilizationOptions};
use crate::climate::{self, Climate, ClimateParams};
use crate::currents::{self, Currents};
use crate::edits::{self, Stroke};
use crate::erosion::{self, ErosionParams, ErosionResult};
use crate::features::{self, FeatureParams, WorldFeature};
use crate::geography::{self, Geography};
use crate::grid::Grid;
use crate::hydrology::{self, Hydrology};
use crate::catalog::{self, ResourceParams};
use crate::resources::{self, Resources};
use crate::tectonic::{self, Options, World};
use crate::toponymy::{self, WorldNames};

/// Расширенные настройки генерации планеты и мира.
#[derive(Clone, Debug)]
pub struct PlanetOptions {
    pub tectonic: Options,
    pub climate: ClimateParams,
    pub erosion: ErosionParams,
    /// Целевое число государств (`0` — автоматически из пригодной площади суши).
    pub target_realms: usize,
    /// Руины, аномалии и катастрофы.
    pub features: FeatureParams,
    /// Обилие природных ресурсов.
    pub resources: ResourceParams,
    /// Ручные правки рельефа (мазки кистью), накладываются после эрозии.
    pub edits: Vec<Stroke>,
}

impl PlanetOptions {
    pub fn new(seed: &str) -> Self {
        Self {
            tectonic: Options::new(seed),
            climate: ClimateParams::default(),
            erosion: ErosionParams::default(),
            target_realms: 0,
            features: FeatureParams::default(),
            resources: ResourceParams::default(),
            edits: Vec::new(),
        }
    }

    pub fn from_tectonic(tectonic: Options) -> Self {
        Self {
            tectonic,
            climate: ClimateParams::default(),
            erosion: ErosionParams::default(),
            target_realms: 0,
            features: FeatureParams::default(),
            resources: ResourceParams::default(),
            edits: Vec::new(),
        }
    }
}

/// Полная физическая и антропогеографическая модель сгенерированной планеты.
#[derive(Clone)]
pub struct Planet {
    pub seed: String,
    pub grid: Grid,
    pub tectonic: World,
    pub currents: Currents,
    pub climate: Climate,
    pub erosion: ErosionResult,
    pub hydrology: Hydrology,
    pub biomes: Biomes,
    pub geography: Geography,
    pub resources: Resources,
    pub civilization: Civilization,
    pub names: WorldNames,
    /// Руины, аномалии и катастрофы мира.
    pub features: Vec<WorldFeature>,
    /// Меридиан разреза карты, заданный извне: у правленого мира берётся от исходного,
    /// чтобы карта не «уезжала» после правок.
    pub seam_lon_override: Option<f64>,
}

#[allow(clippy::type_complexity)]
fn generate_physical_core(
    opt: &PlanetOptions,
) -> Result<
    (
        Grid,
        World,
        Currents,
        Climate,
        ErosionResult,
        Hydrology,
        Biomes,
        Geography,
        Resources,
        Vec<WorldFeature>,
    ),
    String,
> {
    let tectonic = tectonic::generate(&opt.tectonic)?;
    let grid = Grid::new(tectonic.w, tectonic.h, opt.tectonic.radius_km);
    let seed = &opt.tectonic.seed;

    let cur0 = currents::solve_with_rotation(&grid, &tectonic.elevation_km, opt.climate.rotation_rate);
    let clim0 = climate::compute_with_params(&grid, &tectonic.elevation_km, &cur0, seed, &opt.climate);
    let mut erosion = erosion::erode_with_params(&grid, &tectonic, &clim0, seed, &opt.erosion);
    let mut features = features::place_and_shape(&grid, &mut erosion.elevation_km, &opt.features, seed);
    edits::apply(&grid, &mut erosion.elevation_km, &opt.edits, seed);

    let currents = currents::solve_with_rotation(&grid, &erosion.elevation_km, opt.climate.rotation_rate);
    let mut climate = climate::compute_with_params(&grid, &erosion.elevation_km, &currents, seed, &opt.climate);
    features::apply_climate(&grid, &mut climate, &features, seed);

    let force_lake = vec![0u8; grid.len()];
    let hydrology = hydrology::compute(
        &grid,
        &erosion.elevation_km,
        &force_lake,
        &tectonic.margin,
        &climate,
        seed,
    );
    let mut biomes = biomes::classify(&grid, &tectonic, &erosion, &climate, &hydrology);
    features::apply_biomes(&grid, &mut biomes, &hydrology, &climate, &features, seed);
    let geography = geography::analyze(&grid, &tectonic, &erosion, &climate, &hydrology, &biomes);
    let mut resources = resources::compute_with_adjust(
        &grid,
        &tectonic,
        &erosion,
        &climate,
        &hydrology,
        &biomes,
        seed,
        &opt.resources,
        |fields| features::apply_resources(&grid, fields, &hydrology, &features, seed),
    );
    features::place_ruins(&grid, &hydrology, &climate, &opt.features, &mut features, seed);
    let inputs = catalog::Inputs {
        grid: &grid,
        world: &tectonic,
        erosion: &erosion,
        climate: &climate,
        hydrology: &hydrology,
        biomes: &biomes,
        features: &features,
        seed,
    };
    resources.items = catalog::place(&inputs, &opt.resources);
    Ok((grid, tectonic, currents, climate, erosion, hydrology, biomes, geography, resources, features))
}

/// Генерирует физическую планету с природными названиями без стран, городов и дорог.
pub fn generate_physical_with_options(opt: &PlanetOptions) -> Result<Planet, String> {
    let (grid, tectonic, currents, climate, erosion, hydrology, biomes, geography, resources, features) =
        generate_physical_core(opt)?;
    let seed = opt.tectonic.seed.clone();
    let civilization = Civilization::physical_only(
        &grid, &erosion, &climate, &hydrology, &biomes, &geography, &resources,
    );
    let names = toponymy::name_world(&grid, &hydrology, &biomes, &geography, &civilization, &seed);
    Ok(Planet {
        seed,
        grid,
        tectonic,
        currents,
        climate,
        erosion,
        hydrology,
        biomes,
        geography,
        resources,
        civilization,
        names,
        features,
        seam_lon_override: None,
    })
}

/// Населяет уже сгенерированную физическую планету странами, городами и торговыми путями,
/// сохраняя стабильными исходные географические названия.
pub fn populate_civilization(base: &Planet, civ_opt: &CivilizationOptions) -> Planet {
    let mut planet = base.clone();
    planet.civilization = civilization::simulate_with_options(
        &planet.grid,
        &planet.erosion,
        &planet.currents,
        &planet.climate,
        &planet.hydrology,
        &planet.biomes,
        &planet.geography,
        &planet.resources,
        civ_opt,
        &planet.seed,
    );
    planet
}

/// Генерирует планету с настройками Земли по умолчанию поверх параметров тектоники `opt`.
pub fn generate(opt: &Options) -> Result<Planet, String> {
    generate_with_options(&PlanetOptions::from_tectonic(opt.clone()))
}

/// Генерирует планету с полным набором параметров климата, эрозии и цивилизаций.
pub fn generate_with_options(opt: &PlanetOptions) -> Result<Planet, String> {
    let (grid, tectonic, currents, climate, erosion, hydrology, biomes, geography, resources, features) =
        generate_physical_core(opt)?;
    let seed = &opt.tectonic.seed;
    let civilization = civilization::simulate(
        &grid,
        &erosion,
        &currents,
        &climate,
        &hydrology,
        &biomes,
        &geography,
        &resources,
        opt.target_realms,
        seed,
    );
    let names = toponymy::name_world(
        &grid,
        &hydrology,
        &biomes,
        &geography,
        &civilization,
        seed,
    );

    Ok(Planet {
        seed: seed.clone(),
        grid,
        tectonic,
        currents,
        climate,
        erosion,
        hydrology,
        biomes,
        geography,
        resources,
        civilization,
        names,
        features,
        seam_lon_override: None,
    })
}
