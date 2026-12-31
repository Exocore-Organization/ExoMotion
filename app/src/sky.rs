//! Original offline procedural sky library and native shared picker.
//! Presets are stable resource identifiers, not downloaded reference art.
use crate::theme;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use image::{Rgba, RgbaImage};

pub(crate) mod brush;
pub(crate) mod replace;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SkyPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    zenith: [u8; 3],
    horizon: [u8; 3],
    cloud: [u8; 3],
    shadow: [u8; 3],
    cover: f32,
    style: u8,
    seed: u32,
}

macro_rules! sky {
    ($id:literal,$name:literal,$cat:literal,$z:expr,$h:expr,$c:expr,$s:expr,$cov:expr,$style:expr,$seed:expr) => {
        SkyPreset {
            id: $id,
            name: $name,
            category: $cat,
            zenith: $z,
            horizon: $h,
            cloud: $c,
            shadow: $s,
            cover: $cov,
            style: $style,
            seed: $seed,
        }
    };
}
pub(crate) const PRESETS: &[SkyPreset] = &[
    sky!(
        "essential-clear",
        "Clear day",
        "Essential",
        [34, 102, 183],
        [179, 217, 239],
        [255, 250, 237],
        [141, 170, 195],
        0.46,
        0,
        19
    ),
    sky!(
        "essential-cloud",
        "Cloud banks",
        "Essential",
        [42, 105, 169],
        [182, 208, 223],
        [248, 246, 239],
        [123, 148, 175],
        0.61,
        0,
        31
    ),
    sky!(
        "essential-haze",
        "Soft haze",
        "Essential",
        [73, 136, 191],
        [225, 227, 216],
        [255, 248, 231],
        [167, 186, 196],
        0.32,
        0,
        43
    ),
    sky!(
        "haunted-eclipse",
        "Eclipse",
        "Haunted Skies",
        [15, 11, 35],
        [84, 47, 71],
        [103, 80, 109],
        [22, 20, 42],
        0.65,
        3,
        55
    ),
    sky!(
        "haunted-crimson",
        "Crimson night",
        "Haunted Skies",
        [31, 13, 33],
        [148, 42, 37],
        [164, 65, 58],
        [45, 13, 29],
        0.60,
        3,
        69
    ),
    sky!(
        "haunted-violet",
        "Violet mist",
        "Haunted Skies",
        [25, 13, 67],
        [84, 62, 121],
        [143, 103, 166],
        [29, 23, 65],
        0.72,
        3,
        81
    ),
    sky!(
        "dusk-ember",
        "Ember",
        "Dramatic Dusk",
        [53, 37, 80],
        [250, 122, 50],
        [255, 177, 93],
        [99, 50, 81],
        0.60,
        1,
        95
    ),
    sky!(
        "dusk-flame",
        "Flame clouds",
        "Dramatic Dusk",
        [70, 35, 77],
        [255, 145, 44],
        [255, 196, 106],
        [105, 44, 61],
        0.72,
        1,
        107
    ),
    sky!(
        "dusk-violet",
        "Violet dusk",
        "Dramatic Dusk",
        [39, 47, 108],
        [237, 117, 124],
        [248, 165, 157],
        [77, 65, 113],
        0.56,
        1,
        119
    ),
    sky!(
        "night-starlit",
        "Starlit",
        "Glowing Nights",
        [6, 12, 38],
        [57, 80, 125],
        [100, 122, 158],
        [14, 24, 58],
        0.27,
        2,
        131
    ),
    sky!(
        "night-indigo",
        "Indigo",
        "Glowing Nights",
        [8, 10, 45],
        [75, 83, 142],
        [93, 107, 161],
        [19, 26, 69],
        0.40,
        2,
        143
    ),
    sky!(
        "night-glow",
        "Midnight glow",
        "Glowing Nights",
        [10, 28, 55],
        [56, 119, 143],
        [116, 165, 182],
        [19, 43, 74],
        0.38,
        2,
        157
    ),
    sky!(
        "rainbow-rain",
        "After the rain",
        "Rainbow Sky",
        [42, 101, 168],
        [161, 203, 203],
        [244, 239, 224],
        [125, 154, 172],
        0.42,
        5,
        163
    ),
    sky!(
        "rainbow-pastel",
        "Pastel arc",
        "Rainbow Sky",
        [100, 148, 205],
        [234, 200, 206],
        [255, 242, 227],
        [156, 155, 192],
        0.45,
        5,
        177
    ),
    sky!(
        "rainbow-double",
        "Double rainbow",
        "Rainbow Sky",
        [33, 76, 136],
        [173, 193, 218],
        [244, 231, 209],
        [96, 111, 145],
        0.52,
        6,
        189
    ),
    sky!(
        "moonlit-rose",
        "Rose moon",
        "Moonlit Sky",
        [50, 37, 105],
        [203, 108, 153],
        [224, 142, 174],
        [68, 54, 108],
        0.39,
        3,
        201
    ),
    sky!(
        "moonlit-silver",
        "Silver moon",
        "Moonlit Sky",
        [13, 26, 58],
        [89, 119, 156],
        [178, 194, 214],
        [33, 52, 90],
        0.46,
        3,
        215
    ),
    sky!(
        "moonlit-cobalt",
        "Cobalt moon",
        "Moonlit Sky",
        [9, 29, 86],
        [67, 120, 180],
        [172, 193, 222],
        [22, 53, 107],
        0.36,
        3,
        229
    ),
    sky!(
        "sunny-gold",
        "Golden sun",
        "Sunny Skies",
        [49, 125, 202],
        [255, 216, 144],
        [255, 251, 226],
        [143, 179, 202],
        0.31,
        1,
        241
    ),
    sky!(
        "sunny-high",
        "High noon",
        "Sunny Skies",
        [19, 113, 214],
        [182, 228, 246],
        [255, 255, 255],
        [133, 184, 219],
        0.29,
        1,
        253
    ),
    sky!(
        "sunny-glow",
        "Soft sunshine",
        "Sunny Skies",
        [96, 152, 203],
        [251, 224, 181],
        [255, 250, 232],
        [176, 188, 205],
        0.53,
        1,
        267
    ),
    sky!(
        "supreme-cumulus",
        "Towering clouds",
        "Supreme Skies",
        [20, 85, 165],
        [169, 213, 236],
        [255, 252, 243],
        [108, 138, 179],
        0.69,
        0,
        279
    ),
    sky!(
        "supreme-cotton",
        "Cotton blue",
        "Supreme Skies",
        [58, 128, 199],
        [198, 222, 233],
        [255, 252, 248],
        [151, 174, 200],
        0.74,
        0,
        291
    ),
    sky!(
        "supreme-pearl",
        "Pearl cloud",
        "Supreme Skies",
        [74, 119, 172],
        [208, 222, 226],
        [251, 247, 238],
        [134, 153, 184],
        0.58,
        0,
        303
    ),
    sky!(
        "sunset-peach",
        "Peach evening",
        "Sunset",
        [92, 88, 140],
        [255, 171, 107],
        [255, 199, 159],
        [125, 85, 130],
        0.44,
        1,
        317
    ),
    sky!(
        "sunset-rose",
        "Rose sunset",
        "Sunset",
        [67, 53, 118],
        [252, 116, 111],
        [255, 166, 143],
        [95, 54, 102],
        0.50,
        1,
        329
    ),
    sky!(
        "sunset-orange",
        "Orange horizon",
        "Sunset",
        [74, 67, 114],
        [255, 177, 60],
        [255, 205, 132],
        [109, 70, 101],
        0.41,
        1,
        341
    ),
    sky!(
        "storm-slate",
        "Slate storm",
        "Storm",
        [29, 42, 61],
        [111, 133, 146],
        [137, 157, 169],
        [23, 32, 45],
        0.77,
        0,
        353
    ),
    sky!(
        "storm-thunder",
        "Thunderhead",
        "Storm",
        [22, 25, 46],
        [102, 112, 142],
        [142, 153, 177],
        [18, 25, 40],
        0.85,
        7,
        365
    ),
    sky!(
        "storm-silver",
        "Silver rain",
        "Storm",
        [55, 67, 83],
        [161, 177, 181],
        [199, 205, 205],
        [49, 61, 76],
        0.78,
        0,
        377
    ),
    sky!(
        "aurora-emerald",
        "Emerald curtains",
        "Dancing Aurora",
        [8, 17, 39],
        [20, 64, 74],
        [57, 178, 119],
        [11, 34, 55],
        0.22,
        4,
        391
    ),
    sky!(
        "aurora-violet",
        "Violet aurora",
        "Dancing Aurora",
        [11, 14, 52],
        [56, 46, 106],
        [155, 111, 235],
        [20, 33, 65],
        0.23,
        4,
        403
    ),
    sky!(
        "aurora-teal",
        "Teal aurora",
        "Dancing Aurora",
        [7, 20, 42],
        [20, 75, 94],
        [74, 212, 189],
        [12, 40, 59],
        0.20,
        4,
        415
    ),
    sky!(
        "blue-ocean",
        "Ocean blue",
        "Blue",
        [14, 93, 187],
        [144, 215, 243],
        [250, 254, 255],
        [127, 177, 209],
        0.35,
        0,
        429
    ),
    sky!(
        "blue-cirrus",
        "Cirrus",
        "Blue",
        [31, 113, 193],
        [182, 225, 240],
        [251, 252, 247],
        [171, 199, 219],
        0.22,
        8,
        441
    ),
    sky!(
        "blue-tropical",
        "Tropical blue",
        "Blue",
        [27, 122, 207],
        [162, 229, 244],
        [255, 251, 237],
        [134, 176, 205],
        0.56,
        0,
        453
    ),
    sky!(
        "crisp-north",
        "Northern blue",
        "Crisp Blue",
        [24, 74, 149],
        [166, 206, 235],
        [254, 252, 252],
        [115, 149, 193],
        0.47,
        0,
        467
    ),
    sky!(
        "crisp-alpine",
        "Alpine light",
        "Crisp Blue",
        [26, 83, 173],
        [167, 210, 240],
        [255, 255, 247],
        [101, 145, 180],
        0.54,
        0,
        479
    ),
    sky!(
        "crisp-deep",
        "Deep cobalt",
        "Crisp Blue",
        [13, 73, 161],
        [131, 194, 233],
        [248, 250, 255],
        [88, 135, 182],
        0.44,
        0,
        491
    ),
    sky!(
        "fantasy-candy",
        "Candy clouds",
        "Fantasy",
        [145, 77, 172],
        [255, 169, 166],
        [255, 195, 210],
        [142, 84, 179],
        0.54,
        0,
        503
    ),
    sky!(
        "fantasy-dream",
        "Dreamscape",
        "Fantasy",
        [62, 41, 147],
        [198, 118, 227],
        [255, 187, 238],
        [78, 58, 150],
        0.50,
        4,
        517
    ),
    sky!(
        "fantasy-opal",
        "Opal horizon",
        "Fantasy",
        [65, 116, 159],
        [240, 208, 171],
        [252, 235, 218],
        [145, 143, 183],
        0.66,
        0,
        529
    ),
];

pub(crate) fn preset(id: &str) -> Option<&'static SkyPreset> {
    PRESETS.iter().find(|p| p.id == id)
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn rgb(v: [u8; 3]) -> [f32; 3] {
    v.map(f32::from)
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e3779b1)
        ^ (y as u32).wrapping_mul(0x85ebca6b)
        ^ seed.wrapping_mul(0xc2b2ae35);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^= n >> 16;
    (n >> 8) as f32 / 16_777_215.
}
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let a = x.floor();
    let b = y.floor();
    let u = smooth(0., 1., x - a);
    let v = smooth(0., 1., y - b);
    let a = a as i32;
    let b = b as i32;
    let p = hash(a, b, seed) * (1. - u) + hash(a + 1, b, seed) * u;
    let q = hash(a, b + 1, seed) * (1. - u) + hash(a + 1, b + 1, seed) * u;
    p * (1. - v) + q * v
}
fn fbm(mut x: f32, mut y: f32, seed: u32) -> f32 {
    let mut w = 0.53;
    let mut sum = 0.;
    for i in 0..5 {
        sum += w * noise(x, y, seed.wrapping_add(i * 97));
        x = x * 2.07 + 3.2;
        y = y * 2.04 - 4.1;
        w *= 0.50;
    }
    sum
}
fn spectral(h: f32) -> [f32; 3] {
    let k = h.clamp(0., 1.) * 5.;
    let c = [
        [247., 76., 69.],
        [255., 163., 63.],
        [250., 226., 94.],
        [98., 215., 127.],
        [81., 166., 244.],
        [160., 92., 232.],
    ];
    let i = (k.floor() as usize).min(4);
    mix(c[i], c[i + 1], k - i as f32)
}
fn render_pixel(p: &SkyPreset, u: f32, v: f32, aspect: f32) -> [u8; 4] {
    let sunx = 0.24 + (p.seed % 47) as f32 / 100.;
    let suny = if p.category == "Sunset" || p.category == "Dramatic Dusk" {
        0.76
    } else {
        0.25 + (p.seed % 18) as f32 / 100.
    };
    let dx = (u - sunx) * aspect;
    let dy = v - suny;
    let d = (dx * dx + dy * dy).sqrt();
    let mut col = mix(rgb(p.zenith), rgb(p.horizon), v.powf(1.17));
    let sun = p.style == 1 || p.style == 3;
    if sun {
        let tint = if p.style == 3 {
            [206., 224., 252.]
        } else {
            [255., 229., 165.]
        };
        col = mix(col, tint, 0.40 * (-d * 7.).exp());
    }
    if matches!(p.style, 2 | 3 | 4) {
        let sx = (u * aspect * 132.).floor();
        let sy = (v * 132.).floor();
        let star = hash(sx as i32, sy as i32, p.seed + 300);
        if star > 0.982 {
            let fx = u * aspect * 132. - sx - 0.5;
            let fy = v * 132. - sy - 0.5;
            let glow = (1. - (fx * fx + fy * fy).sqrt() * 2.6).max(0.);
            col = mix(col, [219., 231., 255.], glow * (0.8 - v * 0.5));
        }
    }
    if sun {
        let radius = if p.style == 3 { 0.052 } else { 0.035 };
        let disk = 1. - smooth(radius * 0.91, radius, d);
        let disc_tint = if p.style == 3 {
            [230., 231., 218.]
        } else {
            [255., 252., 215.]
        };
        let shade = if p.style == 3 {
            0.86 + 0.14 * noise(u * 240., v * 240., p.seed)
        } else {
            1.
        };
        col = mix(col, disc_tint.map(|x| x * shade), disk);
    }
    // Perspective compressed wisps and shaded, multi-octave cloud banks.
    let px = u * aspect * 3.4 / (0.72 + v * 0.65);
    let py = if p.style == 8 { v * 8.8 } else { v * 3.75 };
    let warp = noise(px * 0.68, py * 0.7, p.seed + 81) - 0.5;
    let cloud = fbm(px + warp * 0.74, py + warp * 0.36, p.seed);
    let cloud2 = fbm(px + 0.12, py - 0.12, p.seed);
    let edge = 1. - p.cover * 0.70;
    let alpha = smooth(edge - 0.10, edge + 0.12, cloud) * (0.93 - v * 0.16);
    let shade = smooth(-0.07, 0.10, cloud - cloud2) + (1. - v) * 0.17;
    let c = mix(rgb(p.shadow), rgb(p.cloud), (shade + 0.37).clamp(0., 1.));
    col = mix(col, c, alpha);
    if p.style == 4 {
        let ribbon = 0.30 + 0.12 * (u * 10. + p.seed as f32 * 0.2).sin() + 0.045 * (u * 23.).sin();
        let vertical = (v - ribbon).abs();
        let curtains = (1. - smooth(0.008, 0.24, vertical))
            * smooth(0.20, 0.75, noise(u * aspect * 36., v * 1.6, p.seed));
        col = mix(col, rgb(p.cloud), (curtains * 0.70).clamp(0., 1.));
        col = mix(
            col,
            [217., 251., 225.],
            (1. - smooth(0.004, 0.031, vertical)) * curtains * 0.45,
        );
    }
    if matches!(p.style, 5 | 6) {
        let r = (((u - 0.52) * aspect).powi(2) + (v - 1.14).powi(2)).sqrt();
        let stripe = (r - 0.83) / 0.10;
        if (0.0..=1.0).contains(&stripe) {
            col = mix(
                col,
                spectral(1. - stripe),
                0.39 * (1. - (stripe * 2. - 1.).abs()).sqrt(),
            );
        }
        if p.style == 6 {
            let stripe = (r - 0.99) / 0.08;
            if (0.0..=1.0).contains(&stripe) {
                col = mix(
                    col,
                    spectral(stripe),
                    0.22 * (1. - (stripe * 2. - 1.).abs()),
                );
            }
        }
    }
    if p.style == 7 {
        let strike = 0.60 + 0.04 * (v * 13.).sin() + 0.013 * (v * 37.).sin();
        let bolt = (u - strike).abs();
        if (0.28..0.79).contains(&v) {
            col = mix(
                col,
                [217., 235., 255.],
                (1. - smooth(0.002, 0.012, bolt)) * 0.80,
            );
        }
    }
    let grain = (hash((u * 2048.) as i32, (v * 2048.) as i32, p.seed + 511) - 0.5) * 2.2;
    [
        (col[0] + grain).clamp(0., 255.) as u8,
        (col[1] + grain).clamp(0., 255.) as u8,
        (col[2] + grain).clamp(0., 255.) as u8,
        255,
    ]
}

pub(crate) fn render_sky(id: &str, width: u32, height: u32) -> Result<RgbaImage, String> {
    let p = preset(id).ok_or_else(|| format!("Unknown sky preset: {id}"))?;
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 12_000_000
    {
        return Err("Sky render exceeds image budget".into());
    }
    // Bound expensive procedural evaluation; upscale the deterministic sky field.
    let factor = (1024. / width.max(height) as f32).min(1.);
    let w = (width as f32 * factor).round().max(1.) as u32;
    let h = (height as f32 * factor).round().max(1.) as u32;
    let aspect = (width as f32 / height as f32).clamp(0.25, 5.);
    let src = RgbaImage::from_fn(w, h, |x, y| {
        Rgba(render_pixel(
            p,
            (x as f32 + 0.5) / w as f32,
            (y as f32 + 0.5) / h as f32,
            aspect,
        ))
    });
    if (w, h) == (width, height) {
        Ok(src)
    } else {
        Ok(image::imageops::resize(
            &src,
            width,
            height,
            image::imageops::FilterType::Triangle,
        ))
    }
}
pub(crate) fn ambient_color(id: &str) -> Option<[f32; 3]> {
    preset(id).map(|p| mix(rgb(p.zenith), rgb(p.horizon), 0.65).map(|x| x / 255.))
}

#[derive(Clone, Default)]
struct PickerState {
    page: usize,
    last: String,
    drag: Vec2,
}
#[derive(Clone)]
struct ThumbCache(Vec<(String, egui::TextureHandle)>);
fn thumbnail(ctx: &egui::Context, id: &str) -> Option<egui::TextureHandle> {
    let key = egui::Id::unique("native-sky-thumbnails");
    let mut cache = ctx
        .data(|d| d.get_temp::<ThumbCache>(key))
        .unwrap_or(ThumbCache(vec![]));
    if let Some((_, t)) = cache.0.iter().find(|(k, _)| k == id) {
        return Some(t.clone());
    }
    let im = render_sky(id, 96, 64).ok()?;
    let texture = ctx.load_texture(
        format!("sky-preview-{id}"),
        egui::ColorImage::from_rgba_unmultiplied([96, 64], im.as_raw()),
        egui::TextureOptions::LINEAR,
    );
    if cache.0.len() >= 18 {
        let _ = cache.0.remove(0);
    }
    cache.0.push((id.into(), texture.clone()));
    ctx.data_mut(|d| d.insert_temp(key, cache));
    Some(texture)
}
fn label(ui: &mut egui::Ui, text: &str, weight: f32, color: Color32) {
    ui.label(
        egui::RichText::new(text)
            .font(theme::font_medium(weight))
            .color(color),
    );
}

/// Shared touch-safe paginated sky asset strip. Swipe left/right over cards,
/// click visible arrows, or select category on desktop. No hidden loaded list.
pub(crate) fn picker(ui: &mut egui::Ui, selected: &mut String, id: egui::Id) -> bool {
    let p = theme::palette();
    let groups: Vec<&str> = PRESETS.chunks(3).map(|g| g[0].category).collect();
    let selected_index = PRESETS
        .iter()
        .position(|p| p.id == selected.as_str())
        .unwrap_or(0);
    let mut state = ui
        .ctx()
        .data(|d| d.get_temp::<PickerState>(id))
        .unwrap_or(PickerState {
            page: selected_index / 3,
            last: selected.clone(),
            drag: Vec2::ZERO,
        });
    if state.last != *selected {
        state.page = selected_index / 3;
        state.last = selected.clone();
    }
    state.page = state.page.min(groups.len() - 1);
    let mut changed = false;
    ui.horizontal(|ui| {
        let left = ui
            .add_enabled(
                state.page > 0,
                egui::Button::new("‹").min_size(Vec2::new(34., 30.)),
            )
            .on_hover_text("Previous sky category");
        if left.clicked() {
            state.page -= 1;
        }
        if ui.ctx().content_rect().width() > 720. {
            egui::ComboBox::from_id_salt(id.with("categories"))
                .width((ui.available_width() - 45.).max(72.))
                .selected_text(groups[state.page])
                .show_ui(ui, |ui| {
                    for (i, name) in groups.iter().enumerate() {
                        ui.selectable_value(&mut state.page, i, *name);
                    }
                });
        } else {
            let w = (ui.available_width() - 42.).max(20.);
            ui.allocate_ui_with_layout(
                Vec2::new(w, 30.),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    label(ui, groups[state.page], 12., p.text);
                    label(
                        ui,
                        &format!("{} / {}", state.page + 1, groups.len()),
                        9.,
                        p.text_muted,
                    );
                },
            );
        }
        if ui
            .add_enabled(
                state.page + 1 < groups.len(),
                egui::Button::new("›").min_size(Vec2::new(34., 30.)),
            )
            .on_hover_text("Next sky category")
            .clicked()
        {
            state.page += 1;
        }
    });
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 76.), Sense::hover());
    let cards = &PRESETS[state.page * 3..state.page * 3 + 3];
    let gap = 4.;
    let w = ((area.width() - gap * 2.) / 3.).max(1.);
    for (i, sky) in cards.iter().enumerate() {
        let r = Rect::from_min_size(
            area.min + Vec2::new(i as f32 * (w + gap), 0.),
            Vec2::new(w, 76.),
        );
        let resp = ui.interact(r, id.with(sky.id), Sense::click_and_drag());
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 5., p.card);
        let photo = Rect::from_min_max(
            r.min + Vec2::splat(2.),
            Pos2::new(r.right() - 2., r.bottom() - 20.),
        );
        if let Some(t) = thumbnail(ui.ctx(), sky.id) {
            painter.image(
                t.id(),
                photo,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                Color32::WHITE,
            );
        }
        let active = selected == sky.id;
        painter.rect_stroke(
            r,
            5.,
            Stroke::new(
                if active { 2. } else { 1. },
                if active { p.accent } else { p.border },
            ),
            egui::StrokeKind::Inside,
        );
        let font = (w / sky.name.len() as f32 * 1.65).clamp(8., 11.);
        painter.text(
            r.center_bottom() - Vec2::Y * 10.,
            Align2::CENTER_CENTER,
            sky.name,
            theme::font_medium(font),
            if active { p.accent } else { p.text },
        );
        if let Some(delta) = resp.total_drag_delta() {
            state.drag = delta;
        }
        if resp.drag_stopped() {
            let delta = std::mem::take(&mut state.drag);
            if delta.x.abs() > 26. && delta.x.abs() > delta.y.abs() * 1.4 {
                state.page = if delta.x < 0. {
                    (state.page + 1).min(groups.len() - 1)
                } else {
                    state.page.saturating_sub(1)
                };
                ui.ctx().request_repaint();
            }
        } else if resp.clicked() {
            *selected = sky.id.into();
            state.last = selected.clone();
            changed = true;
        }
        resp.on_hover_text(sky.name);
    }
    // Horizontal trackpad/wheel navigation, no capturing vertical inspector scroll.
    if ui.rect_contains_pointer(area) {
        let dx = ui.input(|i| i.smooth_scroll_delta.x);
        if dx.abs() > 30. {
            state.page = if dx < 0. {
                (state.page + 1).min(groups.len() - 1)
            } else {
                state.page.saturating_sub(1)
            };
        }
    }
    ui.horizontal(|ui| {
        label(ui, "Swipe or use arrows", 10., p.text_muted);
        if let Some(preset) = preset(selected) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                label(ui, preset.name, 10., p.accent)
            });
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
    changed
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_and_deterministic() {
        let mut ids = std::collections::HashSet::new();
        let mut pixels = std::collections::HashSet::new();
        assert_eq!(PRESETS.len(), 42);
        for p in PRESETS {
            assert!(ids.insert(p.id));
            let a = render_sky(p.id, 96, 64).unwrap();
            assert!(pixels.insert(a.as_raw().clone()));
            assert_eq!(a, render_sky(p.id, 96, 64).unwrap());
            assert!(a.pixels().all(|px| px[3] == 255));
        }
        assert!(render_sky("fake", 100, 100).is_err());
        assert!(render_sky(PRESETS[0].id, 8193, 100).is_err());
    }
    #[test]
    fn reference_sheet() {
        if let Ok(out) = std::env::var("EXO_SKY_SHEET") {
            let mut sheet = RgbaImage::new(800, 14 * 100);
            for (i, p) in PRESETS.iter().enumerate() {
                let im = render_sky(p.id, 260, 96).unwrap();
                image::imageops::replace(
                    &mut sheet,
                    &im,
                    ((i % 3) * 266) as i64,
                    ((i / 3) * 100) as i64,
                );
            }
            sheet.save(out).unwrap();
        }
    }
}

pub(crate) fn is_motion_media(layer: &crate::state::Layer) -> bool {
    layer.shape == "Video"
        || layer
            .source
            .as_deref()
            .is_some_and(|s| s.starts_with("data:image/gif;") || s.starts_with("data:video/"))
}
pub(crate) fn usable(layer: &crate::state::Layer) -> bool {
    use crate::state::LayerKind;
    layer.kind == LayerKind::Media
        && layer.model.is_none()
        && layer.portrait.is_none()
        && !crate::audio::is_audio(layer)
        && (is_motion_media(layer)
            || layer
                .source
                .as_deref()
                .is_some_and(|s| s.starts_with("data:image/")))
}
pub(crate) fn configure(
    s: &mut crate::state::EditorState,
    id: &str,
    settings: Option<replace::Settings>,
    validate_only: bool,
) -> Result<bool, String> {
    if let Some(v) = &settings {
        v.validate()?;
    }
    let l = s
        .active_layers()
        .iter()
        .find(|l| l.id == id)
        .ok_or("Select a media layer in the active timeline")?;
    if !usable(l) {
        return Err("Sky Replacement requires an image or a video layer (not audio, portrait rig or 3D model)".into());
    }
    let changed = l.sky_replacement != settings;
    if changed && !validate_only {
        s.record_history();
        s.active_layers_mut()
            .iter_mut()
            .find(|l| l.id == id)
            .ok_or("Layer disappeared")?
            .sky_replacement = settings;
        s.dirty = true;
        s.preview_frames.invalidate();
    }
    Ok(changed)
}

/// Semantic light condition of an authored sky, shared by media and native
/// geometry. This is independent of the editable sky mask and its quality.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SkyCondition {
    Daylight,
    Dusk,
    Storm,
    Eclipse,
    Night,
    Moonlight,
    Aurora,
    Haunted,
    Fantasy,
}
impl SkyCondition {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Daylight => "Daylight",
            Self::Dusk => "Dusk",
            Self::Storm => "Overcast",
            Self::Eclipse => "Eclipse",
            Self::Night => "Night",
            Self::Moonlight => "Moonlight",
            Self::Aurora => "Aurora",
            Self::Haunted => "Twilight night",
            Self::Fantasy => "Fantasy",
        }
    }
    /// Peak 3D display-shoulder coefficient. Scene ambient controls its
    /// strength and target sky luma determines how much suppression is needed.
    pub(crate) fn ambient_shoulder(self) -> f32 {
        match self {
            Self::Eclipse => 4.1,
            Self::Night => 4.6,
            Self::Moonlight => 3.8,
            Self::Aurora => 4.1,
            Self::Haunted => 4.2,
            Self::Storm => 1.8,
            Self::Dusk => 1.25,
            Self::Fantasy => 0.65,
            _ => 0.,
        }
    }
}
pub(crate) fn condition(preset: &str) -> SkyCondition {
    if preset == "haunted-eclipse" {
        SkyCondition::Eclipse
    } else if preset.starts_with("night-") {
        SkyCondition::Night
    } else if preset.starts_with("moonlit-") {
        SkyCondition::Moonlight
    } else if preset.starts_with("aurora-") {
        SkyCondition::Aurora
    } else if preset.starts_with("haunted-") {
        SkyCondition::Haunted
    } else if preset.starts_with("storm-") {
        SkyCondition::Storm
    } else if preset.starts_with("fantasy-") {
        SkyCondition::Fantasy
    } else if preset.starts_with("sunset-") || preset.starts_with("dusk-") {
        SkyCondition::Dusk
    } else {
        SkyCondition::Daylight
    }
}
