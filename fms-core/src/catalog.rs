//! Каталог природных и фэнтезийных ресурсов. У каждого ресурса свои природные условия
//! (породы, тектоника, климат, биом, вода); залежи ставятся только там, где они выполняются.

use crate::biomes::{Bedrock, Biome, Biomes};
use crate::climate::Climate;
use crate::erosion::ErosionResult;
use crate::features::{contains_point, AnomalyKind, CatastropheKind, FeatureKind, WorldFeature};
use crate::grid::{slope_field, Grid};
use crate::hydrology::Hydrology;
use crate::resources::ResourceKind;
use crate::rng::{Noise, Rng};
use crate::tectonic::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Ferrous,
    NonFerrous,
    Precious,
    Rare,
    Gems,
    Fuel,
    Chemical,
    Building,
    Timber,
    Crops,
    Animals,
    Waters,
    FantasyMetals,
    FantasyMinerals,
    FantasyNature,
}

impl Category {
    pub const ALL: [Category; 15] = [
        Self::Ferrous,
        Self::NonFerrous,
        Self::Precious,
        Self::Rare,
        Self::Gems,
        Self::Fuel,
        Self::Chemical,
        Self::Building,
        Self::Timber,
        Self::Crops,
        Self::Animals,
        Self::Waters,
        Self::FantasyMetals,
        Self::FantasyMinerals,
        Self::FantasyNature,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Ferrous => "ferrous",
            Self::NonFerrous => "nonferrous",
            Self::Precious => "precious",
            Self::Rare => "rare",
            Self::Gems => "gems",
            Self::Fuel => "fuel",
            Self::Chemical => "chemical",
            Self::Building => "building",
            Self::Timber => "timber",
            Self::Crops => "crops",
            Self::Animals => "animals",
            Self::Waters => "waters",
            Self::FantasyMetals => "fmetals",
            Self::FantasyMinerals => "fminerals",
            Self::FantasyNature => "fnature",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Ferrous => "Чёрные металлы",
            Self::NonFerrous => "Цветные металлы",
            Self::Precious => "Благородные металлы",
            Self::Rare => "Редкие и радиоактивные металлы",
            Self::Gems => "Драгоценные и поделочные камни",
            Self::Fuel => "Топливо",
            Self::Chemical => "Соли и химическое сырьё",
            Self::Building => "Строительные материалы",
            Self::Timber => "Лес и древесина",
            Self::Crops => "Растения и культуры",
            Self::Animals => "Животные",
            Self::Waters => "Морские и речные ресурсы",
            Self::FantasyMetals => "Волшебные металлы",
            Self::FantasyMinerals => "Волшебные камни и вещества",
            Self::FantasyNature => "Волшебные растения и существа",
        }
    }

    pub fn is_fantasy(self) -> bool {
        matches!(self, Self::FantasyMetals | Self::FantasyMinerals | Self::FantasyNature)
    }

    /// Цвет метки на карте.
    pub fn color(self) -> &'static str {
        match self {
            Self::Ferrous => "#6d7885",
            Self::NonFerrous => "#c0703a",
            Self::Precious => "#d4a62a",
            Self::Rare => "#6f8f3a",
            Self::Gems => "#2f9e8f",
            Self::Fuel => "#3d3835",
            Self::Chemical => "#d8d2c4",
            Self::Building => "#a08a6c",
            Self::Timber => "#4f7a3c",
            Self::Crops => "#c9b44a",
            Self::Animals => "#96603c",
            Self::Waters => "#3d74a8",
            Self::FantasyMetals => "#8f6bd1",
            Self::FantasyMinerals => "#c0509c",
            Self::FantasyNature => "#3fb06a",
        }
    }
}

/// Природные условия клетки (доли `0..1`, климат — в обычных единицах).
#[derive(Clone, Copy)]
pub struct Site {
    pub land: bool,
    pub ocean: bool,
    pub lake: bool,
    /// Суша у моря.
    pub coast: bool,
    /// Мелководье шельфа.
    pub shelf: bool,
    pub river: bool,
    /// Крупная река.
    pub big_river: bool,
    pub delta: bool,
    pub oasis: bool,
    /// Солончак или бессточное озеро рядом.
    pub brine: bool,
    pub elev: f32,
    pub depth: f32,
    pub slope: f32,
    pub temp: f32,
    pub warm: f32,
    pub cold: f32,
    pub rain: f32,
    /// Индекс увлажнения: меньше `0.2` — пустыня.
    pub moist: f32,
    pub glacier: f32,
    pub perma: f32,
    pub fertile: f32,
    pub upwell: f32,
    pub shield: bool,
    pub platform: bool,
    pub orogen: bool,
    pub lava_rock: bool,
    pub rift_rock: bool,
    pub alluvial: bool,
    pub volc: f32,
    pub rift: f32,
    pub fore: f32,
    pub sediment: f32,
    pub suture: f32,
    pub young: f32,
    /// Субдукционная окраина.
    pub arc: bool,
    pub passive: bool,
    pub incised: f32,
    /// Была под морем в прошлом.
    pub drowned: f32,
    pub biome: Biome,
    pub crystal: bool,
    pub meteor: bool,
    pub blight: bool,
    pub storm: bool,
    pub frost: bool,
    pub giant: bool,
}

pub struct Item {
    pub slug: &'static str,
    pub name: &'static str,
    pub category: Category,
    /// Короткая метка на карте.
    pub abbr: &'static str,
    /// Где встречается (для карточки).
    pub habitat: &'static str,
    /// Группа расчётного поля `Resources`, на которую влияет обилие.
    pub base: Option<ResourceKind>,
    /// Число залежей при обычном обилии.
    pub count: u16,
    /// Минимальное расстояние между залежами.
    pub gap_km: f32,
    /// Пригодность клетки `0..1`.
    pub suit: fn(&Site) -> f32,
}

/// Залежь или место добычи конкретного ресурса.
#[derive(Clone, Debug)]
pub struct ItemDeposit {
    pub item: u16,
    pub cell: usize,
    pub richness: f32,
}

fn on(c: bool, v: f32) -> f32 {
    if c {
        v
    } else {
        0.0
    }
}

/// `1` внутри `[a, b]`, плавный спад за краями на `soft`.
fn band(v: f32, a: f32, b: f32, soft: f32) -> f32 {
    if v < a {
        (1.0 - (a - v) / soft).max(0.0)
    } else if v > b {
        (1.0 - (v - b) / soft).max(0.0)
    } else {
        1.0
    }
}

fn max_of(v: &[f32]) -> f32 {
    v.iter().copied().fold(0.0, f32::max).min(1.0)
}

fn dry(s: &Site) -> f32 {
    ((0.45 - s.moist) / 0.3).clamp(0.0, 1.0)
}

fn ground(s: &Site, v: f32) -> f32 {
    on(s.land, v)
}

fn flat(s: &Site) -> f32 {
    (1.0 - s.slope / 0.05).clamp(0.0, 1.0)
}

fn heights(s: &Site, from: f32) -> f32 {
    ((s.elev - from) / 0.8).clamp(0.0, 1.0)
}

fn forest(s: &Site, biomes: &[Biome]) -> f32 {
    on(s.land && biomes.contains(&s.biome), 1.0)
}

/// Россыпь: река, вымывающая породу из гор.
fn placer(s: &Site, source: bool) -> f32 {
    on(s.land && source && (s.river || s.alluvial), 0.8)
}

macro_rules! items {
    ($($slug:literal, $name:literal, $cat:ident, $abbr:literal, $base:expr, $count:literal, $gap:literal, $habitat:literal, $suit:expr;)*) => {
        &[$(Item {
            slug: $slug,
            name: $name,
            category: Category::$cat,
            abbr: $abbr,
            base: $base,
            count: $count,
            gap_km: $gap as f32,
            habitat: $habitat,
            suit: $suit,
        }),*]
    };
}

const IRON: Option<ResourceKind> = Some(ResourceKind::Iron);
const COPPER: Option<ResourceKind> = Some(ResourceKind::CopperGold);
const GEM: Option<ResourceKind> = Some(ResourceKind::GemsRare);
const COAL: Option<ResourceKind> = Some(ResourceKind::Coal);
const OIL: Option<ResourceKind> = Some(ResourceKind::Hydrocarbons);
const SALT: Option<ResourceKind> = Some(ResourceKind::Salt);
const WOOD: Option<ResourceKind> = Some(ResourceKind::Timber);
const FISH: Option<ResourceKind> = Some(ResourceKind::Fishery);

use Biome as B;

/// Все ресурсы. Порядок значим только внутри одной версии программы: сохранения ссылаются на `slug`.
pub static CATALOG: &[Item] = items![
    // Чёрные металлы
    "iron", "Железная руда", Ferrous, "Fe", IRON, 16, 500, "Древние кристаллические щиты и корни старых гор.",
        |s| ground(s, max_of(&[on(s.shield, 0.85), on(s.orogen, 0.55 + 0.4 * s.incised), on(s.lava_rock, 0.4), on(s.meteor, 1.0)]));
    "manganese", "Марганец", Ferrous, "Mn", IRON, 6, 900, "Осадки древних мелководных морей и щиты.",
        |s| ground(s, max_of(&[on(s.platform, 0.4 + 0.6 * s.drowned), on(s.shield, 0.45)]));
    "chromium", "Хром", Ferrous, "Cr", IRON, 4, 1100, "Швы столкновения плит, где вышли мантийные породы.",
        |s| ground(s, max_of(&[s.suture * 1.6, on(s.shield, 0.35 + s.volc)]));
    "titanium", "Титан", Ferrous, "Ti", IRON, 5, 900, "Щиты и прибрежные россыпи тяжёлых песков.",
        |s| ground(s, max_of(&[on(s.shield, 0.55), on(s.coast && s.alluvial, 0.8)]));
    "vanadium", "Ванадий", Ferrous, "V", IRON, 3, 1200, "Титаномагнетиты щитов и старых гор.",
        |s| ground(s, max_of(&[on(s.shield, 0.55 + s.rift), on(s.orogen && s.young < 0.3, 0.5)]));

    // Цветные металлы
    "copper", "Медь", NonFerrous, "Cu", COPPER, 14, 500, "Вулканические дуги над погружающимися плитами и молодые горы.",
        |s| ground(s, max_of(&[on(s.arc, 0.8), s.young * 0.8, s.volc]));
    "lead", "Свинец", NonFerrous, "Pb", COPPER, 7, 800, "Известняковые толщи у старых гор.",
        |s| ground(s, max_of(&[on(s.platform, 0.35 + s.sediment * 0.6), on(s.orogen && s.young < 0.4, 0.75)]));
    "zinc", "Цинк", NonFerrous, "Zn", COPPER, 7, 800, "Рудные жилы вместе со свинцом.",
        |s| ground(s, max_of(&[on(s.platform, 0.3 + s.sediment * 0.65), on(s.orogen && s.young < 0.4, 0.7)]));
    "tin", "Олово", NonFerrous, "Sn", COPPER, 6, 900, "Гранитные массивы старых гор и речные россыпи ниже них.",
        |s| max_of(&[ground(s, on(s.orogen && s.young < 0.45, 0.75)), placer(s, s.orogen && s.temp > 16.0)]);
    "nickel", "Никель", NonFerrous, "Ni", IRON, 5, 1000, "Древние лавы щитов и тропические коры выветривания.",
        |s| ground(s, max_of(&[on(s.shield, 0.45 + s.volc), on(s.shield && s.temp > 22.0 && s.rain > 1200.0, 0.85), on(s.meteor, 0.9)]));
    "bauxite", "Бокситы (алюминий)", NonFerrous, "Al", None, 9, 700, "Жаркие и влажные равнины с глубоким выветриванием.",
        |s| ground(s, band(s.temp, 21.0, 32.0, 4.0) * band(s.rain, 1200.0, 4000.0, 400.0) * flat(s));
    "magnesium", "Магнезит", NonFerrous, "Mg", None, 4, 1100, "Метаморфические пояса и древние лагуны.",
        |s| ground(s, max_of(&[on(s.orogen, 0.5), s.suture, on(s.platform && s.drowned > 0.2, 0.55 * dry(s))]));
    "cobalt", "Кобальт", NonFerrous, "Co", IRON, 3, 1300, "Медные пояса древних рифтов.",
        |s| ground(s, max_of(&[on(s.shield, 0.35) + s.rift, s.suture * 0.9]));
    "tungsten", "Вольфрам", NonFerrous, "W", IRON, 4, 1000, "Контакты гранитов в горах.",
        |s| ground(s, on(s.orogen, 0.5 + 0.5 * s.incised));
    "molybdenum", "Молибден", NonFerrous, "Mo", COPPER, 4, 1000, "Гранитные интрузии молодых гор.",
        |s| ground(s, max_of(&[on(s.orogen, s.young), on(s.arc, 0.55)]));
    "mercury", "Ртуть (киноварь)", NonFerrous, "Hg", COPPER, 3, 1100, "Молодые разломы вулканических областей.",
        |s| ground(s, max_of(&[s.volc * 0.9, on(s.arc, 0.45 + s.young * 0.4)]));
    "antimony", "Сурьма", NonFerrous, "Sb", COPPER, 3, 1100, "Горячие жилы горных поясов.",
        |s| ground(s, on(s.orogen, 0.45 + s.volc));

    // Благородные металлы
    "gold", "Золото", Precious, "Au", COPPER, 9, 650, "Кварцевые жилы гор и россыпи в реках ниже них.",
        |s| max_of(&[ground(s, max_of(&[s.suture * 1.3, on(s.orogen, 0.4 + 0.4 * s.incised), on(s.shield, 0.4)])), placer(s, s.orogen || s.incised > 0.25)]);
    "silver", "Серебро", Precious, "Ag", COPPER, 8, 700, "Жилы вулканических дуг и высоких гор.",
        |s| ground(s, max_of(&[on(s.arc, 0.8), s.volc * 0.7, on(s.orogen, 0.4 + 0.4 * heights(s, 1.0))]));
    "platinum", "Платина", Precious, "Pt", COPPER, 2, 2000, "Редкие основные массивы щитов и россыпи рек.",
        |s| max_of(&[ground(s, max_of(&[on(s.shield, 0.3 + s.volc), s.suture])), placer(s, s.suture > 0.2)]);

    // Редкие и радиоактивные
    "lithium", "Литий", Rare, "Li", GEM, 4, 900, "Высокогорные солончаки и пегматиты старых гор.",
        |s| ground(s, max_of(&[on(s.brine, 0.7 + 0.3 * heights(s, 1.0)) * dry(s), on(s.orogen && s.young < 0.3, 0.5)]));
    "rare_earths", "Редкоземельные элементы", Rare, "РЗ", GEM, 4, 1200, "Щелочные породы рифтов и древних щитов.",
        |s| ground(s, max_of(&[s.rift * 1.5, on(s.rift_rock, 0.8), on(s.shield, 0.45)]));
    "uranium", "Уран", Rare, "U", GEM, 5, 1000, "Древние граниты щитов и песчаники сухих впадин.",
        |s| ground(s, max_of(&[on(s.shield, 0.6), on(s.platform, 0.65 * dry(s))]));
    "tantalum", "Тантал и ниобий", Rare, "Ta", GEM, 3, 1400, "Пегматиты щитов и рифтов.",
        |s| ground(s, max_of(&[on(s.shield, 0.55 + s.rift), s.rift]));

    // Камни
    "diamond", "Алмазы", Gems, "Ал", GEM, 4, 1300, "Кимберлитовые трубки древних щитов и россыпи рек на них.",
        |s| max_of(&[ground(s, on(s.shield && s.young < 0.1, 0.55 + s.rift)), placer(s, s.shield), on(s.crystal && s.land, 0.9)]);
    "ruby", "Рубины и сапфиры", Gems, "Рб", GEM, 4, 900, "Мраморы горных швов и тропические россыпи.",
        |s| max_of(&[ground(s, max_of(&[s.suture * 1.4, on(s.orogen, 0.45)])), placer(s, s.orogen && s.temp > 20.0), on(s.crystal && s.land, 0.9)]);
    "emerald", "Изумруды", Gems, "Из", GEM, 3, 1100, "Сланцы там, где граниты прорывают горные швы.",
        |s| ground(s, max_of(&[s.suture * 1.4, on(s.orogen && s.young > 0.2, 0.55), on(s.crystal, 0.85)]));
    "jade", "Нефрит и жадеит", Gems, "Нф", GEM, 4, 900, "Зоны высокого давления у погружающихся плит.",
        |s| ground(s, max_of(&[s.suture * 1.2, on(s.arc, 0.6)]));
    "lapis", "Лазурит", Gems, "Лз", GEM, 2, 1500, "Высокогорные мраморы.",
        |s| ground(s, on(s.orogen && s.sediment > 0.02, 0.35 + 0.65 * heights(s, 1.2)) + on(s.orogen, 0.3 * heights(s, 2.0)));
    "crystals", "Аметист, топаз, горный хрусталь", Gems, "Хр", GEM, 8, 650, "Пустоты в лавах и жилы гор.",
        |s| ground(s, max_of(&[s.volc * 0.8, on(s.orogen, 0.55), on(s.lava_rock, 0.65), on(s.crystal, 1.0)]));
    "turquoise", "Бирюза", Gems, "Бр", GEM, 3, 900, "Сухие края с медными породами.",
        |s| ground(s, dry(s) * max_of(&[on(s.arc, 0.9), s.volc, s.young * 0.8, on(s.orogen, 0.55)]));
    "malachite", "Малахит", Gems, "Мл", COPPER, 3, 900, "Окисленные шапки медных залежей в известняках.",
        |s| ground(s, max_of(&[on(s.arc && s.sediment > 0.02, 0.7), on(s.platform && s.young > 0.15, 0.65), on(s.orogen && s.drowned > 0.2, 0.55)]));
    "opal", "Опал", Gems, "Оп", GEM, 3, 900, "Осадочные породы засушливых равнин.",
        |s| ground(s, on(s.platform, dry(s) * 0.9));
    "amber", "Янтарь", Gems, "Ян", OIL, 4, 900, "Берега прохладных морей, где росли древние смолистые леса.",
        |s| ground(s, on(s.coast && !s.orogen, band(s.temp, -2.0, 14.0, 4.0) * (0.55 + s.sediment * 0.45)));

    // Топливо
    "coal", "Каменный уголь", Fuel, "Уг", COAL, 14, 550, "Предгорные прогибы и впадины с древними болотными лесами.",
        |s| ground(s, max_of(&[s.fore * 1.2, on(s.platform, 0.4 + 0.5 * s.drowned), on(s.alluvial, 0.45)]) * on(!s.lava_rock, 1.0));
    "lignite", "Бурый уголь", Fuel, "БУ", COAL, 7, 700, "Молодые осадки низменных равнин.",
        |s| ground(s, on(s.platform || s.alluvial, flat(s) * band(s.elev, 0.0, 0.5, 0.3)));
    "peat", "Торф", Fuel, "Тф", COAL, 12, 450, "Болота и сырые холодные равнины.",
        |s| ground(s, max_of(&[forest(s, &[B::Wetland]), on(matches!(s.biome, B::BorealForest | B::Tundra) && s.moist > 0.8, flat(s) * 0.9)]));
    "oil", "Нефть", Fuel, "Нт", OIL, 10, 650, "Мощные морские осадки: прогибы, рифты и шельфы.",
        |s| max_of(&[ground(s, max_of(&[s.sediment * 1.5, s.fore * 0.9, on(s.platform, s.drowned * 0.8)])), on(s.shelf, s.sediment * 1.6)]);
    "gas", "Природный газ", Fuel, "Гз", OIL, 10, 650, "Глубокие осадочные бассейны и шельфы.",
        |s| max_of(&[ground(s, max_of(&[s.sediment * 1.3, s.fore, on(s.platform, 0.25 + s.drowned * 0.6)])), on(s.shelf, 0.15 + s.sediment * 1.4)]);
    "bitumen", "Природный асфальт", Fuel, "Бт", OIL, 4, 800, "Выходы нефти на поверхность в предгорьях.",
        |s| ground(s, max_of(&[s.fore, s.sediment * s.young * 1.6, s.sediment * 0.8 * dry(s)]));

    // Соли и химическое сырьё
    "salt", "Каменная соль", Chemical, "Сл", SALT, 12, 550, "Солончаки и высохшие морские впадины в сухом климате.",
        |s| ground(s, max_of(&[on(s.brine, 1.0), on(s.platform, dry(s) * (0.45 + s.sediment))]));
    "potash", "Калийная соль", Chemical, "K", SALT, 4, 1100, "Древние усыхавшие моря.",
        |s| ground(s, on(s.platform && s.drowned > 0.15, 0.45 + s.sediment + 0.2 * dry(s)));
    "sulfur", "Сера", Chemical, "S", SALT, 7, 600, "Вулканы и их горячие источники.",
        |s| ground(s, max_of(&[s.volc * 1.3, on(s.lava_rock, 0.8), on(s.platform && s.sediment > 0.2, 0.4 * dry(s))]));
    "saltpeter", "Селитра", Chemical, "Св", None, 4, 700, "Крайне сухие пустыни, где соли не вымываются.",
        |s| ground(s, ((0.14 - s.moist) / 0.1).clamp(0.0, 1.0) * flat(s));
    "phosphorite", "Фосфориты", Chemical, "P", None, 6, 900, "Древние шельфы с подъёмом глубинных вод.",
        |s| max_of(&[ground(s, on(s.platform, s.drowned * 0.9 + s.sediment * 0.5)), on(s.shelf, s.upwell * 1.5)]);
    "gypsum", "Гипс", Chemical, "Гп", None, 7, 700, "Высохшие лагуны и озёра.",
        |s| ground(s, max_of(&[on(s.brine, 0.8), on(s.platform, dry(s) * 0.7 + s.drowned * 0.2)]));
    "soda", "Сода и бура", Chemical, "Na", SALT, 4, 700, "Бессточные озёра сухих и вулканических краёв.",
        |s| ground(s, on(s.brine, 0.7 + s.volc * 0.3));

    // Строительные материалы
    "limestone", "Известняк", Building, "Из-к", None, 14, 500, "Бывшее морское дно на платформах.",
        |s| ground(s, on(s.platform && !s.lava_rock, 0.45 + s.drowned * 0.5 + s.sediment * 0.4));
    "marble", "Мрамор", Building, "Мр", None, 6, 700, "Известняки, преобразованные горообразованием.",
        |s| ground(s, on(s.orogen, 0.4 + s.drowned * 0.5 + s.sediment * 0.5));
    "granite", "Гранит", Building, "Гр", None, 10, 600, "Щиты и глубоко размытые горы.",
        |s| ground(s, max_of(&[on(s.shield, 0.7), on(s.orogen, 0.4 + 0.6 * s.incised)]));
    "sandstone", "Песчаник", Building, "Пс", None, 9, 600, "Платформы из древних песков.",
        |s| ground(s, on(s.platform, 0.45 + 0.4 * dry(s)));
    "clay", "Глина", Building, "Гл", None, 14, 450, "Речные долины и поймы.",
        |s| ground(s, max_of(&[on(s.alluvial, 0.85), on(s.river && s.slope < 0.02, 0.65), on(s.delta, 1.0)]));
    "kaolin", "Каолин (фарфоровая глина)", Building, "Кл", None, 4, 1000, "Выветрелые граниты тёплого влажного климата.",
        |s| ground(s, on(s.shield || s.orogen, band(s.temp, 14.0, 28.0, 6.0) * band(s.rain, 900.0, 2500.0, 300.0) * flat(s)));
    "quartz_sand", "Стекольный песок", Building, "Пк", None, 7, 700, "Морские пляжи и песчаные речные террасы.",
        |s| ground(s, max_of(&[on(s.coast && s.elev < 0.3, 0.75), on(s.river && s.platform, 0.6)]));
    "slate", "Сланец", Building, "Сц", None, 6, 700, "Старые разрушенные горы.",
        |s| ground(s, on(s.orogen && s.young < 0.35, 0.8));
    "obsidian", "Обсидиан", Building, "Об", None, 4, 600, "Свежие лавовые потоки.",
        |s| ground(s, max_of(&[s.volc * 1.4, on(s.lava_rock, 0.7)]));
    "basalt", "Базальт", Building, "Бз", None, 6, 700, "Вулканические провинции.",
        |s| ground(s, max_of(&[on(s.lava_rock, 0.95), s.volc, on(s.rift_rock, 0.55)]));

    // Лес
    "oak", "Дуб и бук", Timber, "Дб", WOOD, 12, 550, "Широколиственные леса умеренного пояса.",
        |s| forest(s, &[B::TemperateForest]) * band(s.temp, 6.0, 16.0, 3.0);
    "pine", "Сосна и ель", Timber, "Сс", WOOD, 14, 550, "Северная тайга и горные хвойные леса.",
        |s| max_of(&[forest(s, &[B::BorealForest]), forest(s, &[B::TemperateForest]) * band(s.temp, 0.0, 8.0, 3.0)]);
    "cedar", "Кедр и лиственница", Timber, "Кд", WOOD, 6, 800, "Влажные умеренные и горные леса.",
        |s| max_of(&[forest(s, &[B::TemperateRainforest]), forest(s, &[B::BorealForest]) * on(s.elev > 0.5, 0.8)]);
    "teak", "Тик", Timber, "Тк", WOOD, 6, 800, "Тропические леса с сухим сезоном.",
        |s| forest(s, &[B::TropicalSeasonalForest]);
    "mahogany", "Красное и чёрное дерево", Timber, "КД", WOOD, 7, 700, "Влажные тропические леса.",
        |s| forest(s, &[B::TropicalRainforest]);
    "bamboo", "Бамбук", Timber, "Бб", WOOD, 6, 700, "Тёплые и дождливые края.",
        |s| forest(s, &[B::TropicalRainforest, B::TropicalSeasonalForest, B::TemperateRainforest]) * band(s.temp, 17.0, 28.0, 5.0);
    "cork", "Пробковый дуб", Timber, "Пр", WOOD, 4, 700, "Средиземноморские рощи.",
        |s| forest(s, &[B::Mediterranean]);
    "rubber", "Каучук", Timber, "Кч", None, 5, 700, "Низинные экваториальные леса.",
        |s| forest(s, &[B::TropicalRainforest]) * band(s.elev, 0.0, 0.6, 0.3) * band(s.temp, 23.0, 32.0, 3.0);
    "resin", "Смола и дёготь", Timber, "См", WOOD, 7, 700, "Хвойные боры.",
        |s| forest(s, &[B::BorealForest]) * band(s.temp, -3.0, 8.0, 4.0);

    // Растения и культуры
    "wheat", "Пшеница", Crops, "Пш", None, 14, 500, "Плодородные равнины умеренного пояса с умеренными дождями.",
        |s| ground(s, s.fertile.sqrt() * band(s.temp, 5.0, 18.0, 4.0) * band(s.rain, 350.0, 900.0, 200.0) * flat(s));
    "rice", "Рис", Crops, "Рс", None, 11, 500, "Тёплые поймы, дельты и болота.",
        |s| ground(s, on(s.river || s.delta || s.biome == B::Wetland, 1.0) * band(s.warm, 22.0, 34.0, 4.0) * band(s.rain, 900.0, 4000.0, 400.0) * flat(s));
    "millet", "Просо и сорго", Crops, "Пр-о", None, 8, 600, "Жаркие саванны с коротким дождливым сезоном.",
        |s| ground(s, band(s.temp, 18.0, 30.0, 4.0) * band(s.rain, 350.0, 900.0, 200.0) * flat(s));
    "grapes", "Виноград", Crops, "Вн", None, 8, 500, "Солнечные склоны с мягкой зимой.",
        |s| ground(s, band(s.temp, 11.0, 18.0, 3.0) * band(s.cold, -2.0, 12.0, 4.0) * band(s.rain, 350.0, 900.0, 200.0));
    "olives", "Оливы", Crops, "Ол", None, 7, 500, "Средиземноморский климат.",
        |s| forest(s, &[B::Mediterranean]);
    "dates", "Финиковые пальмы", Crops, "Фн", None, 6, 500, "Оазисы и речные долины пустынь.",
        |s| ground(s, on((s.river && s.moist < 0.35) || s.oasis, 1.0) * band(s.temp, 18.0, 32.0, 4.0));
    "cotton", "Хлопок", Crops, "Хл", None, 7, 600, "Жаркие орошаемые долины.",
        |s| ground(s, on(s.river || s.alluvial, 1.0) * band(s.temp, 17.0, 30.0, 3.0) * flat(s));
    "flax", "Лён и конопля", Crops, "Лн", None, 8, 600, "Прохладные влажные равнины.",
        |s| ground(s, s.fertile.sqrt() * band(s.temp, 3.0, 12.0, 3.0) * band(s.rain, 500.0, 1100.0, 200.0) * flat(s));
    "sugarcane", "Сахарный тростник", Crops, "Сх", None, 6, 600, "Влажные тропические низины.",
        |s| ground(s, band(s.cold, 18.0, 32.0, 3.0) * band(s.rain, 1200.0, 3500.0, 300.0) * band(s.elev, 0.0, 0.4, 0.2) * flat(s));
    "tea", "Чай", Crops, "Чй", None, 5, 600, "Влажные субтропические предгорья.",
        |s| ground(s, band(s.temp, 13.0, 24.0, 3.0) * band(s.rain, 1200.0, 3500.0, 300.0) * band(s.elev, 0.4, 2.0, 0.3));
    "coffee", "Кофе", Crops, "Кф", None, 5, 600, "Тропические нагорья.",
        |s| ground(s, band(s.temp, 17.0, 25.0, 3.0) * band(s.cold, 14.0, 26.0, 3.0) * band(s.rain, 1000.0, 2500.0, 300.0) * band(s.elev, 0.6, 2.2, 0.3));
    "cocoa", "Какао", Crops, "Кк", None, 4, 700, "Подлесок экваториальных лесов.",
        |s| forest(s, &[B::TropicalRainforest]) * band(s.cold, 21.0, 32.0, 2.0);
    "spices", "Пряности", Crops, "Пн", None, 6, 700, "Жаркие влажные побережья и острова.",
        |s| ground(s, on(s.coast, 1.0) * band(s.cold, 18.0, 32.0, 3.0) * band(s.rain, 1300.0, 4000.0, 300.0));
    "herbs", "Лекарственные травы", Crops, "Тр", None, 8, 700, "Горные луга и степи.",
        |s| ground(s, max_of(&[on(s.biome == B::Alpine && s.temp > -4.0, 0.9), on(s.biome == B::TemperateGrassland, 0.6)]));

    // Животные
    "furs", "Пушной зверь", Animals, "Пш-н", None, 12, 650, "Тайга и лесотундра.",
        |s| ground(s, max_of(&[forest(s, &[B::BorealForest]), on(s.biome == B::Tundra, 0.65)]));
    "horses", "Дикие лошади", Animals, "Лш", None, 8, 800, "Открытые степи.",
        |s| ground(s, on(s.biome == B::TemperateGrassland, 1.0));
    "cattle", "Туры и дикий скот", Animals, "Ск", None, 8, 800, "Пастбища степей и саванн.",
        |s| ground(s, on(matches!(s.biome, B::TemperateGrassland | B::TropicalSavanna), 0.8));
    "camels", "Верблюды", Animals, "Вр", None, 5, 900, "Пустыни и сухие степи.",
        |s| ground(s, on(matches!(s.biome, B::HotDesert | B::ColdDesert), flat(s)));
    "elephants", "Слоны (кость)", Animals, "Сн", None, 5, 900, "Саванны и тропические леса.",
        |s| ground(s, max_of(&[on(s.biome == B::TropicalSavanna, 1.0), forest(s, &[B::TropicalSeasonalForest]) * 0.7]));
    "reindeer", "Северные олени", Animals, "Ол-н", None, 6, 800, "Тундра.",
        |s| ground(s, on(s.biome == B::Tundra, 1.0));
    "sheep", "Горные овцы и козы", Animals, "Ов", None, 8, 700, "Горные склоны и нагорья.",
        |s| ground(s, max_of(&[on(s.biome == B::Alpine && s.temp > -5.0, 0.9), on(s.elev > 1.0 && s.moist < 0.8, 0.7)]));
    "bees", "Дикие пчёлы (мёд и воск)", Animals, "Мд", None, 9, 650, "Лиственные леса и цветущие луга.",
        |s| max_of(&[forest(s, &[B::TemperateForest]), forest(s, &[B::Mediterranean]) * 0.7]);
    "silkworm", "Шелкопряд", Animals, "Шк", None, 4, 900, "Тёплые влажные леса с шелковицей.",
        |s| forest(s, &[B::TemperateForest, B::TemperateRainforest, B::TropicalSeasonalForest]) * band(s.temp, 12.0, 24.0, 3.0);

    // Вода
    "cod", "Треска", Waters, "Трс", FISH, 10, 700, "Холодные шельфовые моря.",
        |s| on(s.shelf, band(s.temp, -1.0, 10.0, 4.0));
    "herring", "Сельдь", Waters, "Сд", FISH, 10, 700, "Прибрежные воды умеренного пояса.",
        |s| on(s.shelf, band(s.temp, 5.0, 17.0, 4.0));
    "salmon", "Лососи", Waters, "Лс", FISH, 8, 700, "Холодные реки, впадающие в море.",
        |s| ground(s, on(s.river && (s.coast || s.big_river), band(s.temp, -2.0, 10.0, 4.0)));
    "sturgeon", "Осётр", Waters, "Ос", FISH, 6, 800, "Большие реки и озёра умеренного пояса.",
        |s| on(s.big_river || s.lake, band(s.temp, 3.0, 18.0, 4.0));
    "tuna", "Тунец", Waters, "Тн", FISH, 7, 1100, "Тёплый открытый океан с подъёмом вод.",
        |s| on(s.ocean && !s.shelf, band(s.temp, 18.0, 30.0, 4.0) * (0.4 + s.upwell * 2.0).min(1.0));
    "whales", "Киты", Waters, "Кт", FISH, 7, 1300, "Холодные воды, богатые планктоном.",
        |s| on(s.ocean && !s.shelf, max_of(&[band(s.temp, -2.0, 8.0, 4.0) * 0.85, s.upwell * 1.8]));
    "seals", "Тюлени и моржи", Waters, "Тл", FISH, 6, 900, "Ледовые берега.",
        |s| on(s.shelf || s.coast, band(s.temp, -18.0, 1.0, 4.0));
    "pearls", "Жемчуг", Waters, "Жм", None, 6, 800, "Тёплые мелководья.",
        |s| on(s.shelf, band(s.temp, 22.0, 31.0, 3.0));
    "coral", "Кораллы", Waters, "Кр", None, 7, 700, "Чистые тёплые отмели вдали от речного ила.",
        |s| on(s.shelf && !s.delta, band(s.temp, 23.0, 30.0, 2.0) * band(s.depth, 0.0, 0.12, 0.08));
    "sea_salt", "Морская соль", Waters, "МС", SALT, 6, 700, "Низкие берега жарких сухих морей.",
        |s| ground(s, on(s.coast && s.elev < 0.4, dry(s) * band(s.temp, 18.0, 32.0, 5.0)));

    // Волшебные металлы
    "mithril", "Мифрил", FantasyMetals, "Мф", None, 3, 1800, "Корни высочайших гор.",
        |s| ground(s, on(s.orogen || s.shield, heights(s, 1.2) + 0.3 * s.incised));
    "adamant", "Адамант", FantasyMetals, "Ад", None, 3, 1800, "Недра вулканов.",
        |s| ground(s, max_of(&[s.volc * 1.3, on(s.lava_rock, 0.75)]));
    "starmetal", "Звёздное железо", FantasyMetals, "Зв", None, 3, 1500, "Кратеры павших небесных камней, реже древние щиты.",
        |s| ground(s, max_of(&[on(s.meteor, 1.0), on(s.shield && s.young < 0.05, 0.4)]));
    "orichalcum", "Орихалк", FantasyMetals, "Ор", None, 3, 1500, "Горные побережья над погружающимися плитами.",
        |s| ground(s, max_of(&[on(s.arc && s.coast, 0.95), on(s.arc, 0.6)]));
    "moonsilver", "Лунное серебро", FantasyMetals, "ЛС", None, 3, 1500, "Холодные горные вершины.",
        |s| ground(s, band(s.temp, -25.0, 2.0, 5.0) * heights(s, 0.8));

    // Волшебные камни и вещества
    "mana", "Кристаллы маны", FantasyMinerals, "Мн", None, 5, 1200, "Разломы земной коры и кристальные поля.",
        |s| ground(s, max_of(&[on(s.crystal, 1.0), s.rift * 1.6, on(s.rift_rock, 0.7), s.suture * 0.8]));
    "aether", "Эфирий", FantasyMinerals, "Эф", None, 3, 1600, "Там, где бушуют вечные бури, и на высочайших пиках.",
        |s| ground(s, max_of(&[on(s.storm, 1.0), heights(s, 2.0)]));
    "dragonbone", "Драконьи кости", FantasyMinerals, "ДК", None, 3, 1500, "Размытые пустынные ущелья, обнажающие древние слои.",
        |s| ground(s, dry(s) * max_of(&[on(s.platform, 0.7 + s.incised), s.incised * 1.4]));
    "bloodstone", "Кровавый камень", FantasyMinerals, "КК", None, 3, 1300, "Проклятые пустоши и мёртвые солончаки.",
        |s| ground(s, max_of(&[on(s.blight, 1.0), on(s.brine, 0.6)]));
    "everice", "Вечный лёд", FantasyMinerals, "ВЛ", None, 3, 1300, "Земли, где мерзлота не тает.",
        |s| ground(s, max_of(&[on(s.frost, 1.0), s.perma * 0.8]));
    "fireopal", "Сердце пламени", FantasyMinerals, "СП", None, 3, 1300, "Жерла и лавовые поля.",
        |s| ground(s, max_of(&[s.volc * 1.2, on(s.lava_rock, 0.65)]) * band(s.temp, -5.0, 35.0, 5.0));

    // Волшебные растения и существа
    "ironwood", "Железное дерево", FantasyNature, "ЖД", None, 4, 1200, "Древние дремучие чащи и исполинские леса.",
        |s| max_of(&[on(s.giant && s.land, 1.0), forest(s, &[B::TemperateRainforest]) * 0.75, forest(s, &[B::BorealForest]) * 0.45]);
    "glowcap", "Светящиеся грибы", FantasyNature, "СГ", None, 4, 1100, "Сырые карстовые горы и глухие леса.",
        |s| ground(s, band(s.moist, 0.8, 4.0, 0.3) * max_of(&[on(s.orogen && s.drowned > 0.1, 0.9), forest(s, &[B::TropicalRainforest, B::TemperateRainforest]) * 0.6]));
    "moonflower", "Лунный цветок", FantasyNature, "ЛЦ", None, 4, 1100, "Прохладные горные луга.",
        |s| ground(s, on(s.biome == B::Alpine || s.elev > 1.2, band(s.temp, -6.0, 8.0, 4.0)));
    "phoenix", "Перья феникса", FantasyNature, "Фк", None, 2, 2500, "Гнёзда на вулканах и в раскалённых пустынях.",
        |s| ground(s, max_of(&[s.volc, on(s.biome == B::HotDesert && s.elev > 0.6, 0.7)]));
    "griffin", "Грифоны", FantasyNature, "Гф", None, 3, 1600, "Неприступные скалы.",
        |s| ground(s, heights(s, 1.4) * band(s.temp, -8.0, 22.0, 5.0));
    "serpent", "Чешуя морского змея", FantasyNature, "МЗ", None, 3, 2000, "Океанские глубины.",
        |s| on(s.ocean, band(s.depth, 4.0, 12.0, 1.5));
];

/// Обилие каждого ресурса каталога в процентах (`100` — обычное, `0` — нет в мире).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResourceParams {
    pub abundance_pct: Vec<u16>,
}

impl Default for ResourceParams {
    fn default() -> Self {
        let abundance_pct = CATALOG.iter().map(|i| if i.category.is_fantasy() { 0 } else { 100 }).collect();
        Self { abundance_pct }
    }
}

pub fn index_of(slug: &str) -> Option<usize> {
    CATALOG.iter().position(|i| i.slug == slug)
}

impl ResourceParams {
    pub fn set(&mut self, slug: &str, pct: u16) {
        if let Some(i) = index_of(slug) {
            self.abundance_pct[i] = pct;
        }
    }

    /// Множитель расчётного поля: среднее обилие природных ресурсов этой группы, в процентах.
    pub fn base_pct(&self, kind: ResourceKind) -> u16 {
        let (sum, n) = CATALOG
            .iter()
            .zip(&self.abundance_pct)
            .filter(|(i, _)| i.base == Some(kind))
            .fold((0u32, 0u32), |(s, n), (_, &p)| (s + u32::from(p), n + 1));
        sum.checked_div(n).map_or(100, |v| v as u16)
    }
}

/// Данные мира, нужные для оценки условий.
pub struct Inputs<'a> {
    pub grid: &'a Grid,
    pub world: &'a World,
    pub erosion: &'a ErosionResult,
    pub climate: &'a Climate,
    pub hydrology: &'a Hydrology,
    pub biomes: &'a Biomes,
    pub features: &'a [WorldFeature],
    pub seed: &'a str,
}

fn sites(inp: &Inputs) -> Vec<Site> {
    let Inputs { grid, world, erosion, climate, hydrology, biomes, features, seed } = *inp;
    let slope = slope_field(&erosion.elevation_km, grid);
    let now = world.stats.time;
    // Активная окраина в модели — узкая кромка коры; рудный пояс дуги шире и уходит вглубь суши.
    let mut arc_belt: Vec<bool> = world.margin.iter().map(|&m| m == 1).collect();
    for _ in 0..(grid.w / 100).max(1) {
        let prev = arc_belt.clone();
        for (i, v) in arc_belt.iter_mut().enumerate() {
            let (nbs, cnt) = grid.neighbors8(i);
            *v = prev[i] || nbs[..cnt].iter().any(|&n| prev[n]);
        }
    }
    let zones: Vec<(&WorldFeature, [f64; 3])> = features
        .iter()
        .filter(|f| f.kind != FeatureKind::Ruins)
        .map(|f| {
            let (x, y) = grid.xy(f.cell);
            (f, grid.unit_vec(x, y))
        })
        .collect();
    (0..grid.len())
        .map(|i| {
            let (x, y) = grid.xy(i);
            let ocean = hydrology.is_ocean[i] != 0;
            let lake = hydrology.is_lake[i] != 0;
            let land = !ocean && !lake && climate.glacier[i] < 0.6;
            let (nbs, cnt) = grid.neighbors8(i);
            let near = &nbs[..cnt];
            let elev = erosion.elevation_km[i];
            let bedrock = biomes.bedrock[i];
            let age = if world.t_oro_myr[i] < 0.0 {
                now
            } else {
                (now - f64::from(world.t_oro_myr[i])).max(0.0)
            };
            let mut s = Site {
                land,
                ocean,
                lake: lake && hydrology.is_endorheic_lake[i] == 0,
                coast: land && near.iter().any(|&n| hydrology.is_ocean[n] != 0),
                shelf: ocean && elev >= -0.28,
                river: land && hydrology.river_mask[i] != 0,
                big_river: land && hydrology.river_mask[i] != 0 && hydrology.discharge_m3s[i] > 2500.0,
                delta: hydrology.is_delta[i] != 0,
                oasis: hydrology.is_oasis[i] != 0,
                brine: land
                    && (hydrology.is_salt_flat[i] != 0
                        || near.iter().any(|&n| hydrology.is_salt_flat[n] != 0 || hydrology.is_endorheic_lake[n] != 0)),
                elev,
                depth: (-elev).max(0.0),
                slope: slope[i],
                temp: climate.temp_c[i],
                warm: climate.temp_jan_c[i].max(climate.temp_jul_c[i]),
                cold: climate.temp_jan_c[i].min(climate.temp_jul_c[i]),
                rain: climate.precip_mm[i],
                moist: climate.aridity_index[i],
                glacier: climate.glacier[i],
                perma: climate.permafrost[i],
                fertile: biomes.soil_fertility[i],
                upwell: (-climate.current_temp[i] / 6.0).clamp(0.0, 1.0),
                shield: bedrock == Bedrock::CratonShield,
                platform: bedrock == Bedrock::SedimentaryPlatform,
                orogen: bedrock == Bedrock::OrogenicFold,
                lava_rock: bedrock == Bedrock::VolcanicProvince,
                rift_rock: bedrock == Bedrock::RiftBasin,
                alluvial: bedrock == Bedrock::AlluvialPlain,
                volc: world.volcanic[i].clamp(0.0, 1.0),
                rift: world.rift[i].clamp(0.0, 1.0),
                fore: world.foreland[i].clamp(0.0, 1.0),
                sediment: (world.marine_sediment_km[i] / 1.1).clamp(0.0, 1.0),
                suture: world.suture[i].clamp(0.0, 1.0),
                young: (-age / 320.0).exp() as f32,
                arc: arc_belt[i],
                passive: world.margin[i] == 2,
                incised: (erosion.incised_km[i] / 1.2).clamp(0.0, 1.0),
                drowned: (world.submerged_myr[i] / 450.0).clamp(0.0, 1.0),
                biome: biomes.biome[i],
                crystal: false,
                meteor: false,
                blight: false,
                storm: false,
                frost: false,
                giant: false,
            };
            // Пассивные окраины копят мощные осадки.
            if s.passive {
                s.sediment = (s.sediment + 0.25).min(1.0);
            }
            if !zones.is_empty() {
                let u = grid.unit_vec(x, y);
                for (f, centre) in &zones {
                    // Край зоны неровный; сначала дешёвая отсечка по расстоянию.
                    if grid.spherical_dist_km(u, *centre) > f.radius_km * 2.0 || !contains_point(grid, f, u, seed) {
                        continue;
                    }
                    match f.kind {
                        FeatureKind::Anomaly(AnomalyKind::CrystalFields) => s.crystal = true,
                        FeatureKind::Anomaly(AnomalyKind::Blight) => s.blight = true,
                        FeatureKind::Anomaly(AnomalyKind::EternalStorm) => s.storm = true,
                        FeatureKind::Anomaly(AnomalyKind::EternalFrost) => s.frost = true,
                        FeatureKind::Anomaly(AnomalyKind::GiantForest) => s.giant = true,
                        FeatureKind::Catastrophe(CatastropheKind::Meteor) => s.meteor = true,
                        FeatureKind::Catastrophe(CatastropheKind::Eruption) => s.volc = s.volc.max(0.85),
                        _ => {}
                    }
                }
            }
            s
        })
        .collect()
}

/// Минимальная пригодность, при которой ресурс вообще возникает.
pub const MIN_SUITABILITY: f32 = 0.35;

/// Расставляет залежи всех ресурсов с ненулевым обилием.
pub fn place(inp: &Inputs, params: &ResourceParams) -> Vec<ItemDeposit> {
    let grid = inp.grid;
    let sites = sites(inp);
    let units: Vec<[f64; 3]> = (0..grid.len())
        .map(|i| {
            let (x, y) = grid.xy(i);
            grid.unit_vec(x, y)
        })
        .collect();
    let mut out = Vec::new();
    let mut cands: Vec<(usize, f32, f64)> = Vec::new();
    for (idx, (item, &pct)) in CATALOG.iter().zip(&params.abundance_pct).enumerate() {
        if pct == 0 {
            continue;
        }
        let wanted = ((u32::from(item.count) * u32::from(pct) + 50) / 100).max(1) as usize;
        // Свой шум на каждый ресурс: «провинции», где он встречается чаще.
        let noise = Noise::new(&mut Rng::sub(inp.seed, &format!("item-{}", item.slug)));
        cands.clear();
        for (cell, site) in sites.iter().enumerate() {
            let suit = (item.suit)(site);
            if suit < MIN_SUITABILITY {
                continue;
            }
            let u = units[cell];
            let province = 0.5 + 0.5 * noise.fbm(u[0] * 4.0, u[1] * 4.0, u[2] * 4.0, 3);
            let grain = 0.5 + 0.5 * noise.fbm(u[0] * 31.0, u[1] * 31.0, u[2] * 31.0, 2);
            cands.push((cell, suit, f64::from(suit) * (0.2 + 1.3 * province) + 0.5 * grain));
        }
        cands.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        // Чем больше обилие, тем ближе друг к другу залежи.
        let gap = f64::from(item.gap_km) * (100.0 / f64::from(pct.max(100))).sqrt();
        let first = out.len();
        for &(cell, suit, _) in &cands {
            if out.len() - first >= wanted {
                break;
            }
            let free = out[first..]
                .iter()
                .all(|d: &ItemDeposit| grid.spherical_dist_km(units[cell], units[d.cell]) >= gap);
            if free {
                out.push(ItemDeposit { item: idx as u16, cell, richness: suit.min(1.0) });
            }
        }
    }
    out
}
