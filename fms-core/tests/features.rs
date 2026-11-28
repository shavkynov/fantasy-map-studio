//! Особенности мира и обилие ресурсов.

use fms_core::catalog::{index_of, ResourceParams, CATALOG};
use fms_core::features::{FeatureKind, FeatureParams};
use fms_core::planet::{generate_physical_with_options, Planet, PlanetOptions};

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

fn count(p: &Planet, slug: &str) -> usize {
    let idx = index_of(slug).expect("slug") as u16;
    p.resources.items.iter().filter(|d| d.item == idx).count()
}

#[test]
fn resource_abundance_controls_deposits() {
    let iron = |pct: u16| {
        let mut resources = ResourceParams::default();
        resources.set("iron", pct);
        count(&world(FeatureParams::default(), resources), "iron")
    };
    assert_eq!(iron(0), 0);
    assert!(iron(100) > 0);
    assert!(iron(300) > iron(100));
}

#[test]
fn fantasy_resources_are_off_until_requested() {
    let plain = world(FeatureParams::default(), ResourceParams::default());
    let fantasy = |d: &fms_core::catalog::ItemDeposit| CATALOG[d.item as usize].category.is_fantasy();
    assert!(!plain.resources.items.iter().any(fantasy));
    let mut resources = ResourceParams::default();
    resources.set("mana", 100);
    assert!(count(&world(FeatureParams::default(), resources), "mana") > 0);
}

#[test]
fn deposits_follow_natural_conditions() {
    use fms_core::biomes::{Bedrock, Biome};
    let p = world(FeatureParams::default(), ResourceParams::default());
    for d in &p.resources.items {
        let slug = CATALOG[d.item as usize].slug;
        let (ocean, biome, rock) = (p.hydrology.is_ocean[d.cell] != 0, p.biomes.biome[d.cell], p.biomes.bedrock[d.cell]);
        let temp = p.climate.temp_c[d.cell];
        match slug {
            "cod" | "herring" | "pearls" | "coral" | "tuna" | "whales" => assert!(ocean, "{slug} on land"),
            "iron" | "gold" | "wheat" | "horses" | "pine" => assert!(!ocean, "{slug} in the sea"),
            _ => {}
        }
        match slug {
            "pine" => assert!(matches!(biome, Biome::BorealForest | Biome::TemperateForest), "{biome:?}"),
            "horses" => assert_eq!(biome, Biome::TemperateGrassland),
            "coral" => assert!(temp > 21.0, "coral at {temp}"),
            "bauxite" => assert!(temp > 17.0, "bauxite at {temp}"),
            "granite" => assert!(matches!(rock, Bedrock::CratonShield | Bedrock::OrogenicFold), "{rock:?}"),
            _ => {}
        }
    }
    for slug in ["iron", "copper", "gold", "coal", "salt", "limestone", "wheat", "herring"] {
        assert!(count(&p, slug) > 0, "no {slug}");
    }
}
