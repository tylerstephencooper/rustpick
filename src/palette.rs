//! Palettes: OKLCH tonal ramps from color harmonies, colors drawn out of an image, and export.

use crate::color::{Oklch, Rgba, oklab};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Harmony {
    Shades,
    Analogous,
    Complement,
    Split,
    Triad,
    Square,
    Image,
}

impl Harmony {
    /// The harmonies computed from the current color. `Image` joins them once one is open.
    pub const COMPUTED: [Harmony; 6] =
        [Self::Shades, Self::Analogous, Self::Complement, Self::Split, Self::Triad, Self::Square];

    pub fn name(self) -> &'static str {
        match self {
            Self::Shades => "shades",
            Self::Analogous => "analogous",
            Self::Complement => "complement",
            Self::Split => "split",
            Self::Triad => "triad",
            Self::Square => "square",
            Self::Image => "image",
        }
    }

    /// Hue offsets in degrees, the base color first.
    fn hues(self) -> &'static [f32] {
        match self {
            Self::Shades | Self::Image => &[0.0],
            Self::Analogous => &[0.0, -30.0, 30.0],
            Self::Complement => &[0.0, 180.0],
            Self::Split => &[0.0, 150.0, 210.0],
            Self::Triad => &[0.0, 120.0, 240.0],
            Self::Square => &[0.0, 90.0, 180.0, 270.0],
        }
    }
}

pub const STEPS: [&str; 11] = ["50", "100", "200", "300", "400", "500", "600", "700", "800", "900", "950"];

/// Lightness each step aims for, evenly spaced to the eye and opened up at the light end,
/// where backgrounds live.
const LIGHT: [f32; 11] = [0.975, 0.945, 0.89, 0.82, 0.73, 0.64, 0.55, 0.465, 0.385, 0.315, 0.235];
/// Share of the base chroma each step keeps. Tints and shades that hold full chroma look
/// neon at one end and muddy at the other.
const CHROMA: [f32; 11] = [0.12, 0.24, 0.45, 0.7, 0.92, 1.0, 1.0, 0.92, 0.78, 0.64, 0.48];

#[derive(Clone, Debug, PartialEq)]
pub struct Ramp {
    pub name: &'static str,
    pub colors: Vec<Rgba>,
    /// The step holding the color the ramp was built from, exactly as picked.
    pub base: Option<usize>,
}

/// Eleven steps through `base`, which lands unchanged on the step nearest its lightness.
/// The rest of the lightness curve stretches to meet it, so steps never bunch or reverse.
fn ramp(name: &'static str, base: Oklch, exact: Rgba) -> Ramp {
    let at = (0..LIGHT.len())
        .min_by(|&a, &b| (LIGHT[a] - base.l).abs().total_cmp(&(LIGHT[b] - base.l).abs()))
        .unwrap_or(5);
    let last = LIGHT.len() - 1;
    // Near-white and near-black picks sit past the curve's ends; move the end with them.
    let top = if at == 0 { base.l } else { LIGHT[0].max(base.l) };
    let bottom = if at == last { base.l } else { LIGHT[last].min(base.l) };
    let colors = (0..LIGHT.len())
        .map(|i| {
            if i == at {
                return exact;
            }
            let l = if i < at {
                let t = (LIGHT[i] - LIGHT[at]) / (LIGHT[0] - LIGHT[at]);
                base.l + (top - base.l) * t
            } else {
                let t = (LIGHT[at] - LIGHT[i]) / (LIGHT[at] - LIGHT[last]);
                base.l + (bottom - base.l) * t
            };
            // Scaling a pale base up to mid-ramp would invent color, so cap the gain.
            let c = base.c * (CHROMA[i] / CHROMA[at]).min(2.5);
            Oklch { l, c, h: base.h }.rgb()
        })
        .collect();
    Ramp { name, colors, base: Some(at) }
}

/// One ramp per hue in `harmony`, then a neutral faintly tinted toward the base.
pub fn build(color: Rgba, harmony: Harmony) -> Vec<Ramp> {
    const NAMES: [&str; 4] = ["primary", "accent", "accent-2", "accent-3"];
    let color = color.with_alpha(1.0);
    let base = Oklch::of(color);
    let mut ramps: Vec<Ramp> = harmony
        .hues()
        .iter()
        .zip(NAMES)
        .map(|(&turn, name)| {
            if turn == 0.0 {
                return ramp(name, base, color);
            }
            let turned = Oklch { h: (base.h + turn).rem_euclid(360.0), ..base };
            // Gamut mapping may have taken chroma away: build the ramp from what is left.
            let exact = turned.rgb();
            let reached = Oklch::of(exact);
            ramp(name, Oklch { h: turned.h, ..reached }, exact)
        })
        .collect();
    let gray = base.c.min(0.012);
    ramps.push(Ramp {
        name: "neutral",
        // The eye picks up a tint sooner near white, so the light end carries less of it.
        colors: LIGHT.iter().map(|&l| Oklch { l, c: gray * (4.0 * (1.0 - l)).min(1.0), h: base.h }.rgb()).collect(),
        base: None,
    });
    ramps
}

/// Up to `count` distinct colors that stand for an RGBA image: k-means in OKLab, seeded by
/// farthest point so a small vivid area still gets a swatch. Deterministic.
pub fn extract(rgba: &[u8], count: usize) -> Vec<Rgba> {
    const SAMPLES: usize = 4096;
    let total = rgba.len() / 4;
    // An odd stride walks every column instead of striping down a few.
    let stride = (total / SAMPLES).max(1) | 1;
    let points: Vec<[f32; 3]> = rgba
        .chunks_exact(4)
        .step_by(stride)
        .filter(|p| p[3] > 127)
        .map(|p| oklab(Rgba::new(p[0], p[1], p[2])))
        .collect();
    if points.is_empty() || count == 0 {
        return Vec::new();
    }
    let dist = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum::<f32>();

    let n = points.len() as f32;
    let mean = [0, 1, 2].map(|i| points.iter().map(|p| p[i]).sum::<f32>() / n);
    let first = *points.iter().min_by(|a, b| dist(a, &mean).total_cmp(&dist(b, &mean))).unwrap_or(&mean);
    let mut centers = vec![first];
    let mut gap: Vec<f32> = points.iter().map(|p| dist(p, &first)).collect();
    while centers.len() < count {
        let Some((i, &far)) = gap.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) else { break };
        // Anything closer than this reads as the same color.
        if far < 0.03 * 0.03 {
            break;
        }
        let next = points[i];
        centers.push(next);
        for (g, p) in gap.iter_mut().zip(&points) {
            *g = g.min(dist(p, &next));
        }
    }
    for _ in 0..8 {
        let mut sums = vec![([0.0f32; 3], 0.0f32); centers.len()];
        for p in &points {
            let near = (0..centers.len())
                .min_by(|&a, &b| dist(p, &centers[a]).total_cmp(&dist(p, &centers[b])))
                .unwrap_or(0);
            (0..3).for_each(|i| sums[near].0[i] += p[i]);
            sums[near].1 += 1.0;
        }
        for (center, (sum, n)) in centers.iter_mut().zip(sums) {
            if n > 0.0 {
                *center = sum.map(|x| x / n);
            }
        }
    }
    centers.sort_by(|a, b| b[0].total_cmp(&a[0]));
    let mut colors: Vec<Rgba> = centers.into_iter().map(|c| Oklch::from_lab(c).rgb()).collect();
    colors.dedup();
    colors
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Export {
    Css,
    Tailwind,
    Json,
}

impl Export {
    pub const ALL: [Export; 3] = [Self::Css, Self::Tailwind, Self::Json];

    pub fn name(self) -> &'static str {
        match self {
            Self::Css => "css",
            Self::Tailwind => "tailwind",
            Self::Json => "json",
        }
    }

    pub fn write(self, ramps: &[Ramp]) -> String {
        let step = |ramp: &Ramp, i: usize| {
            if ramp.name == "image" { (i + 1).to_string() } else { STEPS[i].to_string() }
        };
        if self == Self::Json {
            let body: Vec<String> = ramps
                .iter()
                .map(|r| {
                    let steps: Vec<String> = r
                        .colors
                        .iter()
                        .enumerate()
                        .map(|(i, c)| format!("    \"{}\": \"{}\"", step(r, i), c.hex()))
                        .collect();
                    format!("  \"{}\": {{\n{}\n  }}", r.name, steps.join(",\n"))
                })
                .collect();
            return format!("{{\n{}\n}}\n", body.join(",\n"));
        }
        let (open, prefix) = if self == Self::Css { (":root", "--") } else { ("@theme", "--color-") };
        let mut out = format!("{open} {{\n");
        for r in ramps {
            for (i, c) in r.colors.iter().enumerate() {
                out += &format!("  {prefix}{}-{}: {};\n", r.name, step(r, i), c.hex());
            }
        }
        out + "}\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> impl Iterator<Item = Rgba> {
        (0..=255u8).step_by(51).flat_map(|r| {
            (0..=255u8).step_by(51).flat_map(move |g| (0..=255u8).step_by(51).map(move |b| Rgba::new(r, g, b)))
        })
    }

    #[test]
    fn ramps_hold_the_picked_color_and_always_darken() {
        for c in samples() {
            for harmony in Harmony::COMPUTED {
                let ramps = build(c, harmony);
                let at = ramps[0].base.unwrap();
                assert_eq!(ramps[0].colors[at], c, "the pick is in its own palette");
                for r in &ramps {
                    assert_eq!(r.colors.len(), STEPS.len());
                    for pair in r.colors.windows(2) {
                        let (a, b) = (oklab(pair[0])[0], oklab(pair[1])[0]);
                        assert!(a >= b - 0.004, "{c:?} {harmony:?} {}: {a} then {b}", r.name);
                    }
                }
            }
        }
    }

    #[test]
    fn harmonies_turn_the_hue_and_keep_the_lightness() {
        let base = Rgba::new(149, 152, 253);
        let ramps = build(base, Harmony::Complement);
        let (a, b) = (Oklch::of(base), Oklch::of(ramps[1].colors[ramps[1].base.unwrap()]));
        assert!(((b.h - a.h).rem_euclid(360.0) - 180.0).abs() < 3.0);
        assert!((a.l - b.l).abs() < 0.01);
    }

    #[test]
    fn extraction_finds_a_small_vivid_area() {
        let mut px = Vec::new();
        for i in 0..10_000 {
            px.extend_from_slice(match i {
                0..200 => &[255, 0, 0, 255],
                200..5000 => &[250, 250, 250, 255],
                _ => &[10, 10, 10, 255],
            });
        }
        let found = extract(&px, 8);
        assert_eq!(found, vec![Rgba::new(250, 250, 250), Rgba::new(255, 0, 0), Rgba::new(10, 10, 10)]);
        assert!(extract(&[0; 64], 8).is_empty(), "fully transparent");
    }

    #[test]
    fn exports() {
        let ramps = build(Rgba::new(149, 152, 253), Harmony::Shades);
        assert!(Export::Css.write(&ramps).contains("  --primary-400: #9598fd;\n"));
        assert!(Export::Tailwind.write(&ramps).starts_with("@theme {\n  --color-primary-50: #"));
        let json = Export::Json.write(&ramps);
        assert!(json.contains("\"400\": \"#9598fd\"") && !json.contains(",\n  }"));
    }
}
