use epaint::emath::{vec2, Vec2};
use exomotion_raster::filters::{contrast, shutter, sweep};
use image::{Rgba, RgbaImage};

#[test]
fn half_pixel_shutter_fades_at_transparent_boundary() {
    let mut src = RgbaImage::new(3, 1);
    src.put_pixel(0, 0, Rgba([128, 8, 0, 128]));
    let taps = [-0.5, 0., 0.5].map(|offset| (Vec2::X, Vec2::Y, vec2(offset, 0.)));
    let out = shutter(&src, vec2(1., 0.), &taps);
    assert_eq!(out[(0, 0)].0, [85, 5, 0, 85]);
    assert_eq!(out[(1, 0)].0, [21, 1, 0, 21]);
    assert_eq!(out[(2, 0)].0, [0; 4]);
}

#[test]
fn sweep_respects_effect_center_after_visible_region_crop() {
    let mut full = RgbaImage::from_pixel(352, 173, Rgba([0, 24, 56, 80]));
    let mut part = RgbaImage::from_pixel(144, 125, full[(0, 0)]);
    let center = vec2(176., 86.5);
    let axis = vec2(0.6, 0.8);
    sweep(&mut full, center, axis, -30., 8., 29., 1.);
    sweep(&mut part, center - vec2(61., 12.), axis, -30., 8., 29., 1.);
    assert_eq!(
        part,
        image::imageops::crop_imm(&full, 61, 12, 144, 125).to_image()
    );
    assert_eq!(part[(114, 19)].0, [70, 73, 77, 80]);
    assert_eq!(part[(114, 37)].0, [80; 4]);
    assert_eq!(part[(142, 100)].0, [0, 24, 56, 80]);
}

#[test]
fn brightness_preserves_alpha_and_clamps_premultiplied_values() {
    for luma in [false, true] {
        let mut a = RgbaImage::from_fn(257, 69, |x, _| {
            let k = x.min(255) as u8;
            Rgba([k, k / 2, 0, k])
        });
        contrast(&mut a, 0.25, 0., luma);
        assert_eq!(a[(0, 0)].0, [0; 4]);
        assert_eq!(a[(128, 4)].0, [128, 96, 32, 128]);
        assert_eq!(a[(255, 68)].0, [255, 191, 64, 255]);
        contrast(&mut a, 0., 1., luma);
        assert_eq!(a[(128, 4)][3], 128);
        assert!(a.pixels().all(|p| p.0.iter().all(|c| *c <= p[3])));
    }
}
