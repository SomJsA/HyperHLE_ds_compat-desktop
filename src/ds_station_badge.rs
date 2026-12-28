//! Vector badges for the desktop trading station. Coordinates are in the same
//! 480 × 320 design space as the controls. Nothing here participates in hit testing.
//! A 4 × 4 sample grid gives the miniature symbols a clean edge at low resolution.
use std::sync::OnceLock;

type Ink = [u8; 4];
type Point = (f32, f32);
const K: usize = 4;
const NIGHT: Ink = [5, 21, 34, 255];
const RIM: Ink = [87, 158, 188, 255];
const WHITE: Ink = [213, 251, 255, 255];
const CYAN: Ink = [100, 239, 255, 255];

const BLUE: Ink = [43, 103, 135, 255];
const LIT: Ink = [151, 210, 229, 255];

#[derive(Clone, Copy)]
pub(super) enum Badge {
    Modules([bool; 3]),
    Armor(u8),
}

#[derive(Clone)]
pub(super) struct Stamp {
    w: usize,
    pixels: Vec<Ink>,
}

impl Stamp {
    fn blank(width: usize, height: usize) -> Self {
        Self {
            w: K * width,
            pixels: vec![[0; 4]; K * K * width * height],
        }
    }

    // Small convex plates. The centre of the horizontal axis is x=0.
    fn plate(&mut self, ink: Ink, points: &[Point]) {
        let ymin = points.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let ymax = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let w = self.w;
        let k = K as f32;
        let begin = (ymin * k).round() as usize;
        let end = ((ymax * k).round() as usize).min(self.pixels.len() / w);
        for i in begin..end {
            let y = (i as f32 + 0.5) / k;
            let mut l = f32::MAX;
            let mut r = f32::MIN;
            let mut prev = points[points.len() - 1];
            for &next in points {
                if (prev.1 > y) != (next.1 > y) {
                    let x = prev.0 + (next.0 - prev.0) * (y - prev.1) / (next.1 - prev.1);
                    l = l.min(x);
                    r = r.max(x);
                }
                prev = next;
            }
            if r > l {
                let ix = |x: f32| ((x * k + w as f32 * 0.5).round() as usize).min(w);
                self.pixels[i * w + ix(l)..i * w + ix(r)].fill(ink);
            }
        }
    }

    fn rect(&mut self, c: Ink, x: f32, y: f32, w: f32, h: f32) {
        self.plate(c, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]);
    }

    fn wire(&mut self, c: Ink, a: Point, b: Point, width: f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let scale = width * 0.5 / (dx * dx + dy * dy).sqrt().max(0.01);
        let (x, y) = (-dy * scale, dx * scale);
        self.plate(
            c,
            &[
                (a.0 + x, a.1 + y),
                (b.0 + x, b.1 + y),
                (b.0 - x, b.1 - y),
                (a.0 - x, a.1 - y),
            ],
        );
    }

    // The game stretches the original station non-uniformly on wide displays.
    // The glyphs remain in station space so the frame and the active area agree.
    pub(super) fn pixel(&self, x: f32, y: f32, base: Ink, sampling: usize) -> Ink {
        let mut sum = [0u32; 4];
        let w = self.w;
        let h = self.pixels.len() / w;
        let k = K as f32;
        let ox = x * k + w as f32 * 0.5;
        let oy = y * k;
        let half = (sampling - 1) as f32 * 0.5;
        for j in 0..sampling {
            let row = (((oy + j as f32 - half) as usize).min(h - 1)) * w;
            for i in 0..sampling {
                let p = self.pixels[row + ((ox + i as f32 - half) as usize).min(w - 1)];
                let sample = if p[3] == 0 { base } else { p };
                for n in 0..4 {
                    sum[n] += sample[n] as u32;
                }
            }
        }
        let count = (sampling * sampling) as u32;
        sum.map(|v| ((v + count / 2) / count) as u8)
    }

    fn plate_glass(&mut self) {
        for (i, p) in self.pixels.iter_mut().enumerate() {
            let x = (i % self.w) as f32 / K as f32 - 46.;
            let y = (i / self.w) as f32 / K as f32;
            let falloff = (1.0 - x * x / 1800. - (y - 23.) * (y - 23.) / 1050.).max(0.);
            let l = (falloff * falloff * 30.) as u8;
            let line = if (y as u32) % 3 == 0 { 3 } else { 0 };
            *p = [11 + l / 3, 32 + l + line, 50 + l + line, 255];
        }
        // Side sights, a broken reticle and two fine rules frame the signature.
        for side in [-1., 1.] {
            for row in 0..=8 {
                let len = if row == 4 {
                    4.
                } else if row % 2 == 0 {
                    2.
                } else {
                    1.
                };
                let y = 8. + row as f32 * 3.75;
                self.wire(
                    if row == 4 { RIM } else { BLUE },
                    (side * 39., y),
                    (side * (39. - len), y),
                    0.7,
                );
            }
            self.wire(BLUE, (side * 39., 53.5), (side * 24., 53.5), 0.75);
            self.wire(LIT, (side * 27., 53.5), (side * 24., 53.5), 1.25);
            for (x, y, dx) in [(37., 5., -5.), (37., 42., -5.)] {
                self.wire(RIM, (side * x, y), (side * (x + dx), y), 0.75);
            }
        }
    }

    // Scan a closed contour, including vents and stepped edges.
    fn shape(&mut self, c: Ink, p: &[Point]) {
        let k = K as f32;
        let rows = self.pixels.len() / self.w;
        let lo = p.iter().map(|a| a.1).fold(f32::MAX, f32::min);
        let hi = p.iter().map(|a| a.1).fold(f32::MIN, f32::max);
        let mut cuts = Vec::with_capacity(8);
        for row in (lo * k).floor() as usize..((hi * k).ceil() as usize).min(rows) {
            let y = (row as f32 + 0.5) / k;
            let mut a = p[p.len() - 1];
            cuts.clear();
            for &b in p {
                if (a.1 > y) != (b.1 > y) {
                    let x = a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1);
                    cuts.push(((x * k + self.w as f32 * 0.5).round() as usize).min(self.w));
                }
                a = b;
            }
            cuts.sort_unstable();
            for pair in cuts.chunks_exact(2) {
                let off = row * self.w;
                self.pixels[off + pair[0]..off + pair[1]].fill(c);
            }
        }
    }

    fn mirror(&mut self, c: Ink, pts: &[Point]) {
        self.shape(c, pts);
        let p: Vec<_> = pts.iter().map(|&(x, y)| (-x, y)).collect();
        self.shape(c, &p);
    }

    // Soft light is calculated on the stamp, independently of the display scale.
    fn spill(&mut self) {
        let w = self.w;
        let h = self.pixels.len() / w;
        // Count lit subpixels with integers. A floating running sum can leave a
        // small negative tail on dark rows and dim the signature by one level.
        let luminance: Vec<u16> = self
            .pixels
            .iter()
            .map(|p| u16::from(p[1] >= 225 && p[2] >= 240))
            .collect();
        let mut mask = vec![0.0; w * h];
        let mut tmp = vec![0u16; w * h];
        for (radius, gain) in [(K * 4, 0.65), (K, 0.85)] {
            let area = (2 * radius + 1).pow(2) as f32;
            for y in 0..h {
                let off = y * w;
                let mut sum: u16 = luminance[off..off + radius].iter().sum();
                for x in 0..w {
                    if x + radius < w {
                        sum += luminance[off + x + radius];
                    }
                    if x > radius {
                        sum -= luminance[off + x - radius - 1];
                    }
                    tmp[off + x] = sum;
                }
            }
            for x in 0..w {
                let mut sum: u16 = (0..radius).map(|y| tmp[y * w + x]).sum();
                for y in 0..h {
                    if y + radius < h {
                        sum += tmp[(y + radius) * w + x];
                    }
                    if y > radius {
                        sum -= tmp[(y - radius - 1) * w + x];
                    }
                    mask[y * w + x] += sum as f32 * gain / area;
                }
            }
        }
        for (i, p) in self.pixels.iter_mut().enumerate() {
            if p[1] >= 225 || mask[i] == 0.0 {
                continue;
            }
            for (a, b) in p[..3].iter_mut().zip([26.0, 189.0, 222.0]) {
                *a = (*a as f32 + mask[i] * b).min(255.0) as u8;
            }
        }
    }

    fn lamps(&mut self, on: [bool; 3]) {
        for s in [-1., 1.] {
            for (i, b) in on.iter().enumerate() {
                let y = 17. + i as f32 * 6.;
                self.rect(NIGHT, 30. * s - 3.1, y - 2.25, 6.2, 4.5);
                self.rect(
                    if *b { CYAN } else { BLUE },
                    30. * s - 2.2,
                    y - 1.45,
                    4.4,
                    2.9,
                );
            }
        }
    }

    fn levels(&mut self, tier: u8) {
        for n in 0..4 {
            let y = 40.5 - n as f32 * 4.75;
            let lit = n < tier;
            self.rect(if lit { CYAN } else { BLUE }, -1.9, y - 1.22, 3.8, 2.44);
        }
    }

    fn visor(&mut self) {
        // A cut-away visor framed by dark, stepped side locks.
        const BLACK: Ink = [2, 11, 19, 255];
        const SLATE: Ink = [27, 61, 83, 255];
        const SILVER: Ink = [135, 192, 210, 255];
        self.mirror(
            BLACK,
            &[
                (-0.4, 2.2),
                (9., 2.7),
                (13.5, 4.7),
                (17.5, 9.4),
                (18.4, 12.2),
                (21.2, 13.4),
                (21.2, 24.),
                (19.6, 26.),
                (16.3, 27.5),
                (14.7, 36.5),
                (10.5, 40.5),
                (5.4, 44.),
                (-0.4, 44.),
            ],
        );
        self.mirror(
            RIM,
            &[
                (1., 2.4),
                (8., 2.5),
                (13., 4.5),
                (17.6, 9.5),
                (18.1, 12.3),
                (16.8, 11.8),
                (12.4, 6.4),
                (7.5, 4.1),
                (2., 4.5),
            ],
        );
        self.mirror(
            SLATE,
            &[
                (2.2, 5.1),
                (7.3, 4.7),
                (11.3, 6.5),
                (14.9, 10.9),
                (10.3, 10.),
                (6.8, 11.7),
                (3.1, 14.3),
            ],
        );
        self.mirror(BLUE, &[(1., 5.), (2., 12.9), (0.25, 15.5), (0.25, 4.5)]);
        self.mirror(
            BLUE,
            &[
                (18., 13.5),
                (20.6, 15.),
                (20.3, 22.),
                (17.5, 25.4),
                (16.4, 22.6),
            ],
        );
        self.mirror(
            SILVER,
            &[(19., 14.3), (20.6, 14.8), (20.3, 20.1), (19.6, 20.7)],
        );
        self.mirror(
            SLATE,
            &[
                (3.3, 23.3),
                (15.7, 18.7),
                (14., 33.8),
                (11.2, 34.7),
                (9.8, 38.8),
                (6.6, 40.2),
                (3.5, 38.8),
            ],
        );
        self.mirror(
            RIM,
            &[
                (15.2, 26.2),
                (13.5, 33.2),
                (10.4, 35.1),
                (9.8, 38.5),
                (5.7, 40.5),
                (4.7, 39.4),
                (8.5, 36.7),
                (8.9, 33.7),
                (12., 32.),
            ],
        );
        self.mirror(
            CYAN,
            &[
                (-0.2, 17.7),
                (9., 14.),
                (11.1, 11.4),
                (15.7, 12.1),
                (15.3, 15.7),
                (12.3, 16.3),
                (9.9, 17.9),
                (-0.2, 21.7),
            ],
        );
        self.mirror(
            WHITE,
            &[
                (-0.2, 18.),
                (9.7, 14.6),
                (11.4, 12.4),
                (15.6, 12.4),
                (14.6, 14.6),
                (11.8, 15.5),
                (10.3, 16.9),
                (-0.2, 20.1),
            ],
        );
        self.mirror(CYAN, &[(3.1, 23.), (14., 18.6), (13.7, 21.7), (3.1, 26.1)]);
        self.mirror(
            WHITE,
            &[(3.1, 23.4), (13.5, 19.1), (12.7, 20.5), (3.1, 24.6)],
        );
        self.mirror(
            CYAN,
            &[
                (3.3, 29.2),
                (12.5, 25.),
                (11.7, 27.8),
                (4.8, 30.9),
                (3.3, 30.8),
            ],
        );
        self.mirror(BLACK, &[(4., 33.), (10.8, 30.4), (9.4, 32.6), (4., 35.)]);
        self.mirror(SILVER, &[(3., 41.), (7.1, 41.5), (4.6, 43.1), (1.7, 43.2)]);
    }

    fn core(&mut self) {
        // An open-cut industrial iris, three jaws surrounding a floating power cell.
        for i in 0..3 {
            let angle = std::f32::consts::TAU * i as f32 / 3.;
            let (s, c) = angle.sin_cos();
            let mut blade = |col: Ink, pts: &[Point]| {
                let p: Vec<_> = pts
                    .iter()
                    .map(|&(x, y)| (c * x - s * y, s * x + c * y + 23.))
                    .collect();
                self.shape(col, &p);
            };
            blade(
                NIGHT,
                &[
                    (-20., -5.),
                    (-17., -14.),
                    (-8., -21.),
                    (6., -21.),
                    (14., -15.),
                    (11., -7.),
                    (3., -3.),
                    (-6., -7.),
                    (-10., -5.),
                ],
            );
            blade(
                RIM,
                &[
                    (-20., -5.),
                    (-16.2, -13.7),
                    (-7.5, -20.),
                    (6., -20.),
                    (12., -15.),
                    (5., -16.6),
                    (-5., -16.6),
                    (-12., -11.8),
                    (-15., -7.),
                ],
            );
            blade(
                LIT,
                &[
                    (-16.2, -13.7),
                    (-7.5, -20.),
                    (6., -20.),
                    (7.6, -18.4),
                    (-7.2, -18.4),
                ],
            );
            blade(
                BLUE,
                &[
                    (-14., -7.),
                    (-8., -14.7),
                    (4., -14.7),
                    (11.5, -14.),
                    (10., -11.),
                    (-6., -11.),
                ],
            );
            blade(
                CYAN,
                &[
                    (-10.5, -6.7),
                    (-5., -10.),
                    (6., -10.),
                    (8.1, -8.8),
                    (5., -6.8),
                    (-5., -6.8),
                ],
            );
            blade(
                WHITE,
                &[
                    (-6., -8.4),
                    (-4., -9.7),
                    (5.4, -9.7),
                    (6.9, -9.),
                    (4., -8.4),
                ],
            );
        }
        self.shape(
            WHITE,
            &[
                (-4.8, 21.),
                (0., 17.6),
                (4.8, 21.),
                (4.2, 25.8),
                (0., 28.),
                (-4.2, 25.8),
            ],
        );
        self.shape(BLUE, &[(-2., 21.3), (2., 21.3), (0., 25.)]);
    }

    pub(super) fn preview(badge: Badge) -> Self {
        // Cache just two immutable backgrounds. Indicators belong to the current
        // page, not to the cached texture or the last profile that opened it.
        static CORE: OnceLock<Stamp> = OnceLock::new();
        static VISOR: OnceLock<Stamp> = OnceLock::new();
        let base = match badge {
            Badge::Modules(_) => &CORE,
            Badge::Armor(_) => &VISOR,
        };
        let mut art = base
            .get_or_init(|| {
                let mut plate = Self::blank(92, 64);
                plate.plate_glass();
                match badge {
                    Badge::Modules(_) => plate.core(),
                    Badge::Armor(_) => plate.visor(),
                }
                plate.spill();
                plate
            })
            .clone();
        match badge {
            Badge::Modules(flags) => art.lamps(flags),
            Badge::Armor(tier) => art.levels(tier),
        }
        art
    }

    fn symbol(id: Glyph, lit: bool) -> Self {
        let mut a = Self::blank(26, 26);
        let (hi, mid) = if lit {
            (WHITE, CYAN)
        } else {
            ([153, 207, 229, 255], [105, 169, 203, 255])
        };
        match id {
            Glyph::Core => {
                for i in 0..3 {
                    let (s, c) = (i as f32 * std::f32::consts::TAU / 3.).sin_cos();
                    let edge = [
                        (-10., -3.),
                        (-7.5, -9.),
                        (-3., -11.),
                        (3., -11.),
                        (6.6, -8.),
                        (4., -4.8),
                        (-3., -4.8),
                    ];
                    let shape: Vec<_> = edge
                        .iter()
                        .map(|&(x, y)| (c * x - s * y, s * x + c * y + 13.))
                        .collect();
                    a.shape(if i == 0 { hi } else { mid }, &shape);
                }
                a.shape(
                    hi,
                    &[
                        (-3., 11.5),
                        (0., 9.8),
                        (3., 11.5),
                        (3., 14.8),
                        (0., 16.5),
                        (-3., 14.8),
                    ],
                );
            }
            Glyph::Suit => {
                a.mirror(
                    mid,
                    &[
                        (-0.1, 1.7),
                        (5.6, 2.),
                        (8.7, 4.),
                        (10.5, 8.),
                        (11., 14.),
                        (8., 16.4),
                        (6.6, 21.),
                        (3., 24.),
                        (-0.1, 24.),
                    ],
                );
                a.mirror(
                    hi,
                    &[
                        (0., 1.5),
                        (5., 1.6),
                        (8.6, 4.3),
                        (9.5, 7.),
                        (4., 8.5),
                        (0., 10.),
                    ],
                );
                a.mirror(
                    [0; 4],
                    &[
                        (-0.2, 9.),
                        (4.3, 7.),
                        (5.4, 5.7),
                        (10.5, 4.8),
                        (10., 7.9),
                        (6.6, 9.),
                        (5.3, 10.4),
                        (-0.2, 12.6),
                    ],
                );
                a.mirror(
                    [0; 4],
                    &[(-0.2, 14.5), (8.8, 10.8), (8., 13.3), (-0.2, 17.1)],
                );
                a.mirror(
                    [0; 4],
                    &[(-0.2, 19.), (6.8, 16.2), (6., 18.8), (-0.2, 21.7)],
                );
            }
            Glyph::Shield => {
                a.plate(
                    hi,
                    &[
                        (-10., 5.5),
                        (0., 1.75),
                        (10., 5.5),
                        (8., 17.),
                        (0., 24.5),
                        (-8., 17.),
                    ],
                );
                a.plate(
                    [0; 4],
                    &[
                        (-7.5, 7.),
                        (0., 4.5),
                        (7.5, 7.),
                        (5.7, 15.8),
                        (0., 21.25),
                        (-5.7, 15.8),
                    ],
                );
                a.plate(mid, &[(0., 6.3), (5.4, 8.3), (4., 15.), (0., 18.7)]);
            }
        }
        a
    }
}

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Core,
    Suit,
    Shield,
}

pub(super) fn symbol(id: Glyph, lit: bool) -> &'static Stamp {
    static SYMBOLS: [OnceLock<Stamp>; 6] = [const { OnceLock::new() }; 6];
    SYMBOLS[id as usize * 2 + usize::from(lit)].get_or_init(|| Stamp::symbol(id, lit))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn module_lamps_and_four_armor_levels_are_distinct() {
        for slot in 0..3 {
            let mut flags = [false; 3];
            flags[slot] = true;
            let a = Stamp::preview(Badge::Modules(flags));
            for i in 0..3 {
                let v = a.pixel(30., 17. + i as f32 * 6., NIGHT, 2);
                assert_eq!(v, if slot == i { CYAN } else { BLUE });
            }
        }
        for level in 1..=4 {
            let a = Stamp::preview(Badge::Armor(level));
            let n = (0..4)
                .filter(|i| a.pixel(0., 40.5 - *i as f32 * 4.75, NIGHT, 2) == CYAN)
                .count();
            assert_eq!(n, level as usize);
        }
    }
    #[test]
    fn symbols_remain_legible_at_native_resolution() {
        for id in [Glyph::Core, Glyph::Suit, Glyph::Shield] {
            for lit in [false, true] {
                let a = symbol(id, lit);
                let mut count = 0;
                for y in 0..26 {
                    for x in 0..26 {
                        let c = a.pixel(x as f32 - 12.5, y as f32 + 0.5, NIGHT, 4);
                        if c[1] > 80 {
                            count += 1;
                        }
                        assert_eq!(c[3], 255);
                        if x == 0 || x == 25 || y == 0 || y == 25 {
                            assert_eq!(c, NIGHT);
                        }
                    }
                }
                assert!((110..400).contains(&count), "{count}");
            }
        }
    }
    #[test]
    fn changing_any_module_updates_only_its_pair_of_indicators() {
        let off = Stamp::preview(Badge::Modules([false; 3]));
        for bits in 0..8 {
            let flags = [bits & 1 != 0, bits & 2 != 0, bits & 4 != 0];
            let art = Stamp::preview(Badge::Modules(flags));
            for (i, (&stamp, &background)) in art.pixels.iter().zip(&off.pixels).enumerate() {
                if stamp == background {
                    continue;
                }
                let x = (i % art.w) as f32 / K as f32 - 46.;
                let y = (i / art.w) as f32 / K as f32;
                assert!((x.abs() - 30.).abs() < 2.5);
                assert!(flags
                    .iter()
                    .enumerate()
                    .any(|(n, on)| *on && (y - 17. - n as f32 * 6.).abs() < 1.75));
            }
            for (n, on) in flags.into_iter().enumerate() {
                for x in [-30., 30.] {
                    assert_eq!(
                        art.pixel(x, 17. + n as f32 * 6., NIGHT, 4),
                        if on { CYAN } else { BLUE }
                    );
                }
            }
        }
    }

    #[test]
    fn silhouettes_leave_the_signature_and_glass_rules_intact() {
        let mut glass = Stamp::blank(92, 64);
        glass.plate_glass();
        for badge in [Badge::Modules([true; 3]), Badge::Armor(0), Badge::Armor(4)] {
            let art = Stamp::preview(badge);
            let footer = art.w * 48 * K;
            assert_eq!(art.pixels.len(), glass.pixels.len());
            assert!(art.pixels[footer..] == glass.pixels[footer..]);
        }
    }

    #[test]
    fn visor_and_turbine_are_distinct_even_in_unselected_rows() {
        for selected in [true, false] {
            let core = symbol(Glyph::Core, selected);
            let visor = symbol(Glyph::Suit, selected);
            let mut different = 0;
            for y in 0..26 {
                for x in 0..26 {
                    let sample = |a: &Stamp| a.pixel(x as f32 - 12.5, y as f32 + 0.5, NIGHT, 4);
                    if sample(visor)[1].abs_diff(sample(core)[1]) >= 60 {
                        different += 1;
                    }
                }
            }
            assert!(different > 150, "only {different} distinguishable pixels");
        }
    }
}
