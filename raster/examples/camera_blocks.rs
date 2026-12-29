//! Synthetic CPU comparison for a camera looking at part of a wide map.
//! Run with cargo run -p exomotion-raster --example camera_blocks.
use epaint::Color32;
use exomotion_raster::world::{Blocks, MeshView};
use std::time::Instant;
fn main() {
    let faces: Vec<_> = (0..320 * 320)
        .map(|i| {
            let x = (i % 320) as f32 / 40. - 4.;
            let y = (i / 320) as f32 / 40. - 4.;
            (
                [[x, y, 0.], [x + 0.025, y, 0.], [x, y + 0.025, 0.]],
                [153, 184, 255],
            )
        })
        .collect();
    let t = Instant::now();
    let blocks = Blocks::build(&faces);
    println!(
        "{} triangles, index built in {:?}",
        faces.len(),
        t.elapsed()
    );
    let render = |index| {
        let mut image = vec![Color32::TRANSPARENT; 320 * 320];
        let mut depth = vec![f32::NEG_INFINITY; image.len()];
        let start = Instant::now();
        let mut frames = Vec::new();
        for frame in 0..32 {
            let camera = MeshView {
                size: 320,
                angles: [1., 0., 1., 0.],
                eye: [frame as f32 / 32., 0.],
                offset: [0.; 2],
                zoom: 1.,
                lens: 0.8,
                light: [0., 0., 1., 1.],
            };
            depth.fill(f32::NEG_INFINITY);
            image.fill(Color32::TRANSPARENT);
            camera.draw_blocks(&faces, index, None, None, 0, &mut image, &mut depth, None);
            frames.push(image.clone());
        }
        (start.elapsed() / 32, frames)
    };
    let (base, a) = render(None);
    let (culled, b) = render(Some((&blocks, 0)));
    assert!(a == b);
    println!("32 identical 320×320 frames, mean without culling {base:?}, with culling {culled:?}");
}
