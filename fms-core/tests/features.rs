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
