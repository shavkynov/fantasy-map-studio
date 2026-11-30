use fms_studio::server::{StudioApp, StudioResponse};
use std::collections::HashMap;

fn extract_pair(s: &str, key: &str) -> Option<(f64, f64)> {
    let pat = format!("\"{key}\":");
    let start = s.find(&pat)? + pat.len();
    let rest = &s[start..];
    let val_end = rest.find(|c: char| c == ',' || c == '}').unwrap_or(rest.len());
    let first: f64 = rest[..val_end].parse().ok()?;
    Some((first, 0.0))
}

#[test]
fn api_world_inspect_and_region_smoke() {
    let app = StudioApp::new().expect("init studio app");
    let mut world_q = HashMap::new();
    world_q.insert("seed".into(), "e".into());
    world_q.insert("w".into(), "180".into());
    world_q.insert("style".into(), "sepia".into());

    // По умолчанию генерируется чистый физический мир без стран и городов
    let world_res = app.handle_get("/api/world", &world_q);
    assert_eq!(world_res.status, 200);
    let body = String::from_utf8(world_res.body).expect("utf8 json");
    assert!(body.contains("\"seed\":\"e\""), "body={body}");
    assert!(body.contains("\"realms_count\":0,"), "default world must have 0 realms: {body}");
    assert!(body.contains("\"settlements_count\":0,"), "default world must have 0 settlements: {body}");
    assert!(body.contains("\"waypoints\":[{"), "expected natural waypoints: {body}");
    assert!(body.contains("\"proj\":{"), "expected client projection params: {body}");

    // Включение цивилизации по команде пользователя
    let mut civ_q = world_q.clone();
    civ_q.insert("civ_realms".into(), "1".into());
    civ_q.insert("civ_cities".into(), "1".into());
    civ_q.insert("civ_routes".into(), "1".into());
    let civ_res = app.handle_get("/api/world", &civ_q);
    assert_eq!(civ_res.status, 200);
    let civ_body = String::from_utf8(civ_res.body).expect("utf8 civ");
    assert!(!civ_body.contains("\"realms_count\":0,"), "expected generated realms: {civ_body}");
    assert!(!civ_body.contains("\"settlements_count\":0,"), "expected generated settlements: {civ_body}");
    assert!(civ_body.contains("\"kind\":\"settlement\""), "expected settlement waypoints: {civ_body}");

    let svg_res = app.handle_get("/api/world/overlay.svg", &civ_q);
    assert_eq!(svg_res.status, 200);
    let svg = String::from_utf8(svg_res.body).expect("utf8 svg");
    assert!(svg.contains("<svg "));
    assert!(svg.contains("id=\"layer-labels\""));
    assert!(svg.contains("id=\"layer-currents\""));
    assert!(svg.contains("id=\"layer-deposits\""));
    assert!(svg.contains("id=\"layer-pois\""));

    let png_res = app.handle_get("/api/world/map.png", &civ_q);
    assert_eq!(png_res.status, 200);
    assert_eq!(&png_res.body[..8], b"\x89PNG\r\n\x1a\n");

    let mut ins_q = civ_q.clone();
    ins_q.insert("lat".into(), "0".into());
    ins_q.insert("lon".into(), "0".into());
    let ins_res = app.handle_get("/api/inspect", &ins_q);
    assert_eq!(ins_res.status, 200);
    let ins_json = String::from_utf8(ins_res.body).expect("utf8 inspect");
    assert!(ins_json.contains("\"in_bounds\":true"), "inspect={ins_json}");
    assert!(ins_json.contains("\"nearest_deposit\":"), "inspect={ins_json}");
    assert!(ins_json.contains("\"resources\":{"), "inspect={ins_json}");

    let mut reg_q = civ_q.clone();
    reg_q.insert("lat".into(), "-2.0".into());
    reg_q.insert("lon".into(), "-100.0".into());
    reg_q.insert("span".into(), "24".into());
    reg_q.insert("style".into(), "color".into());
    let reg_res: StudioResponse = app.handle_get("/api/region", &reg_q);
    assert_eq!(reg_res.status, 200);
    let reg_json = String::from_utf8(reg_res.body).expect("utf8 reg");
    assert!(reg_json.contains("\"rivers_count\":"), "reg={reg_json}");
    assert!(reg_json.contains("\"waypoints\":["), "reg={reg_json}");

    let reg_svg = app.handle_get("/api/region/overlay.svg", &reg_q);
    assert_eq!(reg_svg.status, 200);
    let reg_svg_txt = String::from_utf8(reg_svg.body).expect("utf8 reg svg");
    assert!(reg_svg_txt.contains("id=\"layer-routes\""));

    // Проверка маршрута между двумя точками (settlement -> waypoint)
    let first_wp = civ_body.find("\"kind\":\"settlement\"").unwrap();
    let wp_slice = &civ_body[first_wp..];
    let (lat_a, _) = extract_pair(wp_slice, "lat").unwrap();
    let (lon_a, _) = extract_pair(wp_slice, "lon").unwrap();
    let second_off = wp_slice[30..].find("\"lat\":").unwrap() + 30;
    let wp2 = &wp_slice[second_off..];
    let (lat_b, _) = extract_pair(wp2, "lat").unwrap();
    let (lon_b, _) = extract_pair(wp2, "lon").unwrap();

    let mut p2p_q = civ_q.clone();
    p2p_q.insert("from_lat".into(), format!("{lat_a}"));
    p2p_q.insert("from_lon".into(), format!("{lon_a}"));
    p2p_q.insert("to_lat".into(), format!("{lat_b}"));
    p2p_q.insert("to_lon".into(), format!("{lon_b}"));
    let p2p_res = app.handle_get("/api/route_road", &p2p_q);
    assert_eq!(p2p_res.status, 200);
    let p2p_json = String::from_utf8(p2p_res.body).expect("utf8 p2p");
    assert!(p2p_json.contains("\"ok\":true"), "p2p={p2p_json}");
    assert!(p2p_json.contains("\"geo_pts\":["), "p2p={p2p_json}");
}

#[test]
fn api_lod_projection_roundtrip_and_deep_region() {
    let app = StudioApp::new().expect("init studio app");
    let mut q = HashMap::new();
    q.insert("seed".into(), "e".into());
    q.insert("w".into(), "180".into());
    q.insert("style".into(), "sepia".into());

    let w = app.handle_get("/api/world", &q);
    assert_eq!(w.status, 200);
    assert!(String::from_utf8(w.body).unwrap().contains("\"px_per_deg_lon\":"));

    let mut pq = q.clone();
    pq.insert("lat".into(), "20.0".into());
    pq.insert("lon".into(), "35.0".into());
    let pr = app.handle_get("/api/world/project", &pq);
    assert_eq!(pr.status, 200);
    let pj = String::from_utf8(pr.body).unwrap();
    let num = |s: &str, k: &str| -> f64 {
        let i = s.find(&format!("\"{k}\":")).unwrap() + k.len() + 3;
        let rest = &s[i..];
        let e = rest.find(|c: char| c == ',' || c == '}').unwrap();
        rest[..e].parse().unwrap()
    };
    let (x, y) = (num(&pj, "x"), num(&pj, "y"));

    let mut uq = q.clone();
    uq.insert("px".into(), format!("{x}"));
    uq.insert("py".into(), format!("{y}"));
    let ur = app.handle_get("/api/world/unproject", &uq);
    assert_eq!(ur.status, 200);
    let uj = String::from_utf8(ur.body).unwrap();
    assert!((num(&uj, "lat") - 20.0).abs() < 0.2, "{uj}");
    assert!((num(&uj, "lon") - 35.0).abs() < 0.2, "{uj}");

    let mut rq = q.clone();
    rq.insert("lat".into(), "20.0".into());
    rq.insert("lon".into(), "35.0".into());
    rq.insert("span".into(), "6".into());
    rq.insert("scale".into(), "16".into());
    let rr = app.handle_get("/api/region", &rq);
    assert_eq!(rr.status, 200);
    let rj = String::from_utf8(rr.body).unwrap();
    assert!(rj.contains("\"frame\":["), "{rj}");
    assert!(rj.contains("\"span_lon_deg\":"), "{rj}");

    for st in ["sepia", "ink", "color", "expedition", "painted", "sketch"] {
        let mut sq = q.clone();
        sq.insert("style".into(), st.into());
        let sw = app.handle_get("/api/world", &sq);
        assert_eq!(sw.status, 200);
        let ssvg = app.handle_get("/api/world/overlay.svg", &sq);
        assert_eq!(ssvg.status, 200);
        let svg_txt = String::from_utf8(ssvg.body).unwrap();
        assert!(svg_txt.contains("id=\"layer-legend\""), "{st} SVG missing legend");
    }
}

#[test]
fn api_audit_regressions_region_inspect_downloads_clamps_and_ui() {
    let app = StudioApp::new().expect("init studio app");

    // 1. UI HTML: нет падающих showBanner/hideBanner и есть escapeHtml + showToast
    let html_res = app.handle_get("/", &HashMap::new());
    assert_eq!(html_res.status, 200);
    let html = String::from_utf8(html_res.body).expect("utf8 html");
    assert!(html.contains("function escapeHtml("), "missing XSS escapeHtml helper");
    assert!(html.contains("function showToast("), "missing toast helper");
    assert!(!html.contains("showBanner("), "broken undefined showBanner reference remains");
    assert!(!html.contains("hideBanner"), "broken undefined hideBanner reference remains");

    let mut civ_q = HashMap::new();
    civ_q.insert("seed".into(), "e".into());
    civ_q.insert("w".into(), "180".into());
    civ_q.insert("style".into(), "sepia".into());
    civ_q.insert("civ_realms".into(), "1".into());
    civ_q.insert("civ_cities".into(), "1".into());
    civ_q.insert("civ_routes".into(), "1".into());

    // 2. Ленивый экспорт SVG/PNG для мира и региона
    let dl_wsvg = app.handle_get("/api/world/download.svg", &civ_q);
    assert_eq!(dl_wsvg.status, 200);
    let wsvg = String::from_utf8(dl_wsvg.body).expect("utf8 wsvg");
    assert!(wsvg.contains("data:image/png;base64,"), "standalone SVG must embed base64 PNG");

    let dl_wpng = app.handle_get("/api/world/download.png", &civ_q);
    assert_eq!(dl_wpng.status, 200);
    assert_eq!(&dl_wpng.body[..8], b"\x89PNG\r\n\x1a\n");

    let mut reg_q = civ_q.clone();
    reg_q.insert("lat".into(), "0.0".into());
    reg_q.insert("lon".into(), "0.0".into());
    reg_q.insert("span".into(), "20".into());
    reg_q.insert("scale".into(), "4".into());
    reg_q.insert("target_w".into(), "800".into());

    let dl_rsvg = app.handle_get("/api/region/download.svg", &reg_q);
    assert_eq!(dl_rsvg.status, 200);
    let rsvg = String::from_utf8(dl_rsvg.body).expect("utf8 rsvg");
    assert!(rsvg.contains("data:image/png;base64,"));

    let dl_rpng = app.handle_get("/api/region/download.png", &reg_q);
    assert_eq!(dl_rpng.status, 200);
    assert_eq!(&dl_rpng.body[..8], b"\x89PNG\r\n\x1a\n");

    // 3. Инспекция в режиме region работает по региональным координатам
    let mut ri_q = reg_q.clone();
    ri_q.insert("mode".into(), "region".into());
    ri_q.insert("px".into(), "400".into());
    ri_q.insert("py".into(), "250".into());
    let ri_res = app.handle_get("/api/inspect", &ri_q);
    assert_eq!(ri_res.status, 200);
    let ri_json = String::from_utf8(ri_res.body).expect("utf8 reg inspect");
    assert!(ri_json.contains("\"in_bounds\":true"), "reg_inspect={ri_json}");

    // 4. Широкие физические ползунки (water_depth 1.9 vs 3.3, activity 0.55 vs 1.45) не зажимаются сервером и реально меняют мир
    let mut shallow_q = HashMap::new();
    shallow_q.insert("seed".into(), "e".into());
    shallow_q.insert("w".into(), "180".into());
    shallow_q.insert("water_depth".into(), "1.90".into());
    shallow_q.insert("activity".into(), "0.55".into());
    let shallow_world = String::from_utf8(app.handle_get("/api/world", &shallow_q).body).unwrap();
    assert!(shallow_world.contains("water_depth=1.900"), "world={shallow_world}");
    assert!(shallow_world.contains("activity=0.550"), "world={shallow_world}");

    let mut deep_q = shallow_q.clone();
    deep_q.insert("water_depth".into(), "3.30".into());
    deep_q.insert("activity".into(), "1.45".into());
    let deep_world = String::from_utf8(app.handle_get("/api/world", &deep_q).body).unwrap();
    assert!(deep_world.contains("water_depth=3.300"), "world={deep_world}");
    assert!(deep_world.contains("activity=1.450"), "world={deep_world}");

    let mut ins_sh = shallow_q.clone();
    ins_sh.insert("lat".into(), "10".into());
    ins_sh.insert("lon".into(), "20".into());
    let ins_sh_json = String::from_utf8(app.handle_get("/api/inspect", &ins_sh).body).unwrap();

    let mut ins_dp = deep_q.clone();
    ins_dp.insert("lat".into(), "10".into());
    ins_dp.insert("lon".into(), "20".into());
    let ins_dp_json = String::from_utf8(app.handle_get("/api/inspect", &ins_dp).body).unwrap();

    let (elev_sh, _) = extract_pair(&ins_sh_json, "elevation_m").unwrap();
    let (elev_dp, _) = extract_pair(&ins_dp_json, "elevation_m").unwrap();
    assert!(
        (elev_sh - elev_dp).abs() > 200.0,
        "expected wide water_depth/activity range to change elevation: shallow={elev_sh}, deep={elev_dp}"
    );
}

#[test]
fn api_region_inspect_uses_reg_window_over_point_lat_lon() {
    let app = StudioApp::new().expect("init studio app");
    let mut world_q = HashMap::new();
    world_q.insert("seed".into(), "e".into());
    world_q.insert("w".into(), "180".into());
    world_q.insert("style".into(), "sepia".into());
    world_q.insert("civ_realms".into(), "1".into());
    world_q.insert("civ_cities".into(), "1".into());
    world_q.insert("civ_routes".into(), "1".into());

    let world_json = String::from_utf8(app.handle_get("/api/world", &world_q).body).unwrap();
    let sr_off = world_json.find("\"suggested_region\":{").expect("suggested_region");
    let sr_slice = &world_json[sr_off..];
    let (reg_lat, _) = extract_pair(sr_slice, "lat").unwrap();
    let (reg_lon, _) = extract_pair(sr_slice, "lon").unwrap();
    let (reg_span, _) = extract_pair(sr_slice, "span").unwrap();

    let mut reg_q = world_q.clone();
    reg_q.insert("lat".into(), format!("{reg_lat:.4}"));
    reg_q.insert("lon".into(), format!("{reg_lon:.4}"));
    reg_q.insert("span".into(), format!("{reg_span:.1}"));
    reg_q.insert("scale".into(), "4".into());
    let reg_json = String::from_utf8(app.handle_get("/api/region", &reg_q).body).unwrap();

    let rst_off = reg_json.find("\"id\":\"rst_").expect("expected local regional settlement rst_");
    let rst_slice = &reg_json[rst_off..];
    let name_tag = "\"name\":\"";
    let name_start = rst_slice.find(name_tag).unwrap() + name_tag.len();
    let name_end = rst_slice[name_start..].find('"').unwrap();
    let rst_name = &rst_slice[name_start..name_start + name_end];
    let (st_lat, _) = extract_pair(rst_slice, "lat").unwrap();
    let (st_lon, _) = extract_pair(rst_slice, "lon").unwrap();

    // Симулируем inspectSettlement для местного поселения: одновременно reg_* окна и lat/lon точки
    let mut ins_q = world_q.clone();
    ins_q.insert("mode".into(), "region".into());
    ins_q.insert("reg_lat".into(), format!("{reg_lat:.4}"));
    ins_q.insert("reg_lon".into(), format!("{reg_lon:.4}"));
    ins_q.insert("reg_span".into(), format!("{reg_span:.1}"));
    ins_q.insert("scale".into(), "4".into());
    ins_q.insert("lat".into(), format!("{st_lat:.4}"));
    ins_q.insert("lon".into(), format!("{st_lon:.4}"));

    let ins_res = app.handle_get("/api/inspect", &ins_q);
    assert_eq!(ins_res.status, 200);
    let ins_json = String::from_utf8(ins_res.body).unwrap();
    assert!(
        ins_json.contains("\"settlement\":{")
            && ins_json.contains("\"id\":null")
            && ins_json.contains(&format!("\"name\":\"{rst_name}\"")),
        "expected inspect in region mode to hit on-screen reg_* window and return local settlement `{rst_name}`: {ins_json}"
    );
}

#[test]
fn resource_catalog_and_selection() {
    let app = StudioApp::new().expect("init studio app");
    let body = |t: &str| String::from_utf8(app.handle_raw_target(t).body).unwrap();
    let catalog = body("/api/resources");
    for needle in ["\"id\":\"ferrous\"", "\"id\":\"iron\",\"default\":100", "\"id\":\"mana\",\"default\":0"] {
        assert!(catalog.contains(needle), "{needle}");
    }
    let plain = body("/api/world/overlay.svg?seed=res&w=120");
    assert!(plain.contains("data-item=\"iron\""));
    assert!(!plain.contains("data-item=\"mana\""));
    let chosen = body("/api/world/overlay.svg?seed=res&w=120&res=iron:0,mana:200");
    assert!(!chosen.contains("data-item=\"iron\""));
    assert!(chosen.contains("data-item=\"mana\""));
    // Старое сохранение: восемь чисел по группам.
    let legacy = body("/api/world/overlay.svg?seed=res&w=120&res=0,100,100,100,100,100,100,100");
    assert!(!legacy.contains("data-item=\"iron\""));
    assert!(legacy.contains("data-item=\"copper\""));
    assert!(body("/api/world?seed=res&w=120&res=iron:0,mana:200").contains("res=iron:0,mana:200"));
}

#[test]
fn api_tile_caching_and_validation() {
    let app = StudioApp::new().expect("init studio app");
    let mut q = HashMap::new();
    q.insert("seed".into(), "e".into());
    q.insert("w".into(), "180".into());
    q.insert("style".into(), "ink".into());
    q.insert("level".into(), "1".into());
    q.insert("x".into(), "0".into());
    q.insert("y".into(), "0".into());

    let res1 = app.handle_get("/api/tile.png", &q);
    assert_eq!(res1.status, 200);
    assert_eq!(res1.content_type, "image/png");
    assert_eq!(res1.cache_control, "public, max-age=3600");
    assert_eq!(&res1.body[..8], b"\x89PNG\r\n\x1a\n");

    // Второй запрос (в том числе с другими параметрами цивилизации) должен попадать в физический кэш тайла.
    let mut q2 = q.clone();
    q2.insert("civ_cities".into(), "1".into());
    let res2 = app.handle_get("/api/tile.png", &q2);
    assert_eq!(res2.status, 200);
    assert_eq!(res2.cache_control, "public, max-age=3600");
    assert_eq!(res1.body, res2.body);

    for (k, v) in [("level", "0"), ("level", "99"), ("x", "99999")] {
        let mut bad = q.clone();
        bad.insert(k.into(), v.into());
        assert_eq!(app.handle_get("/api/tile.png", &bad).status, 400, "expected 400 for {k}={v}");
    }
}

#[test]
fn api_world_features_and_resources_params() {
    let app = StudioApp::new().expect("init studio app");
    let mut q = HashMap::new();
    q.insert("seed".into(), "feat-api".into());
    q.insert("w".into(), "180".into());
    q.insert("style".into(), "sepia".into());
    q.insert("res".into(), "250,50,200,100,100,100,100,100".into());
    q.insert("ruins".into(), "6".into());
    q.insert("anom".into(), "1,1,0,0,0,0".into());
    q.insert("cata".into(), "1,0,0,0,0,1".into());

    let w_res = app.handle_get("/api/world", &q);
    assert_eq!(w_res.status, 200);
    let w_json = String::from_utf8(w_res.body).expect("utf8 world");
    // Восемь чисел по группам разворачиваются в отдельные ресурсы.
    for part in ["res=iron:250", "copper:50", "diamond:200"] {
        assert!(w_json.contains(part), "{part}: world={w_json}");
    }
    assert!(w_json.contains("ruins=6"), "world={w_json}");
    assert!(w_json.contains("anom=1,1,0,0,0,0"), "world={w_json}");
    assert!(w_json.contains("cata=1,0,0,0,0,1"), "world={w_json}");
    assert!(w_json.contains("\"kind\":\"feature\""), "expected feature waypoints: {w_json}");

    // Находим координаты первой аномалии/катастрофы (с непустым subkind и kind="feature", но не "ruins")
    let search_tag = "\"kind\":\"feature\",\"subkind\":\"crystal\"";
    let off = w_json.find(search_tag).expect("expected crystal feature in waypoints");
    let slice = &w_json[off..];
    let (flat, _) = extract_pair(slice, "lat").unwrap();
    let (flon, _) = extract_pair(slice, "lon").unwrap();

    let mut ins_q = q.clone();
    ins_q.insert("lat".into(), format!("{flat:.4}"));
    ins_q.insert("lon".into(), format!("{flon:.4}"));
    let ins_res = app.handle_get("/api/inspect", &ins_q);
    assert_eq!(ins_res.status, 200);
    let ins_json = String::from_utf8(ins_res.body).expect("utf8 inspect");
    assert!(!ins_json.contains("\"zones\":\"\""), "expected non-empty zone at feature center: {ins_json}");
}

#[test]
fn api_terrain_edits_raise_land_and_keep_the_map_frame() {
    let app = StudioApp::new().expect("init studio app");
    let mut q = HashMap::new();
    q.insert("seed".to_string(), "e".to_string());
    q.insert("w".to_string(), "180".to_string());
    let body = |q: &HashMap<String, String>, path: &str| {
        let res = app.handle_get(path, q);
        assert_eq!(res.status, 200);
        String::from_utf8(res.body).expect("utf8")
    };
    let center = |s: &str| {
        let from = s.find("\"center_lon\":").expect("proj");
        s[from..from + s[from..].find(',').expect("comma")].to_string()
    };
    let plain = body(&q, "/api/world");

    // Точка в открытом океане: мазок суши поднимает там берег.
    let mut at = q.clone();
    at.insert("lat".into(), "-55.0".into());
    at.insert("lon".into(), "-120.0".into());
    let sea = body(&at, "/api/inspect");
    assert!(sea.contains("\"is_ocean\":true"), "{sea}");

    q.insert("edit".into(), "l.900.-550.-1200".into());
    let edited = body(&q, "/api/world");
    assert!(edited.contains("&edit=l.900.-550.-1200"), "правки должны попадать в ссылки: {edited}");
    assert_eq!(center(&plain), center(&edited), "разрез карты не должен смещаться");
    at.insert("edit".into(), "l.900.-550.-1200".into());
    let land = body(&at, "/api/inspect");
    assert!(land.contains("\"is_ocean\":false"), "{land}");
}

#[test]
fn api_town_plan_grows_with_settlement_tier() {
    let app = StudioApp::new().expect("init studio app");
    let mut q = HashMap::new();
    for (k, v) in [("seed", "e"), ("w", "180"), ("civ_realms", "1"), ("civ_cities", "1"), ("civ_routes", "1")] {
        q.insert(k.to_string(), v.to_string());
    }
    // Здания и улицы для каждого типа поселения, какой встретился в мире.
    let mut sizes: HashMap<String, Vec<usize>> = HashMap::new();
    for id in 0..200 {
        q.insert("settlement_id".into(), id.to_string());
        let res = app.handle_get("/api/town.svg", &q);
        if res.status == 404 {
            break;
        }
        assert_eq!(res.status, 200);
        let svg = String::from_utf8(res.body).expect("utf8");
        assert!(!svg.contains("NaN") && !svg.contains("inf "), "битые координаты, поселение {id}");
        assert!(svg.contains("Примечательные места") && svg.contains("Главн") || svg.contains("Тронная"), "нет легенды: {id}");
        let tail = svg.split("зданий на плане: ").nth(1).expect("сводка");
        let count: String = tail.chars().take_while(|c| c.is_ascii_digit() || *c == ' ').filter(|c| c.is_ascii_digit()).collect();
        let tier = svg.split(" · около ").next().and_then(|s| s.rsplit('>').next()).and_then(|s| s.split(" · ").next()).expect("тип");
        sizes.entry(tier.to_string()).or_default().push(count.parse().expect("число"));
        if id == 0 {
            let again = app.handle_get("/api/town.svg", &q);
            assert_eq!(svg.as_bytes(), again.body, "план детерминирован");
        }
    }
    let avg = |tier: &str| sizes.get(tier).map(|v| v.iter().sum::<usize>() / v.len());
    let capital = avg("Столица").expect("столица есть всегда");
    assert!(capital > 4000, "столица мала: {capital}");
    for tier in ["Крупный торговый город", "Город", "Посёлок"] {
        if let Some(n) = avg(tier) {
            assert!(n < capital, "{tier}: {n} не меньше столицы {capital}");
        }
    }
}

#[test]
fn villages_are_listed_and_have_plans() {
    let app = StudioApp::new().expect("init studio app");
    let mut q = HashMap::new();
    for (k, v) in [("seed", "e"), ("w", "180"), ("civ_realms", "1"), ("civ_cities", "1"), ("civ_routes", "1")] {
        q.insert(k.to_string(), v.to_string());
    }
    let res = app.handle_get("/api/villages", &q);
    assert_eq!(res.status, 200);
    let json = String::from_utf8(res.body).expect("utf8");
    let count = json.matches("\"id\":").count();
    assert!(count > 10, "деревень слишком мало: {count}");
    // Каждый вид деревни строит свой план без ошибок.
    for id in 100_000..100_000 + count {
        q.insert("settlement_id".into(), id.to_string());
        let plan = app.handle_get("/api/town.svg", &q);
        assert_eq!(plan.status, 200, "нет плана деревни {id}");
        let svg = String::from_utf8(plan.body).expect("utf8");
        assert!(svg.contains("Деревня · ") && !svg.contains("NaN"), "план деревни {id}");
    }
    q.insert("settlement_id".into(), (100_000 + count).to_string());
    assert_eq!(app.handle_get("/api/town.svg", &q).status, 404);
    // Без поселений нет и деревень.
    q.insert("civ_cities".into(), "0".into());
    q.insert("civ_realms".into(), "0".into());
    q.insert("civ_routes".into(), "0".into());
    let empty = app.handle_get("/api/villages", &q);
    assert_eq!(String::from_utf8(empty.body).expect("utf8"), "{\"villages\":[]}");
}
