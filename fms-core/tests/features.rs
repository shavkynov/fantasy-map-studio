//! Особенности мира и обилие ресурсов.

use fms_core::features::{FeatureKind, FeatureParams};
use fms_core::planet::{generate_physical_with_options, Planet, PlanetOptions};
use fms_core::resources::{ResourceKind, ResourceParams};

fn world(features: FeatureParams, resources: ResourceParams) -> Planet {
    let mut opt = PlanetOptions::new("features");
    opt.tectonic.w = 180;
    opt.features = features;
    opt.resources = resources;
    generate_physical_with_options(&opt).expect("world")
}

#[test]
fn requested_features_change_the_world_deterministically() {
    let plain = world(FeatureParams::default(), ResourceParams::default());
    let params = FeatureParams { ruins: 5, anomalies: [1; 6], catastrophes: [1; 6] };
    let a = world(params.clone(), ResourceParams::default());
    let b = world(params, ResourceParams::default());

    assert_eq!(a.erosion.elevation_km, b.erosion.elevation_km);
    let cells = |p: &Planet| p.features.iter().map(|f| (f.kind, f.cell)).collect::<Vec<_>>();
    assert_eq!(cells(&a), cells(&b));

    let zones = a.features.iter().filter(|f| f.kind != FeatureKind::Ruins).count();
    assert_eq!(zones, 12);
    assert!(a.features.iter().filter(|f| f.kind == FeatureKind::Ruins).count() >= 5);
    assert_ne!(a.erosion.elevation_km, plain.erosion.elevation_km);
    assert!(a.biomes.hazard.iter().any(|&h| h > 0.9));
    assert!(plain.biomes.hazard.iter().all(|&h| h == 0.0));
}

#[test]
fn resource_abundance_controls_deposits() {
    let iron = |pct: u16| {
        let mut resources = ResourceParams::default();
        resources.abundance_pct[ResourceKind::Iron as usize] = pct;
        let p = world(FeatureParams::default(), resources);
        p.resources.deposits.iter().filter(|d| d.kind == ResourceKind::Iron).count()
    };
    assert_eq!(iron(0), 0);
    assert!(iron(250) >= iron(100));
}

#[test]
fn small_planet_zone_coverage_and_wobbled_queries_match() {
    let mut opt = PlanetOptions::new("small-planet-zones");
    opt.tectonic.w = 180;
    opt.tectonic.radius_km = 3000.0;
    opt.features = FeatureParams { ruins: 2, anomalies: [1, 1, 0, 1, 0, 0], catastrophes: [1, 0, 0, 0, 0, 1] };
    let planet = generate_physical_with_options(&opt).expect("small planet");

    for f in &planet.features {
        if f.kind == FeatureKind::Ruins {
            continue;
        }
        let ring = fms_core::features::boundary_ring(&planet.grid, f, &planet.seed, 48);
        assert_eq!(ring.len(), 49);
        assert!((ring.first().unwrap().0 - ring.last().unwrap().0).abs() < 1e-6);
        assert!((ring.first().unwrap().1 - ring.last().unwrap().1).abs() < 1e-6);

        let (cx, cy) = planet.grid.xy(f.cell);
        let u_center = planet.grid.unit_vec(cx, cy);
        assert!(fms_core::features::contains_point(&planet.grid, f, u_center, &planet.seed));
        let found = fms_core::features::features_at_point(&planet.grid, &planet.features, u_center, &planet.seed);
        assert!(found.iter().any(|item| item.id == f.id));

        // На малой планете (3000 км) северная и южная полусферы зоны не должны обрезаться.
        let mut hit_north = false;
        let mut hit_south = false;
        let clat = planet.grid.lat_deg(cy);
        for y in 0..planet.grid.h {
            let lat = planet.grid.lat_deg(y);
            for x in 0..planet.grid.w {
                if fms_core::features::contains_point(&planet.grid, f, planet.grid.unit_vec(x, y), &planet.seed) {
                    if lat > clat {
                        hit_north = true;
                    } else if lat < clat {
                        hit_south = true;
                    }
                }
            }
        }
        assert!(hit_north && hit_south, "zone {} should extend both north and south on 3000 km planet", f.name);
    }
}

#[test]
fn hazard_zones_lower_total_habitability_and_shift_settlements() {
    let mut base_opt = PlanetOptions::new("hazard-hab");
    base_opt.tectonic.w = 180;
    let clean = fms_core::planet::generate_with_options(&base_opt).expect("clean world");

    let mut hazard_opt = base_opt;
    hazard_opt.features = FeatureParams {
        ruins: 0,
        anomalies: [0, 3, 0, 0, 0, 0],
        catastrophes: [0, 0, 0, 0, 0, 3],
    };
    let blighted = fms_core::planet::generate_with_options(&hazard_opt).expect("blighted world");

    let sum_clean: f64 = clean.civilization.habitability.iter().map(|&v| v as f64).sum();
    let sum_blighted: f64 = blighted.civilization.habitability.iter().map(|&v| v as f64).sum();
    assert!(
        sum_blighted < sum_clean,
        "blighted habitability {sum_blighted} should be below clean {sum_clean}"
    );
    assert!(
        blighted.biomes.hazard.iter().any(|&h| h > 0.8),
        "expected strong hazard cells in blighted world"
    );
}
