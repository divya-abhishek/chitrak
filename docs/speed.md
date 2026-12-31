# Speed

chitrak and [Remotion](https://www.remotion.dev), which turns web pages into video, made the same 12 videos on the same PC. Shorter is better, except for "times faster".

![One picture of each of the 12 videos, made by chitrak](pictures/speed-clips.jpg)

<!-- numbers: speed -->

**chitrak was 5.9 times faster** in the middle of the 12 videos, from 2.1 to 8.1 times. Its file was larger for: moving words.

| Video | chitrak | Remotion | Times faster | chitrak file | Remotion file |
|---|---|---|---|---|---|
| Title card | 0.9 s (0.9 to 0.9) | 7.0 s (6.8 to 7.0) | 7.6 | 0.3 MB | 1.1 MB |
| Lower third | 1.9 s (1.9 to 2.1) | 6.7 s (6.1 to 7.0) | 3.5 | 0.2 MB | 4.5 MB |
| Bar chart | 0.8 s (0.8 to 0.8) | 6.7 s (6.2 to 6.7) | 8.1 | 0.1 MB | 0.4 MB |
| Moving shapes | 1.5 s (1.5 to 1.6) | 7.0 s (7.0 to 7.1) | 4.7 | 6.4 MB | 8.4 MB |
| Moving words | 1.6 s (1.6 to 1.7) | 9.5 s (9.3 to 10.4) | 5.8 | 29.6 MB | 10.3 MB |
| Logo reveal | 0.9 s (0.8 to 0.9) | 6.7 s (6.5 to 7.1) | 7.8 | 0.2 MB | 1.2 MB |
| Image wall | 1.4 s (1.4 to 1.5) | 8.3 s (8.0 to 8.5) | 6.0 | 2.4 MB | 8.6 MB |
| Mask wipe | 2.1 s (2.1 to 2.2) | 6.9 s (6.3 to 7.0) | 3.3 | 0.3 MB | 3.5 MB |
| Shadows blur | 3.0 s (2.7 to 3.0) | 7.7 s (7.3 to 8.1) | 2.6 | 0.9 MB | 2.9 MB |
| Two scripts | 0.9 s (0.9 to 0.9) | 6.7 s (6.7 to 6.7) | 7.3 | 0.4 MB | 1.8 MB |
| Overlay | 1.0 s (0.9 to 1.0) | 6.6 s (6.4 to 7.1) | 6.8 | 0.2 MB | 0.6 MB |
| Sixty seconds | 19.7 s (19.1 to 20.7) | 41.7 s (41.4 to 42.6) | 2.1 | 4.9 MB | 85.9 MB |

Remotion 4.0.551, chitrak at commit f8660da; 2026-12-31; Windows 11, Intel Core i7-10750H, NVIDIA GeForce RTX 2060, driver 610.47, plugged in.

<!-- end -->

## What was measured

- **Time** from starting the program to the finished 1080p, 30 pictures a second, H.264 video. The table shows the middle of five runs, with the shortest and longest in brackets. The two programs took turns, after one run that did not count.
- **Remotion's settings** were the fastest of those tried for each video, and are in the data. Preparing the web page once, before the first video, is not counted.
- **Both videos** follow the same drawing: `suites/2d`. It was fixed before chitrak could draw.

## Picture quality

<!-- numbers: quality -->

| Video | chitrak PSNR | Remotion PSNR | chitrak FLIP | Remotion FLIP |
|---|---|---|---|---|
| Title card | 49.5 | 45.6 | 0.003 | 0.029 |
| Lower third | 42.7 | 43.4 | 0.048 | 0.033 |
| Bar chart | 41.4 | 39.2 | 0.046 | 0.037 |
| Moving shapes | 38.1 | 35.2 | 0.027 | 0.045 |
| Moving words | 30.6 | 21.4 | 0.049 | 0.134 |
| Logo reveal | 44.6 | 43.3 | 0.045 | 0.034 |
| Image wall | 40.1 | 39.8 | 0.049 | 0.046 |
| Mask wipe | 44.0 | 43.5 | 0.042 | 0.036 |
| Shadows blur | 43.0 | 40.5 | 0.034 | 0.043 |
| Two scripts | 44.5 | 42.9 | 0.036 | 0.020 |
| Overlay | 48.7 | 46.3 | 0.002 | 0.003 |
| Sixty seconds | 43.9 | 40.0 | 0.026 | 0.034 |

chitrak is better by PSNR in 11 of 12 videos, and by FLIP in 6.

<!-- end -->

Two pictures of each video were compared with the same program's own picture before it was squeezed into a video. PSNR: higher is better. FLIP: lower is better.

![Moving words close up: the exact picture, chitrak's video, and Remotion's video, which is smeared](pictures/speed-close-up.jpg)

Left the exact picture, in the middle chitrak's video, right Remotion's. Fast settings cost Remotion quality here. A slower setting would look better, and was not measured.

## Read this with care

- It is **one laptop**. Other PCs will give other numbers.
- These videos suit both programs. Remotion can do much that chitrak cannot: anything a web page can show, sound, and existing videos.
- 3D is not compared with other programs yet.

Measure it yourself with `python bench/versus.py`. All runs are in `bench/results/versus-remotion-a.json`.
