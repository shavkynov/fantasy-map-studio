//! Следы катастроф, нарисованные прямо на местности (вместо значков).
//! Одно описание из простых фигур идёт и в растр, и в SVG.

use fms_core::features::CatastropheKind as C;
use fms_core::features::FeatureKind;
use std::f64::consts::TAU;

use crate::terrain::FeaturePin;

type P = [f64; 2];
type Col = [f64; 3];

/// Фигура следа в координатах холста.
pub(crate) enum Prim {
    Fill(Vec<P>, Col, f64),
    /// Линия: точки, цвет, толщина, непрозрачность.
    Line(Vec<P>, Col, f64, f64),
    Dot(P, f64, Col, f64),
}

/// Краски стиля.
pub(crate) struct Inks {
    pub is_color: bool,
    pub ink: Col,
    pub paper: Col,
}

pub(crate) fn catastrophe_of(slug: &str) -> Option<C> {
    C::ALL.into_iter().find(|&c| FeatureKind::Catastrophe(c).slug() == slug)
}

/// Средний радиус зоны на холсте.
pub(crate) fn radius(f: &FeaturePin) -> f64 {
    let (sum, n) = f
        .zone
        .iter()
        .flatten()
        .map(|p| (p[0] - f.x).hypot(p[1] - f.y))
        // Куски по другую сторону шва проекции не считаем.
        .filter(|&d| d < 400.0)
        .fold((0.0, 0u32), |(s, n), d| (s + d, n + 1));
    if n == 0 {
        0.0
    } else {
        sum / f64::from(n)
    }
}

struct Dice(u64);

impl Dice {
    fn new(text: &str) -> Self {
        Self(text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)))
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

fn polar(c: P, angle: f64, dist: f64) -> P {
    [c[0] + angle.cos() * dist, c[1] + angle.sin() * dist]
}

struct Scene<'a> {
    c: P,
    r: f64,
    /// Масштаб холста.
    k: f64,
    zone: Option<&'a [P]>,
    land: &'a dyn Fn(P) -> bool,
    dice: Dice,
    out: Vec<Prim>,
}

impl Scene<'_> {
    /// Неровное кольцо радиуса `r` (замкнутое).
    fn ring(&mut self, r: f64, wobble: f64) -> Vec<P> {
        let (a, b) = (self.dice.range(0.0, TAU), self.dice.range(0.0, TAU));
        (0..=48)
            .map(|i| {
                let t = f64::from(i % 48) / 48.0 * TAU;
                let w = 1.0 + wobble * (0.6 * (3.0 * t + a).sin() + 0.4 * (7.0 * t + b).sin());
                polar(self.c, t, r * w)
            })
            .collect()
    }

    fn inside(&self, p: P) -> bool {
        match self.zone {
            Some(z) => {
                let mut inside = false;
                for (a, b) in z.iter().zip(z.iter().cycle().skip(1)) {
                    if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                        inside = !inside;
                    }
                }
                inside
            }
            None => (p[0] - self.c[0]).hypot(p[1] - self.c[1]) < self.r,
        }
    }

    /// Точки неровной сетки с шагом `step` внутри зоны.
    fn scatter(&mut self, step: f64) -> Vec<P> {
        let reach = self.r * 1.25;
        let n = (reach / step).ceil() as i32;
        let mut pts = Vec::new();
        for j in -n..=n {
            for i in -n..=n {
                let shift = if j & 1 == 0 { 0.0 } else { 0.5 };
                let p = [
                    self.c[0] + (f64::from(i) + shift + self.dice.range(-0.3, 0.3)) * step,
                    self.c[1] + (f64::from(j) + self.dice.range(-0.3, 0.3)) * step * 0.87,
                ];
                if self.inside(p) {
                    pts.push(p);
                }
            }
        }
        pts
    }

    /// Пятно по форме зоны, только над сушей, с мягким краем.
    fn wash(&mut self, col: Col, alpha: f64) {
        for (scale, part) in [(1.0, 0.45), (0.9, 0.35), (0.76, 0.3)] {
            self.wash_layer(col, alpha * part * 1.1, scale);
        }
    }

    /// Один слой пятна: зона, сжатая к центру в `scale` раз, заливается тонкими полосами.
    fn wash_layer(&mut self, col: Col, alpha: f64, scale: f64) {
        let step = (0.6 * self.k).max(0.5);
        let reach = self.r * 1.5 * scale;
        let mut y = self.c[1] - reach;
        while y < self.c[1] + reach {
            let mid = y + step * 0.5;
            let mut x = self.c[0] - reach;
            let mut start = None;
            while x < self.c[0] + reach + step {
                let p = [x, mid];
                let unscaled = [self.c[0] + (x - self.c[0]) / scale, self.c[1] + (mid - self.c[1]) / scale];
                let ok = x < self.c[0] + reach && self.inside(unscaled) && (self.land)(p);
                match (ok, start) {
                    (true, None) => start = Some(x),
                    (false, Some(x0)) => {
                        self.out.push(Prim::Fill(vec![[x0, y], [x, y], [x, y + step], [x0, y + step]], col, alpha));
                        start = None;
                    }
                    _ => {}
                }
                x += step;
            }
            y += step;
        }
    }

    fn line(&mut self, pts: Vec<P>, col: Col, width: f64, alpha: f64) {
        let width = width * self.k;
        self.out.push(Prim::Line(pts, col, width, alpha));
    }

    /// Линия только там, где её концы на суше.
    fn land_line(&mut self, a: P, b: P, col: Col, width: f64, alpha: f64) {
        if (self.land)(a) && (self.land)(b) {
            self.line(vec![a, b], col, width, alpha);
        }
    }

    fn meteor(&mut self, inks: &Inks) {
        let r = self.r;
        let tint = |colour: Col| if inks.is_color { colour } else { inks.ink };
        let soil = tint([124.0, 96.0, 70.0]);
        let ink = inks.ink;
        self.wash(soil, if inks.is_color { 0.26 } else { 0.10 });
        // Лучи выброшенной породы.
        for i in 0..15 {
            let a = (f64::from(i) + self.dice.range(-0.3, 0.3)) / 15.0 * TAU;
            let far = r * self.dice.range(1.0, 1.5);
            let ray = vec![polar(self.c, a - 0.07, r * 0.76), polar(self.c, a, far), polar(self.c, a + 0.07, r * 0.76)];
            if (self.land)(ray[1]) {
                self.out.push(Prim::Fill(ray, soil, 0.30));
            }
        }
        let bowl = self.ring(r * 0.66, 0.05);
        self.out.push(Prim::Fill(bowl, soil, 0.45));
        // Свет с северо-запада: внутренняя стенка там в тени, напротив — освещена.
        for (from, to, col, alpha) in [(2.7, 5.2, ink, 0.50), (-0.35, 1.9, inks.paper, 0.60)] {
            let mut crescent: Vec<P> = (0..=16).map(|i| polar(self.c, from + (to - from) * f64::from(i) / 16.0, r * 0.63)).collect();
            crescent.extend((0..=16).rev().map(|i| {
                let t = f64::from(i) / 16.0;
                polar(self.c, from + (to - from) * t, r * (0.63 - 0.27 * (t * std::f64::consts::PI).sin()))
            }));
            self.out.push(Prim::Fill(crescent, col, alpha));
        }
        let rim = self.ring(r * 0.68, 0.05);
        self.line(rim, ink, 1.5, 0.95);
        for i in 0..52 {
            let a = (f64::from(i) + self.dice.range(-0.2, 0.2)) / 52.0 * TAU;
            let out = r * self.dice.range(0.77, 0.92);
            let (p, q) = (polar(self.c, a, r * 0.71), polar(self.c, a, out));
            self.land_line(p, q, ink, 0.7, 0.65);
            if (2.6..5.3).contains(&a) {
                let (p, q) = (polar(self.c, a, r * 0.65), polar(self.c, a, r * self.dice.range(0.46, 0.56)));
                self.line(vec![p, q], ink, 0.7, 0.75);
            }
        }
        // Дно: обломки и невысокая центральная горка.
        let floor = self.ring(r * 0.34, 0.12);
        self.out.push(Prim::Fill(floor, soil, 0.40));
        for _ in 0..50 {
            let p = polar(self.c, self.dice.range(0.0, TAU), r * self.dice.range(0.05, 0.52));
            let size = self.dice.range(0.18, 0.5) * self.k;
            self.out.push(Prim::Dot(p, size, ink, 0.6));
        }
        let peak = [polar(self.c, 3.14, r * 0.09), polar(self.c, 4.7, r * 0.09), polar(self.c, 0.0, r * 0.09)];
        self.out.push(Prim::Fill(vec![peak[1], peak[2], self.c], ink, 0.55));
        self.line(peak.to_vec(), ink, 0.6, 0.85);
        for _ in 0..80 {
            let p = polar(self.c, self.dice.range(0.0, TAU), r * self.dice.range(0.85, 1.4));
            if (self.land)(p) {
                let size = self.dice.range(0.2, 0.55) * self.k;
                self.out.push(Prim::Dot(p, size, ink, 0.6));
            }
        }
    }

    fn eruption(&mut self, inks: &Inks) {
        let r = self.r;
        let ink = inks.ink;
        let ash = if inks.is_color { [92.0, 84.0, 80.0] } else { ink };
        let lava = if inks.is_color { [204.0, 68.0, 24.0] } else { ink };
        self.wash(ash, if inks.is_color { 0.34 } else { 0.14 });
        for _ in 0..320 {
            let p = polar(self.c, self.dice.range(0.0, TAU), r * self.dice.range(0.45, 1.25));
            if (self.land)(p) {
                let size = self.dice.range(0.12, 0.4) * self.k;
                self.out.push(Prim::Dot(p, size, ash, 0.55));
            }
        }
        // Склоны конуса: штрихи от кратера, на юго-востоке гуще.
        for i in 0..64 {
            let a = (f64::from(i) + self.dice.range(-0.25, 0.25)) / 64.0 * TAU;
            let shade = 0.5 + 0.5 * (a - 0.8).cos();
            let p = polar(self.c, a, r * 0.2);
            let q = polar(self.c, a, r * self.dice.range(0.38, 0.6));
            self.land_line(p, q, ink, 0.55 + 0.5 * shade, 0.35 + 0.5 * shade);
        }
        for i in 0..7 {
            let a = (f64::from(i) + self.dice.range(-0.4, 0.4)) / 7.0 * TAU;
            let len = self.dice.range(0.5, 1.1);
            if let Some((mid, heading)) = self.flow(inks, lava, a, 0.14, len, 0.032) {
                // Боковой рукав.
                if self.dice.next() < 0.7 {
                    let turn = if self.dice.next() < 0.5 { -0.4 } else { 0.4 };
                    let end = mid + self.dice.range(0.18, 0.35);
                    self.flow(inks, lava, heading + turn / (mid * 3.0).max(1.0), mid, end, 0.018);
                }
            }
        }
        let crater = self.ring(r * 0.18, 0.08);
        self.out.push(Prim::Fill(crater.clone(), ink, 0.85));
        self.line(crater, ink, 1.3, 1.0);
        let heart = self.ring(r * 0.09, 0.2);
        self.out.push(Prim::Fill(heart, if inks.is_color { [236.0, 130.0, 30.0] } else { inks.paper }, 0.9));
        // Дымный шлейф, сносимый на северо-восток.
        let smoke = if inks.is_color { [112.0, 106.0, 104.0] } else { ink };
        for i in 0..26 {
            let t = f64::from(i) / 25.0;
            let p = [
                self.c[0] + r * (0.04 + 0.85 * t + self.dice.range(-0.12, 0.12) * t),
                self.c[1] - r * (0.12 + 0.8 * t * t.sqrt() + self.dice.range(-0.1, 0.1) * t),
            ];
            let size = r * (0.045 + 0.1 * t) * self.dice.range(0.7, 1.2);
            self.out.push(Prim::Dot(p, size, smoke, 0.30 * (1.0 - 0.7 * t)));
        }
    }

    /// Извилистый поток лавы от `from` до `to` (в долях радиуса); возвращает середину и курс там.
    fn flow(&mut self, inks: &Inks, lava: Col, mut a: f64, from: f64, to: f64, width: f64) -> Option<(f64, f64)> {
        const STEPS: usize = 16;
        let r = self.r;
        let (mut left, mut right, mut core) = (Vec::new(), Vec::new(), Vec::new());
        let mut bend = 0.0;
        let mut mid = None;
        for step in 0..=STEPS {
            let t = step as f64 / STEPS as f64;
            bend = bend * 0.55 + self.dice.range(-0.13, 0.13);
            a += bend * 0.7;
            let d = r * (from + (to - from) * t);
            let p = polar(self.c, a, d);
            if !(self.land)(p) {
                break;
            }
            let half = r * width * (1.0 - 0.8 * t) * self.dice.range(0.7, 1.35);
            left.push(polar(self.c, a - half / d, d));
            right.push(polar(self.c, a + half / d, d));
            core.push(p);
            if step == STEPS / 2 {
                mid = Some((d / r, a));
            }
        }
        if left.len() < 2 {
            return None;
        }
        left.extend(right.into_iter().rev());
        self.out.push(Prim::Fill(left.clone(), lava, if inks.is_color { 0.95 } else { 0.75 }));
        self.line(left, inks.ink, 0.35, 0.75);
        core.truncate(core.len() * 3 / 5 + 1);
        self.line(core, if inks.is_color { [250.0, 170.0, 50.0] } else { inks.paper }, 0.55, 0.9);
        mid
    }

    /// Растрескавшаяся земля: соты со сдвинутыми вершинами.
    fn drought(&mut self, inks: &Inks) {
        let ink = if inks.is_color { [116.0, 72.0, 36.0] } else { inks.ink };
        self.wash(if inks.is_color { [214.0, 160.0, 86.0] } else { inks.ink }, if inks.is_color { 0.48 } else { 0.08 });
        let side = (self.r / 16.0).clamp(1.3 * self.k, 2.2 * self.k);
        // Общие вершины соседних сот сдвигаются одинаково.
        let jitter = |p: P| {
            let mut d = Dice::new(&format!("{:.0}:{:.0}", p[0] * 4.0 / side, p[1] * 4.0 / side));
            [p[0] + d.range(-0.34, 0.34) * side, p[1] + d.range(-0.34, 0.34) * side]
        };
        let (dx, dy) = (side * 3f64.sqrt(), side * 1.5);
        let (nx, ny) = ((self.r * 1.4 / dx).ceil() as i32, (self.r * 1.4 / dy).ceil() as i32);
        for j in -ny..=ny {
            for i in -nx..=nx {
                let shift = if j & 1 == 0 { 0.0 } else { 0.5 };
                let o = [self.c[0] + (f64::from(i) + shift) * dx, self.c[1] + f64::from(j) * dy];
                let corner = |n: i32| {
                    let a = (f64::from(n) * 60.0 - 90.0).to_radians();
                    jitter([o[0] + a.cos() * side, o[1] + a.sin() * side])
                };
                // Трёх сторон на соту достаточно: остальные нарисуют соседи.
                for n in 0..3 {
                    let (p, q) = (corner(n), corner(n + 1));
                    let mid = [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5];
                    if !self.inside(mid) || self.dice.next() < 0.1 {
                        continue;
                    }
                    let near = 1.0 - ((mid[0] - self.c[0]).hypot(mid[1] - self.c[1]) / self.r).min(1.0);
                    self.land_line(p, q, ink, 0.22 + 0.4 * near, 0.45 + 0.45 * near);
                }
            }
        }
    }

    /// Горелый лес: пятна пепла, обугленные стволы, дымки.
    fn wildfire(&mut self, inks: &Inks) {
        let ink = inks.ink;
        let char_col = if inks.is_color { [48.0, 36.0, 30.0] } else { ink };
        self.wash(char_col, if inks.is_color { 0.46 } else { 0.16 });
        for p in self.scatter(self.r * 0.42) {
            let size = self.r * self.dice.range(0.12, 0.24);
            if (self.land)(p) {
                let keep = self.c;
                self.c = p;
                let blot = self.ring(size, 0.35);
                self.c = keep;
                self.out.push(Prim::Fill(blot, char_col, if inks.is_color { 0.30 } else { 0.13 }));
            }
        }
        // Мелкие знаки: вблизи они растут вместе с картой.
        let k = self.k * 0.55;
        for p in self.scatter(5.4 * k) {
            if !(self.land)(p) || self.dice.next() < 0.2 {
                continue;
            }
            let h = self.dice.range(2.6, 4.6) * k;
            let lean = self.dice.range(-0.7, 0.7) * k;
            let top = [p[0] + lean, p[1] - h];
            self.line(vec![p, top], char_col, 0.9, 0.95);
            let fork = [p[0] + lean * 0.55, p[1] - h * 0.55];
            let side = if self.dice.next() < 0.5 { -1.0 } else { 1.0 };
            self.line(vec![fork, [fork[0] + side * 1.3 * k, fork[1] - 1.0 * k]], char_col, 0.65, 0.9);
            self.line(vec![[p[0] - 1.2 * k, p[1]], [p[0] + 1.2 * k, p[1]]], char_col, 0.5, 0.6);
            if inks.is_color && self.dice.next() < 0.16 {
                self.out.push(Prim::Dot([p[0] + 1.8 * k, p[1] - 0.3 * k], 0.4 * k, [232.0, 108.0, 28.0], 0.95));
            }
        }
        for _ in 0..5 {
            let p = polar(self.c, self.dice.range(0.0, TAU), self.r * self.dice.range(0.1, 0.65));
            if (self.land)(p) {
                let wisp = (0..=14)
                    .map(|i| {
                        let t = f64::from(i) / 14.0;
                        [p[0] + (t * 9.0).sin() * 1.8 * k + t * 4.0 * k, p[1] - t * 13.0 * k]
                    })
                    .collect();
                self.line(wisp, ink, 0.7, 0.45);
            }
        }
    }

    /// Мор: брошенные дома без крыш, могильные кресты, мёртвые деревья.
    fn plague(&mut self, inks: &Inks) {
        let ink = inks.ink;
        self.wash(if inks.is_color { [126.0, 112.0, 82.0] } else { ink }, if inks.is_color { 0.46 } else { 0.10 });
        let k = self.k * 0.55;
        for p in self.scatter(8.5 * k) {
            if !(self.land)(p) {
                continue;
            }
            let [x, y] = p;
            let at = |dx: f64, dy: f64| [x + dx * k, y + dy * k];
            let roll = self.dice.next();
            if roll < 0.28 {
                // Дом с провалившейся крышей.
                self.out.push(Prim::Fill(vec![at(-2.2, 0.0), at(-2.2, -2.4), at(2.2, -2.4), at(2.2, 0.0)], inks.paper, 0.75));
                self.line(vec![at(-2.2, -2.9), at(-2.2, 0.0), at(2.2, 0.0), at(2.2, -1.8)], ink, 0.75, 0.9);
                self.line(vec![at(-2.7, -2.3), at(-0.6, -4.4), at(0.2, -3.0), at(0.9, -3.6)], ink, 0.7, 0.9);
                self.line(vec![at(-0.5, 0.0), at(-0.5, -1.4), at(0.5, -1.4), at(0.5, 0.0)], ink, 0.5, 0.8);
            } else if roll < 0.58 {
                self.line(vec![at(0.0, 0.0), at(0.0, -3.2)], ink, 0.8, 0.85);
                self.line(vec![at(-1.1, -2.2), at(1.1, -2.2)], ink, 0.8, 0.85);
                self.line(vec![at(-1.3, 0.2), at(1.3, 0.2)], ink, 0.5, 0.55);
            } else if roll < 0.70 {
                self.line(vec![at(0.0, 0.0), at(0.2, -3.8)], ink, 0.75, 0.8);
                self.line(vec![at(-1.5, -3.2), at(0.1, -2.0), at(1.4, -3.5)], ink, 0.55, 0.8);
            }
        }
    }

    /// Затопленный край: волны над бывшей сушей, торчащие крыши и стволы, топь по берегам.
    fn sinking(&mut self, inks: &Inks) {
        let ink = inks.ink;
        let water = if inks.is_color { [34.0, 82.0, 126.0] } else { ink };
        let k = self.k * 0.55;
        for p in self.scatter(7.0 * k) {
            let [x, y] = p;
            let at = |dx: f64, dy: f64| [x + dx * k, y + dy * k];
            let roll = self.dice.next();
            if (self.land)(p) {
                if roll < 0.55 {
                    self.line(vec![at(-2.2, 0.0), at(2.2, 0.0)], water, 0.7, 0.7);
                    self.line(vec![at(-0.8, 0.0), at(-1.0, -1.7)], water, 0.55, 0.7);
                    self.line(vec![at(0.6, 0.0), at(0.9, -1.9)], water, 0.55, 0.7);
                }
                continue;
            }
            if roll < 0.14 {
                // Дом, ушедший в воду по окна: кренится крыша.
                self.out.push(Prim::Fill(vec![at(-2.0, 0.0), at(-1.8, -1.5), at(0.2, -3.3), at(2.1, -1.1), at(2.0, 0.0)], inks.paper, 0.9));
                self.line(vec![at(-2.0, 0.0), at(-1.8, -1.5), at(0.2, -3.3), at(2.1, -1.1), at(2.0, 0.0)], ink, 0.6, 0.95);
                self.line(vec![at(-2.4, -1.1), at(0.2, -3.5), at(2.7, -0.7)], ink, 0.9, 0.95);
                self.line(vec![at(-0.4, 0.0), at(-0.4, -0.9), at(0.5, -0.9), at(0.5, 0.0)], ink, 0.5, 0.9);
                self.line(vec![at(-3.4, 0.4), at(3.4, 0.4)], water, 0.7, 0.9);
            } else if roll < 0.22 {
                // Обломок башни.
                self.line(vec![at(-1.0, 0.0), at(-1.0, -3.8), at(-0.2, -3.0), at(0.4, -4.1), at(1.2, -3.3), at(1.2, 0.0)], ink, 0.75, 0.95);
                self.line(vec![at(-2.6, 0.4), at(2.8, 0.4)], water, 0.7, 0.9);
            } else if roll < 0.30 {
                self.line(vec![at(0.0, 0.0), at(0.3, -3.2)], ink, 0.7, 0.85);
                self.line(vec![at(-1.1, -2.7), at(0.2, -1.7), at(1.2, -2.9)], ink, 0.5, 0.85);
                self.line(vec![at(-1.8, 0.4), at(1.8, 0.4)], water, 0.6, 0.85);
            } else if roll < 0.80 {
                let wave = (0..=8)
                    .map(|i| {
                        let t = f64::from(i) / 8.0;
                        at(-2.6 + 5.2 * t, -(t * TAU).sin() * 0.7)
                    })
                    .collect();
                self.line(wave, water, 0.6, 0.65);
            }
        }
    }
}

/// Строит след катастрофы `f`; `land` отвечает, суша ли под точкой холста.
pub(crate) fn build(f: &FeaturePin, k: f64, inks: &Inks, land: &dyn Fn(P) -> bool) -> Vec<Prim> {
    let Some(kind) = catastrophe_of(f.kind) else {
        return Vec::new();
    };
    let r = radius(f);
    if r <= 0.0 {
        return Vec::new();
    }
    // Контур, разорванный швом проекции, заменяется кругом.
    let zone = match f.zone.as_slice() {
        [whole] => Some(whole.as_slice()),
        _ => None,
    };
    let mut scene = Scene { c: [f.x, f.y], r, k, zone, land, dice: Dice::new(&f.name), out: Vec::new() };
    match kind {
        C::Meteor => scene.meteor(inks),
        C::Eruption => scene.eruption(inks),
        C::Drought => scene.drought(inks),
        C::Wildfire => scene.wildfire(inks),
        C::Plague => scene.plague(inks),
        C::Sinking => scene.sinking(inks),
    }
    scene.out
}

/// Дописывает фигуры в SVG; соседние с одинаковым пером объединяются в один путь.
pub(crate) fn to_svg(svg: &mut String, prims: &[Prim]) {
    use std::fmt::Write as _;
    let rgb = |c: Col| format!("#{:02x}{:02x}{:02x}", c[0] as u8, c[1] as u8, c[2] as u8);
    let path = |d: &mut String, pts: &[P], closed: bool| {
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(d, "{}{:.2},{:.2}", if i == 0 { "M" } else { "L" }, p[0], p[1]);
        }
        if closed {
            d.push('Z');
        }
    };
    let mut pen = String::new();
    let mut d = String::new();
    let flush = |svg: &mut String, pen: &str, d: &mut String| {
        if !d.is_empty() {
            let _ = writeln!(svg, r#"    <path d="{d}" {pen}/>"#);
            d.clear();
        }
    };
    for prim in prims {
        let next = match prim {
            Prim::Fill(_, c, a) => format!(r#"fill="{}" fill-opacity="{a:.2}""#, rgb(*c)),
            Prim::Line(_, c, w, a) => {
                format!(r#"fill="none" stroke="{}" stroke-width="{w:.2}" stroke-opacity="{a:.2}""#, rgb(*c))
            }
            Prim::Dot(p, r, c, a) => {
                flush(svg, &pen, &mut d);
                pen.clear();
                let _ = writeln!(
                    svg,
                    r#"    <circle cx="{:.1}" cy="{:.1}" r="{r:.2}" fill="{}" fill-opacity="{a:.2}"/>"#,
                    p[0],
                    p[1],
                    rgb(*c)
                );
                continue;
            }
        };
        if next != pen {
            flush(svg, &pen, &mut d);
            pen = next;
        }
        match prim {
            Prim::Fill(pts, ..) => path(&mut d, pts, true),
            Prim::Line(pts, ..) => path(&mut d, pts, false),
            Prim::Dot(..) => {}
        }
    }
    flush(svg, &pen, &mut d);
}
