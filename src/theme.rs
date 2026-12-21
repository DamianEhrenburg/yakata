use image::imageops::FilterType;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct AdaptiveTheme {
    pub accent: (u8, u8, u8),
    pub accent_strong: (u8, u8, u8),
    pub accent_hover: (u8, u8, u8),
    pub link_text: (u8, u8, u8),
    pub panel_tint: (u8, u8, u8),
    pub soft_2: (u8, u8, u8),
    pub logo_filter: String,
}

impl AdaptiveTheme {
    pub fn to_css_vars(&self) -> String {
        let (ar, ag, ab) = self.accent;
        let (sr, sg, sb) = self.accent_strong;
        let (hr, hg, hb) = self.accent_hover;
        let (lr, lg, lb) = self.link_text;
        let (pr, pg, pb) = self.panel_tint;
        let (s2r, s2g, s2b) = self.soft_2;
        let (b1r, b1g, b1b) = scale_rgb(self.accent, 0.84);
        let (b2r, b2g, b2b) = scale_rgb(self.accent, 0.62);
        let (a1r, a1g, a1b) = scale_rgb(self.accent, 0.70);
        let (a2r, a2g, a2b) = scale_rgb(self.accent, 0.54);

        format!(
            "--accent: rgb({ar}, {ag}, {ab}); \
             --accent-strong: rgb({sr}, {sg}, {sb}); \
             --accent-hover: rgb({hr}, {hg}, {hb}); \
             --link-text: rgb({lr}, {lg}, {lb}); \
             --line-strong: rgba({sr}, {sg}, {sb}, 0.44); \
             --accent-glow: rgba({ar}, {ag}, {ab}, 0.34); \
             --accent-soft: rgba({ar}, {ag}, {ab}, 0.16); \
             --accent-soft-2: rgba({s2r}, {s2g}, {s2b}, 0.86); \
             --accent-focus-ring: rgba({sr}, {sg}, {sb}, 0.56); \
             --accent-inset-ring: rgba({ar}, {ag}, {ab}, 0.14); \
             --accent-card-ring: rgba({ar}, {ag}, {ab}, 0.36); \
             --accent-card-shadow: rgba({ar}, {ag}, {ab}, 0.28); \
             --bg-panel: rgba({pr}, {pg}, {pb}, 0.78); \
             --bg-panel-solid: rgba({pr}, {pg}, {pb}, 0.96); \
             --bg-panel-fade: rgba({pr}, {pg}, {pb}, 0.36); \
             --bg-panel-strong: rgba({pr}, {pg}, {pb}, 0.88); \
             --bg-card-surface: rgba({pr}, {pg}, {pb}, 0.92); \
             --bg-input: rgba({pr}, {pg}, {pb}, 0.86); \
             --bg-titlebar: rgba({pr}, {pg}, {pb}, 0.68); \
             --bg-wine-settings: rgba({pr}, {pg}, {pb}, 0.56); \
             --bg-detail-cover-fade: rgba({pr}, {pg}, {pb}, 0.92); \
             --bg-cover-placeholder-end: rgba({s2r}, {s2g}, {s2b}, 0.82); \
             --btn-primary-bg: linear-gradient(135deg, rgb({b1r}, {b1g}, {b1b}) 0%, rgb({b2r}, {b2g}, {b2b}) 100%); \
             --btn-primary-hover-bg: linear-gradient(135deg, rgb({sr}, {sg}, {sb}) 0%, rgb({ar}, {ag}, {ab}) 100%); \
             --btn-primary-active-bg: linear-gradient(135deg, rgb({a1r}, {a1g}, {a1b}) 0%, rgb({a2r}, {a2g}, {a2b}) 100%); \
             --btn-primary-hover-shadow: rgba({ar}, {ag}, {ab}, 0.38); \
             --btn-primary-hover-border: rgba(255, 255, 255, 0.24); \
             --logo-theme-filter: {};",
            self.logo_filter
        )
    }
}

fn scale_rgb((r, g, b): (u8, u8, u8), factor: f32) -> (u8, u8, u8) {
    (
        (f32::from(r) * factor).clamp(0.0, 255.0).round() as u8,
        (f32::from(g) * factor).clamp(0.0, 255.0).round() as u8,
        (f32::from(b) * factor).clamp(0.0, 255.0).round() as u8,
    )
}

pub fn extract_wallpaper_theme(path: &Path) -> Option<AdaptiveTheme> {
    let img = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let small = img.resize_exact(48, 48, FilterType::Triangle).to_rgb8();
    let pixels: Vec<(u8, u8, u8)> = small.pixels().map(|p| (p[0], p[1], p[2])).collect();
    Some(theme_from_rgb_samples(&pixels))
}

fn theme_from_rgb_samples(samples: &[(u8, u8, u8)]) -> AdaptiveTheme {
    const BUCKETS: usize = 18;
    let mut bucket_weight = [0.0f32; BUCKETS];
    let mut bucket_hue_sin = [0.0f32; BUCKETS];
    let mut bucket_hue_cos = [0.0f32; BUCKETS];
    let mut bucket_sat_sum = [0.0f32; BUCKETS];
    let mut total_sat = 0.0f32;
    let mut valid_count = 0.0f32;

    for &(r, g, b) in samples {
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if !(0.06..=0.94).contains(&l) {
            continue;
        }
        total_sat += s;
        valid_count += 1.0;
        if s < 0.14 {
            continue;
        }
        let l_weight = 1.0 - ((l - 0.48).abs() * 1.6).min(0.85);
        let weight = s * s * l_weight;
        let idx = (((h / 360.0) * BUCKETS as f32).floor() as usize) % BUCKETS;
        let rad = h.to_radians();
        bucket_weight[idx] += weight;
        bucket_hue_sin[idx] += rad.sin() * weight;
        bucket_hue_cos[idx] += rad.cos() * weight;
        bucket_sat_sum[idx] += s * weight;
    }

    let avg_sat = if valid_count > 0.0 {
        total_sat / valid_count
    } else {
        0.0
    };
    let (best_idx, best_weight) = bucket_weight
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, &w)| (i, w))
        .unwrap_or((0, 0.0));

    let chromatic_threshold = (valid_count * 0.012).max(1.5);
    if avg_sat < 0.11 || best_weight < chromatic_threshold {
        return monochrome_theme();
    }

    let hue = bucket_hue_sin[best_idx]
        .atan2(bucket_hue_cos[best_idx])
        .to_degrees()
        .rem_euclid(360.0);
    let mean_sat = (bucket_sat_sum[best_idx] / best_weight).clamp(0.0, 1.0);
    chromatic_theme(hue, mean_sat)
}

fn monochrome_theme() -> AdaptiveTheme {
    AdaptiveTheme {
        accent: (82, 87, 102),
        accent_strong: (106, 113, 132),
        accent_hover: (118, 125, 146),
        link_text: (198, 204, 218),
        panel_tint: (16, 17, 21),
        soft_2: (34, 36, 44),
        logo_filter: "saturate(0.10) brightness(1.06)".to_string(),
    }
}

fn chromatic_theme(hue: f32, source_sat: f32) -> AdaptiveTheme {
    let accent_sat = (0.44 + source_sat * 0.24).clamp(0.44, 0.68);
    // Keep white button text >= 4.5:1 contrast across bright hues (yellow/cyan/green)
    let mut accent_l = 0.40f32;
    let mut accent = hsl_to_rgb(hue, accent_sat, accent_l);
    while contrast_ratio(accent, (255, 255, 255)) < 4.6 && accent_l > 0.22 {
        accent_l -= 0.02;
        accent = hsl_to_rgb(hue, accent_sat, accent_l);
    }

    let mut strong_l = (accent_l + 0.07).min(0.56);
    let strong_sat = (accent_sat + 0.06).min(0.76);
    let mut accent_strong = hsl_to_rgb(hue, strong_sat, strong_l);
    while contrast_ratio(accent_strong, (255, 255, 255)) < 4.5 && strong_l > accent_l {
        strong_l -= 0.015;
        accent_strong = hsl_to_rgb(hue, strong_sat, strong_l);
    }
    let accent_hover = hsl_to_rgb(hue, (accent_sat + 0.08).min(0.78), (strong_l + 0.04).min(0.58));
    let link_text = hsl_to_rgb(hue, (accent_sat + 0.08).min(0.76), 0.68);
    let panel_tint = hsl_to_rgb(hue, (source_sat * 0.24).clamp(0.08, 0.16), 0.075);
    let soft_2 = hsl_to_rgb(hue, (accent_sat * 0.65).clamp(0.28, 0.46), 0.15);

    // Default Yakata crystal logo sits around crimson hue ~350 deg
    let mut delta = (hue - 350.0) % 360.0;
    if delta > 180.0 {
        delta -= 360.0;
    } else if delta < -180.0 {
        delta += 360.0;
    }
    let logo_filter = format!("hue-rotate({delta:.0}deg) saturate(0.92)");

    AdaptiveTheme {
        accent,
        accent_strong,
        accent_hover,
        link_text,
        panel_tint,
        soft_2,
        logo_filter,
    }
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if (max - rf).abs() < 1e-5 {
        ((gf - bf) / d).rem_euclid(6.0) * 60.0
    } else if (max - gf).abs() < 1e-5 {
        ((bf - rf) / d + 2.0) * 60.0
    } else {
        ((rf - gf) / d + 4.0) * 60.0
    };
    (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h_prime = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h_prime % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h_prime as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    (
        ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn relative_luminance((r, g, b): (u8, u8, u8)) -> f32 {
    fn channel(c: u8) -> f32 {
        let v = f32::from(c) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_monochrome_wallpaper_uses_silver_obsidian_theme() {
        let grey = vec![(96, 98, 102); 200];
        let theme = theme_from_rgb_samples(&grey);
        assert!(theme.logo_filter.contains("saturate(0.10)"));
        assert!(contrast_ratio(theme.accent, (255, 255, 255)) >= 4.5);
    }

    #[test]
    fn test_chromatic_wallpapers_keep_wcag_aa_button_contrast() {
        for sample in [
            (230, 210, 40),
            (40, 210, 230),
            (50, 200, 90),
            (45, 95, 210),
            (155, 70, 210),
        ] {
            let pixels = vec![sample; 200];
            let theme = theme_from_rgb_samples(&pixels);
            assert!(
                contrast_ratio(theme.accent, (255, 255, 255)) >= 4.5,
                "Accent contrast too low for sample {sample:?}: {:?}",
                theme.accent
            );
            assert!(
                contrast_ratio(theme.accent_strong, (255, 255, 255)) >= 4.5,
                "Hover accent contrast too low for sample {sample:?}: {:?}",
                theme.accent_strong
            );
        }
    }
}
