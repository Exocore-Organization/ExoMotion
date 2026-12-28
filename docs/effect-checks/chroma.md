# Native preview and H.264 color fidelity

**240 of 251 effects passed** the default 128 × 128 export check. Each sampled frame must have a mean absolute RGB error below 9 on a 0–255 scale. The check compares decoded video with the native preview at frames 0, 6 and 12.

Of the 25 failing frames, 21 reached the limit when FFmpeg converted the preview to 4:2:0 and back to RGB without compression. The other 4 crossed the limit only after H.264 encoding. Across the full sweep, the largest error between decoded video and the converted preview was 6.3290.

## Effects that failed the default check

Peaks show the error followed by the frame number in parentheses. Conversion error uses the frame with the largest default error. The next two columns group failing frame numbers by when the error first reached the limit.

| Effect | 128 px 4:2:0 peak | Conversion error | Conversion alone | After encoding only | 384 px 4:2:0 peak | 128 px 4:4:4 peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `beatglitch` | 9.2979 (12) | 8.1570 | — | 12 | 4.2783 (12) | 2.6721 (12) |
| `cartoon` | 10.0630 (12) | 9.5245 | 12 | — | 4.6378 (12) | 1.4502 (12) |
| `cmykhalftone` | 30.7657 (12) | 30.0901 | 0, 6, 12 | — | 40.1715 (12) | 6.2002 (12) |
| `dissolve` | 11.3673 (0) | 10.4519 | 0 | — | 11.1557 (0) | 2.7089 (6) |
| `grid` | 10.9627 (12) | 10.5093 | 0, 6, 12 | — | 5.2415 (12) | 1.8715 (12) |
| `halftone` | 9.9667 (6) | 8.7277 | — | 6 | 10.7886 (12) | 4.8208 (12) |
| `hexagontiling` | 12.4823 (12) | 9.9612 | 6, 12 | 0 | 5.5500 (12) | 4.9844 (12) |
| `hexgrid` | 15.4237 (0) | 14.6802 | 0, 6, 12 | — | 5.8565 (12) | 3.3112 (12) |
| `noise` | 59.5488 (12) | 58.6365 | 0, 6, 12 | — | 59.4137 (12) | 6.3695 (6) |
| `ominodiffusion` | 25.0568 (12) | 24.4418 | 0, 6, 12 | — | 12.6602 (12) | 3.6956 (12) |
| `stripes` | 11.3628 (12) | 9.4004 | 6, 12 | 0 | 5.2823 (12) | 3.7108 (12) |

Of these 11 effects, 6 passed at 384 × 384 and 11 passed with desktop 4:4:4 at 128 × 128. The desktop review profile preserves full color resolution and lowers the encoder's CRF from 15 to 10. Both changes affect the result. The original failures remain in the default count.
The 384 px test for `halftone` changed the edit from `amount=13` to `angle=17`.

[Compare the frames](chroma-checks.png) · [Frame measurements](chroma-errors.json)

Binary SHA-256 `7c0f37aafce6eca3bc2b326fe22fdf92f62898c5d53624c59ec18156617b3750`

After the three MCP video sweeps and `scripts/check-effect-output.py`, run `python3 scripts/report-effect-chroma.py` to rebuild this report.
