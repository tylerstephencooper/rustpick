//! Color spaces, parsing and formatting. Pure math, no UI.

use crate::names;

/// An 8-bit sRGB color with straight alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a: a.clamp(0.0, 1.0), ..self }
    }

    /// The three channels packed as `0xrrggbb`.
    pub fn key(self) -> u32 {
        u32::from(self.r) << 16 | u32::from(self.g) << 8 | u32::from(self.b)
    }

    fn unit(self) -> [f32; 3] {
        [self.r, self.g, self.b].map(|c| f32::from(c) / 255.0)
    }

    fn from_unit(c: [f32; 3]) -> Self {
        let [r, g, b] = c.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        Self::new(r, g, b)
    }

    pub fn hex(self) -> String {
        format!("#{:06x}", self.key())
    }

    /// `#rrggbb`, or `#rrggbbaa` when the color is translucent.
    pub fn hex_alpha(self) -> String {
        let a = (self.a * 255.0).round() as u8;
        if a == 255 { self.hex() } else { format!("{}{a:02x}", self.hex()) }
    }

    pub fn luminance(self) -> f32 {
        let [r, g, b] = self.unit().map(decode);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG 2 contrast ratio, 1 to 21.
    pub fn contrast(self, other: Rgba) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

/// Hue in degrees, saturation and value in `0..=1`. The picker's own state, so hue survives
/// a trip through gray or black.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    pub fn rgb(self) -> Rgba {
        let f = |n: f32| {
            let k = (n + self.h / 60.0).rem_euclid(6.0);
            self.v - self.v * self.s * k.min(4.0 - k).clamp(0.0, 1.0)
        };
        Rgba::from_unit([f(5.0), f(3.0), f(1.0)])
    }

    /// Converts `c`, keeping `self`'s hue or saturation where `c` has none of its own.
    pub fn moved_to(self, c: Rgba) -> Hsv {
        let (h, s, v) = hsv(c);
        Hsv {
            h: if s == 0.0 { self.h } else { h },
            s: if v == 0.0 { self.s } else { s },
            v,
        }
    }
}

/// Perceptual lightness `0..=1`, chroma (about `0..=0.37` in sRGB) and hue in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

impl Oklch {
    pub fn of(c: Rgba) -> Oklch {
        Self::from_lab(oklab(c))
    }

    pub fn from_lab([l, a, b]: [f32; 3]) -> Oklch {
        Oklch { l, c: a.hypot(b), h: b.atan2(a).to_degrees().rem_euclid(360.0) }
    }

    fn linear(self) -> [f32; 3] {
        let (sin, cos) = self.h.to_radians().sin_cos();
        oklab_to_linear([self.l, self.c * cos, self.c * sin])
    }

    fn clipped(self) -> Rgba {
        Rgba::from_unit(self.linear().map(|x| encode(x.clamp(0.0, 1.0))))
    }

    /// In sRGB, or so near that clipping it can't be seen. Text rounds its digits, so colors
    /// on the gamut's edge read back from just outside it.
    fn in_gamut(self) -> bool {
        let rgb = self.linear();
        if rgb.iter().all(|c| (0.0..=1.0).contains(c)) {
            return true;
        }
        let [l, a, b] = linear_to_oklab(rgb.map(|c| c.clamp(0.0, 1.0)));
        let (sin, cos) = self.h.to_radians().sin_cos();
        let (dl, da, db) = (l - self.l, a - self.c * cos, b - self.c * sin);
        dl * dl + da * da + db * db < 0.002 * 0.002
    }

    /// Nearest sRGB color at this lightness and hue: only chroma gives way, so ramps keep
    /// their hue instead of clipping toward a primary.
    pub fn rgb(self) -> Rgba {
        let mut c = Oklch { l: self.l.clamp(0.0, 1.0), ..self };
        if !c.in_gamut() {
            let (mut low, mut high) = (0.0, c.c);
            for _ in 0..14 {
                c.c = (low + high) * 0.5;
                if c.in_gamut() { low = c.c } else { high = c.c }
            }
            c.c = low;
        }
        c.clipped()
    }
}

fn decode(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn encode(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

pub fn oklab(c: Rgba) -> [f32; 3] {
    linear_to_oklab(c.unit().map(decode))
}

fn linear_to_oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn oklab_to_linear([l, a, b]: [f32; 3]) -> [f32; 3] {
    let cube = |x: f32| x * x * x;
    let p = cube(l + 0.396_337_78 * a + 0.215_803_76 * b);
    let q = cube(l - 0.105_561_346 * a - 0.063_854_17 * b);
    let s = cube(l - 0.089_484_18 * a - 1.291_485_5 * b);
    [
        4.076_741_7 * p - 3.307_711_6 * q + 0.230_969_94 * s,
        -1.268_438 * p + 2.609_757_4 * q - 0.341_319_4 * s,
        -0.004_196_086_3 * p - 0.703_418_6 * q + 1.707_614_7 * s,
    ]
}

/// CIE Lab with the D50 white CSS `lab()` uses.
fn cielab(c: Rgba) -> [f32; 3] {
    let [r, g, b] = c.unit().map(decode);
    let x = 0.436_065_74 * r + 0.385_151_5 * g + 0.143_078_42 * b;
    let y = 0.222_493_17 * r + 0.716_887 * g + 0.060_616_81 * b;
    let z = 0.013_923_922 * r + 0.097_081_32 * g + 0.714_099_35 * b;
    let f = |t: f32| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x / 0.964_295_7), f(y), f(z / 0.825_104_6));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn lab_rgb([l, a, b]: [f32; 3]) -> Rgba {
    let fy = (l + 16.0) / 116.0;
    let f = |t: f32| if t * t * t > 216.0 / 24389.0 { t * t * t } else { (116.0 * t - 16.0) * 27.0 / 24389.0 };
    let (x, y, z) = (f(fy + a / 500.0) * 0.964_295_7, f(fy), f(fy - b / 200.0) * 0.825_104_6);
    Rgba::from_unit([
        3.134_136 * x - 1.617_386 * y - 0.490_662 * z,
        -0.978_795_5 * x + 1.916_254_4 * y + 0.033_442_874 * z,
        0.071_955_39 * x - 0.228_976_76 * y + 1.405_386 * z,
    ].map(|c| encode(c.clamp(0.0, 1.0))))
}

fn hsv(c: Rgba) -> (f32, f32, f32) {
    let [r, g, b] = c.unit();
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn hsl(c: Rgba) -> (f32, f32, f32) {
    let (h, s, v) = hsv(c);
    let l = v * (1.0 - s / 2.0);
    let m = l.min(1.0 - l);
    (h, if m <= 0.0 { 0.0 } else { (v - l) / m }, l)
}

fn hsl_rgb(h: f32, s: f32, l: f32) -> Rgba {
    let v = l + s * l.min(1.0 - l);
    Hsv { h, s: if v == 0.0 { 0.0 } else { 2.0 * (1.0 - l / v) }, v }.rgb()
}

/// Rounds to `places` and drops trailing zeros, and never writes `-0`.
fn num(x: f32, places: usize) -> String {
    let s = format!("{x:.places$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.into() }
}

pub const FORMATS: [&str; 9] = ["hex", "rgb", "hsl", "hwb", "oklch", "lab", "lch", "hsv", "cmyk"];

/// `c` written as one of [`FORMATS`]. All but `hsv` and `cmyk` are valid CSS.
pub fn format(c: Rgba, kind: &str) -> String {
    let alpha = if c.a >= 0.9995 { String::new() } else { format!(" / {}%", num(c.a * 100.0, 1)) };
    let pct = |x: f32| num(x * 100.0, 1);
    match kind {
        "rgb" => format!("rgb({} {} {}{alpha})", c.r, c.g, c.b),
        "hsl" => {
            let (h, s, l) = hsl(c);
            format!("hsl({} {}% {}%{alpha})", num(h, 1), pct(s), pct(l))
        }
        "hwb" => {
            let (h, s, v) = hsv(c);
            format!("hwb({} {}% {}%{alpha})", num(h, 1), pct(v * (1.0 - s)), pct(1.0 - v))
        }
        "oklch" => {
            let o = Oklch::of(c);
            let h = if o.c < 0.0005 { 0.0 } else { o.h };
            format!("oklch({}% {} {}{alpha})", pct(o.l), num(o.c, 4), num(h, 2))
        }
        "lab" => {
            let [l, a, b] = cielab(c);
            format!("lab({}% {} {}{alpha})", num(l, 2), num(a, 2), num(b, 2))
        }
        "lch" => {
            let [l, a, b] = cielab(c);
            let chroma = a.hypot(b);
            let h = if chroma < 0.02 { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) };
            format!("lch({}% {} {}{alpha})", num(l, 2), num(chroma, 2), num(h, 2))
        }
        "hsv" => {
            let (h, s, v) = hsv(c);
            format!("hsv({} {}% {}%{alpha})", num(h, 1), pct(s), pct(v))
        }
        "cmyk" => {
            let [r, g, b] = c.unit();
            let k = 1.0 - r.max(g).max(b);
            let ink = |x: f32| if k >= 1.0 { 0.0 } else { (1.0 - x - k) / (1.0 - k) * 100.0 };
            format!("cmyk({:.0}% {:.0}% {:.0}% {:.0}%)", ink(r), ink(g), ink(b), k * 100.0)
        }
        _ => c.hex_alpha(),
    }
}

/// Reads any format [`format`] writes, legacy comma syntax, bare hex (3, 4, 6 or 8 digits),
/// a bare `r, g, b` triple, or a CSS color name.
pub fn parse(input: &str) -> Option<Rgba> {
    let s = input.trim().trim_end_matches(';').trim().to_ascii_lowercase();
    if let Some(rgb) = names::lookup(&s) {
        return Some(Rgba::new((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
    }
    if let Some(c) = parse_hex(s.strip_prefix('#').unwrap_or(&s)) {
        return Some(c);
    }
    let (name, args) = match s.split_once('(') {
        Some((name, rest)) => (name.trim(), rest.trim_end().strip_suffix(')')?),
        None if s.contains([',', ' ']) => ("rgb", s.as_str()),
        None => return None,
    };
    let parts: Vec<(f32, bool)> = args
        .split([',', ' ', '/', '\t'])
        .filter(|p| !p.is_empty())
        .map(parse_num)
        .collect::<Option<_>>()?;
    let want = if name == "cmyk" { 4 } else { 3 };
    if parts.len() != want && (parts.len() != want + 1 || name == "cmyk") {
        return None;
    }
    let raw = |i: usize| parts[i].0;
    // A percentage of `full`, or the plain number.
    let of = |i: usize, full: f32| if parts[i].1 { parts[i].0 / 100.0 * full } else { parts[i].0 };
    // hsl and friends take `50%` and the bare `50` to mean the same thing.
    let frac = |i: usize| (parts[i].0 / 100.0).clamp(0.0, 1.0);
    let polar = |l: f32, c: f32, h: f32| {
        let (sin, cos) = h.to_radians().sin_cos();
        [l, c * cos, c * sin]
    };
    let c = match name {
        "rgb" | "rgba" => Rgba::from_unit([of(0, 255.0), of(1, 255.0), of(2, 255.0)].map(|x| x / 255.0)),
        "hsl" | "hsla" => hsl_rgb(raw(0), frac(1), frac(2)),
        "hsv" | "hsb" => Hsv { h: raw(0), s: frac(1), v: frac(2) }.rgb(),
        "hwb" => {
            let (w, b) = (frac(1), frac(2));
            let (w, b) = if w + b > 1.0 { (w / (w + b), b / (w + b)) } else { (w, b) };
            let v = 1.0 - b;
            Hsv { h: raw(0), s: if v == 0.0 { 0.0 } else { 1.0 - w / v }, v }.rgb()
        }
        "oklch" => Oklch { l: of(0, 1.0), c: of(1, 0.4).max(0.0), h: raw(2) }.rgb(),
        "oklab" => Oklch::from_lab([of(0, 1.0), of(1, 0.4), of(2, 0.4)]).rgb(),
        "lab" => lab_rgb([raw(0), of(1, 125.0), of(2, 125.0)]),
        "lch" => lab_rgb(polar(raw(0), of(1, 150.0), raw(2))),
        "cmyk" => {
            let k = 1.0 - frac(3);
            Rgba::from_unit([0, 1, 2].map(|i| (1.0 - frac(i)) * k))
        }
        _ => return None,
    };
    Some(if parts.len() > want { c.with_alpha(of(want, 1.0)) } else { c })
}

fn parse_num(p: &str) -> Option<(f32, bool)> {
    if p == "none" {
        return Some((0.0, false));
    }
    let (digits, percent) = match p.strip_suffix('%') {
        Some(d) => (d, true),
        None => (p.strip_suffix("deg").unwrap_or(p), false),
    };
    let n: f32 = digits.parse().ok()?;
    n.is_finite().then_some((n, percent))
}

fn parse_hex(s: &str) -> Option<Rgba> {
    if !matches!(s.len(), 3 | 4 | 6 | 8) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    let nibble = |shift: u32| (n >> shift & 15) as u8 * 17;
    let byte = |shift: u32| (n >> shift) as u8;
    let alpha = |a: u8| f32::from(a) / 255.0;
    Some(match s.len() {
        3 => Rgba::new(nibble(8), nibble(4), nibble(0)),
        4 => Rgba::new(nibble(12), nibble(8), nibble(4)).with_alpha(alpha(nibble(0))),
        6 => Rgba::new(byte(16), byte(8), byte(0)),
        _ => Rgba::new(byte(24), byte(16), byte(8)).with_alpha(alpha(byte(0))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Rgba, b: Rgba, slack: i32) -> bool {
        [(a.r, b.r), (a.g, b.g), (a.b, b.b)].iter().all(|(x, y)| (i32::from(*x) - i32::from(*y)).abs() <= slack)
    }

    fn grid() -> impl Iterator<Item = Rgba> {
        (0..=255u8).step_by(17).flat_map(|r| {
            (0..=255u8).step_by(17).flat_map(move |g| (0..=255u8).step_by(17).map(move |b| Rgba::new(r, g, b)))
        })
    }

    #[test]
    fn every_format_reads_back_what_it_writes() {
        for c in grid() {
            for kind in FORMATS {
                let text = format(c, kind);
                let back = parse(&text).unwrap_or_else(|| panic!("{text} does not parse"));
                let slack = if kind == "cmyk" { 3 } else { 1 };
                assert!(near(back, c, slack), "{kind}: {c:?} -> {text} -> {back:?}");
            }
        }
    }

    #[test]
    fn picker_state_is_lossless() {
        let start = Hsv { h: 0.0, s: 0.0, v: 0.0 };
        assert!(grid().all(|c| start.moved_to(c).rgb() == c));
    }

    #[test]
    fn gray_and_black_keep_the_hue() {
        let at = Hsv { h: 200.0, s: 0.6, v: 0.5 };
        assert_eq!(at.moved_to(Rgba::new(80, 80, 80)).h, 200.0);
        assert_eq!(at.moved_to(Rgba::new(0, 0, 0)), Hsv { v: 0.0, ..at });
    }

    #[test]
    fn known_values() {
        let c = Rgba::new(149, 152, 253);
        assert_eq!(format(c, "hex"), "#9598fd");
        assert_eq!(format(c, "rgb"), "rgb(149 152 253)");
        assert_eq!(format(Rgba::new(255, 0, 0), "oklch"), "oklch(62.8% 0.2577 29.23)");
        assert_eq!(format(c.with_alpha(0.5), "rgb"), "rgb(149 152 253 / 50%)");
        assert_eq!(format(c.with_alpha(0.5), "hex"), "#9598fd80");
        assert!((Rgba::new(0, 0, 0).contrast(Rgba::new(255, 255, 255)) - 21.0).abs() < 0.01);
    }

    #[test]
    fn parses_what_people_paste() {
        let red = Some(Rgba::new(255, 0, 0));
        for s in ["red", "#f00", "F00", "rgb(255,0,0)", "255, 0, 0", "hsl(0deg 100% 50%);", " #FF0000 ", "rgb(100% 0% 0%)"] {
            assert_eq!(parse(s), red, "{s}");
        }
        assert_eq!(parse("rgba(255, 0, 0, 0.5)"), Some(Rgba::new(255, 0, 0).with_alpha(0.5)));
        assert_eq!(parse("RebeccaPurple"), Some(Rgba::new(0x66, 0x33, 0x99)));
        for s in ["", "#ff", "nope", "rgb(1 2)", "rgb(1 2 3", "rgb(1 2 3 4 5)", "#ggg", "é12", "1 2"] {
            assert_eq!(parse(s), None, "{s}");
        }
    }
}
