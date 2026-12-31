# Offline cutout research and implementation limits

ExoMotion's built-in cutout implementation is independent native Rust. It uses
color-model graph cut with spatial and optional face-landmark hints, soft
color-guided edge upsampling, explicit polygon coverage rasterization,
connected-component filtering, and bounded processing. The automatic pass is
limited to a 192-pixel analysis dimension and three graph-cut iterations; its
full-resolution output is an alpha selection, not altered source RGB. Empty
or uniform images require guidance. The polygon mode preserves the user's
outline with four-subscanline antialiasing. The original image is unchanged.

Research references (not bundled dependencies or copied model code):

- OpenCV: [GrabCut guide](https://docs.opencv.org/4.x/d8/d83/tutorial_py_grabcut.html)
  documents foreground/background initialization and iterative graph-cut
  segmentation. The native implementation follows the broad method but is not
  OpenCV's GrabCut implementation or an ML model.
- [rembg](https://github.com/danielgatis/rembg), MIT-licensed Python project,
  integrates several learned segmentation/alpha-matte models. Its model
  licenses are independent of its source license. Running optional ONNX models
  would require an inference runtime, separately audited weight licenses, and
  per-platform memory/latency tests.
- [SkyTNT/anime-segmentation](https://github.com/SkyTNT/anime-segmentation),
  Apache-2.0 source, is an anime-specific segmentation research project with
  exportable neural networks. Pretrained weights and runtime packaging were
  not included in this implementation.

Automatic color separation is not human/character recognition. Similar colors,
clutter, hair highlights, complex clothing, cropped subjects, and multiple
people can cause incomplete cutouts or background fragments. Use the explicit
outline for detailed illustrations and similar-colored backgrounds, and review
the mask before committing. Face hints protect a likely face region but are not
a universal face detector. No generative background synthesis, ML model, or
external network lookup is performed by this cutout module.
