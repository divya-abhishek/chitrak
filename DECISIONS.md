# Decisions

Measured on machine A (Windows 11, RTX 2060 driver 610.47, Intel UHD driver
31.0.101.2115, WARP 10.0.26100) on 2026-12-27 unless a line says otherwise.

| Choice | Evidence |
|---|---|
| `wgpu` 30.0.2 | Vello's workspace uses 30.0. One test picture on 5 device paths: largest mean FLIP 0.00286, worst 32x32 block 0.00650. Command: `cargo test -p chitrak --test devices -- --nocapture` |
| Parity also limits the worst 32x32 block (0.05) | A mean over the whole frame can hide a small missing detail. The number is provisional until B and C are measured. |
| Hardware ray query | Works on RTX 2060 through Vulkan: 4,096 rays match the formula. Not offered through Direct3D 12 with the default shader compiler (FXC). Not tested on B and C. |
| `doctor` tests each device in its own process | Intel's Vulkan driver (`igvk64.dll`) crashed the process in 10 of 12 runs, 5 of them before giving an answer. The same chip through Direct3D 12: 0 of 12. |
| Intel GPUs on Windows use Direct3D 12 | Owner's decision, 2026-12-27, from the crash counts above. The rule covers every Intel driver version; only this one was tested. `doctor` still tests and reports the Vulkan path. Its crashes no longer fail the tests, but its pictures are still compared. |
| `unsafe` in two small crates | `chitrak-encode` calls the system encoder. `chitrak-experimental` holds the one call `wgpu` requires for ray query. All other crates forbid it. |
| Windows H.264: Microsoft's encoder, called directly | Passes at 23.976, 29.97, 30 and 59.94 fps; largest flat-colour error 3 of 255 (the limit is 3). Windows' own MP4 writer turned 30000/1001 into 2997/100. |
| B-frames off | Keeps frames in display order, so the MP4 needs no reordering table. Costs some file size (not measured). |
| Own MP4 writer (`mp4.rs`) instead of `muxide` 0.5.0 | `muxide` uses a fixed 90,000 clock, which cannot hold 23.976 or 59.94 fps exactly, and a search of its source found no colour tag. |
| Project in `C:\dev\chitrak` | OneDrive syncing can lock Git and build files. |
| Program size | 5,992,448 bytes, 2,554,691 zipped, with `wgpu`, `vello_cpu` and the encoder. G1 allows 25 MB. |
| Licences | `cargo deny check` passes with only the approved list (cargo-deny 0.22.3). |
| `gltf` crate extensions | Its main branch lists clearcoat, sheen and animation pointer among others; the released 1.4.1 has not been compared yet. |
| Checks run on machine A, not on GitHub | Owner's decision, 2026-12-27: no spending. `check.ps1` runs formatting, lint, tests and licences. |
| Suites are described by Remotion and Blender sources plus JSON | The scene language is only approved in M1. Awaiting the owner's approval. |

## 2026-12-27: The equal-error limit stays at FLIP 0.03

A stricter limit of 0.005 was proposed, because EEVEE passes 0.03 with 1 sample in 5 of 6 scenes, where shadow edges look jagged. The owner decided to keep 0.03. Every tool, chitrak included, is timed under the same limit, and pictures are shown beside the speed numbers. Errors for other sample counts are in `bench/results/eevee-errors-a.json`.

## 2026-12-27: Scene language, version 0, is frozen for 2D

The owner approved `docs/language.md`. Later changes need the owner's approval. 3D words are proposed at the start of M2 and are already reserved as names.

- Two gaps in the approved text were filled in the way the 12 approved clips already work: the 0,0 of a path sits at `at` (paths and groups have no `anchor`), and `pivot` is measured from `at`.
- The JSON form holds every value exactly as written in the scene language and is read by the same code, so the two cannot drift apart. `let` values are already filled in there.
- Groups can be nested 62 deep. With the scene and a property that makes the brief's 64 levels.
- Random-input test: our own program (`crates/chitrak-scene/examples/fuzz.rs`), because `cargo-fuzz` would be a new tool. It damages scenes at random and is not guided by code coverage, which is weaker.

## 2026-12-27: Drawing 2D scenes

`crates/chitrak-draw` draws a frame with `vello_cpu`, `parley` and `usvg`. The owner approved `zune-jpeg` for photos.

- **Text is placed exactly, not rounded to whole pixels as browsers do.** Text is up to about 1 pixel lower than in Remotion, and does not jump when its size or position is animated.
- **The reference for the 12 clips** is the approved Remotion code laid out 4 times larger and shrunk (`stills.mjs large`, `shrink.py`), because at normal size the browser's own rounding is larger than our error. Compared with the approved previews directly, 5 clips would be over FLIP 0.02 (0.100 at most, the moving words).
- **Limit:** mean FLIP 0.02 after one-level rounding differences are taken out; 0.04 for the moving words and 0.03 for the blur clip. Reasons and measurements are in `crates/chitrak-draw/tests/clips.rs`.
- **Own blur** in floating point: the one in `vello_cpu` was up to 6 levels off on large blurs. Ours is within 1 level of the calculated Gaussian in the unit test.
- **vello_cpu's fast 8-bit mode is kept.** Its precise mode changed FLIP by 0.005 at most and took up to 3 times as long per frame.
- SVG files that use text, pictures, patterns, masks, filters or animation are refused with a fix, instead of being drawn incompletely. Scripts are never run.
- Every text needs a font with all its letters and its weight; nothing is replaced silently.

## 2026-12-27: `chitrak render`

- The output name decides the kind: `.mp4` is video, `.png` is one picture, a name without an ending is a folder of `frame-00000.png` pictures, which can be transparent.
- Frames are drawn on all processor threads and written in order. Memory for frames in progress is limited to 2 GB.
- A video or picture is written under a `.part` name and renamed when it is complete, so a failed render does not damage an earlier file. A file that the scene uses is never overwritten.
- A folder that holds frames outside the range of the new render is refused, because the old frames would become part of the new film. Nothing is deleted.
- **H.264 uses constant quality (70 of 100) instead of a fixed amount of data.** With 12 Mbit/s, the 500 moving words fell from 41 dB to 28 dB within 3 seconds. Quality 70 keeps them at 41 dB, about the same as x264 at CRF 18, with a file about twice as large (30 MB for 5 s). The other 11 clips are 0.1 to 6.4 MB.
- `check` now also opens the fonts and pictures, so it finds missing letters and damaged files.
- `--device`, `--quality` and `--seed` are not there yet, because nothing in 2D uses them. `.svg` and `.glb` files as input are also still to come.

## 2026-12-27: Checking text and SVG

- **Text:** `suites/text/make_reference.py` asks the HarfBuzz library itself (7.3.0) for the place of 413 glyphs in 31 samples: Latin, Devanagari, Bengali, Arabic, Japanese and emoji. chitrak uses the same glyphs, at most 0.0001 px away at a letter size of 100 px; the limit is 0.05. The Japanese and emoji samples use Windows' own fonts, so they are not tested on other systems.
- **SVG:** 50 files written for this test, compared with `resvg` 0.51.0 at 480 px wide. The owner approved two additions to the brief's limit of 0.01: colours one step of 255 apart count as equal, and a file may match resvg's drawing at 8 times the size, shrunk. Without the additions, 45 of 50 pass; the other five score 0.0101 to 0.0160. With them, all 50 pass.
- **Finer curves:** the drawing library turns curves into lines that may be 0.25 px off, which made circles worse than resvg's. chitrak now does this itself with 0.02 px. Render times did not change measurably.
- **SVG clips with several shapes** were wrong where the shapes overlap in opposite directions. They are now drawn as a mask.
- **SVG masks and patterns** now work. Text, embedded pictures, filters and masks with linearRGB colours are still refused.
- The precise drawing mode was tried again: it helps group opacity but makes other files worse, so the fast mode stays.

## 2026-12-27: SVG files without a scene

- `chitrak render logo.svg -o logo.png` and `chitrak check logo.svg` work on the file itself: its own size, a transparent background and one frame. `--size` enlarges it without losing sharpness. MP4 is refused, because the drawing does not move.
- `.glb` and `.gltf` files get a clear message until 3D exists.

## 2026-12-27: Speed test postponed by the owner

The side-by-side test with Remotion (`bench/versus.py`) was stopped after 11 of 12 clips. Three clips had uneven times, so its results are **not final and must not be quoted**. All long tests will be run together later; the list is in `STATUS.md`.

## 2026-12-28: 3D words frozen, reader, model loading

- **The owner approved the 3D words** in `docs/language-3d.md`: one `world` block, `fit` and `anchor bottom`, a default camera and sky, an exact background, flat text and images without light, and a reference of two pages with at most 1,500 tokens each (a test limits each to 4,500 bytes). Any change to the words needs the owner.
- Details the approved text left open: a solid text has a plain `fill` and no `stroke`, `shadow`, `blur` or `opacity`. The `size` of a point or spot light is how wide the lamp is. A camera without `at` shows the whole world. A spot or area light needs `at` and `look`. `ortho` cannot be combined with `lens`, `fstop` or `focus`. A scene has one camera and one sky, without `start` and `end`.
- New 3D words such as `turn` stay usable as names in 2D, because 2D was frozen first.
- Until 3D can be drawn, `render` and `check` say so for a scene with a `world`.
- **Models:** `crates/chitrak-model` uses `gltf` 1.4.1 for the structure of a file and reads the numbers itself, which adds KHR_mesh_quantization. Read completely: KHR_texture_transform, KHR_materials_unlit, KHR_materials_emissive_strength. Everything else a file uses is named in `Model::missing`; if the file requires it, the file is refused with a fix (Draco, meshopt, Basis and WebP pictures among them).
- **Gaps of `gltf` 1.4.1 (open since M0):** no typed access to clearcoat, sheen, anisotropy, iridescence, dispersion or diffuse transmission, but their raw values can be read, so no other parser is needed. It stops the program on five kinds of damaged file that its own check lets through: unknown vertex data names, vertex data, animated nodes and textures that point nowhere, unknown animated properties, and pictures without a source. They are caught before it sees them.
- **Movement compared with Blender 5.3.1:** 19 of 20 moments are within the brief's 0.1% of the model's size; the fox's run at 0.788 s is 0.14% away. Blender mixes the four numbers of a turn one by one between two keys, glTF asks for an even turn. With Blender's way all 20 are within 0.0001%. **The owner chose to follow the glTF standard (2026-12-28).** Always report both results.

## 2026-12-28: The lit 3D picture

- **`crates/chitrak-world` draws the world** with `wgpu` 30: 64 subframes for each frame (`--quality draft`: 4), each with its own pixel offset, lens point, shutter time and point on every lamp, then averaged. The points are Owen-scrambled Sobol pairs, the same in every frame. A shadow picture is drawn from each lamp point. See-through surfaces cover a pixel in some subframes only, so they need no sorting. The shaders are fixed: three files, compiled when a device opens.
- **Added early:** varnish (clearcoat) and cloth (sheen), because the approved car and chair use them. Transmission, volume and variants are named in a note and not drawn.
- **AgX** is a curve fitted to 6,000 colours that Blender 5.3.1 made (`suites/tone`). On 512 other colours it is 0.89 of 255 away on average, and at most 1.85 for greys.
- **The sky picture lies as in Blender:** its middle towards +X, its left edge towards -X, +Z three quarters in from the left. The note in the locked `suites/3d/scenes.json` says the opposite. The note is wrong, the approved pictures are right, and a test now holds the direction.
- **Details the words left open:** `look` and `focus` with a name follow the middle of the object, not its `at`. The shutter is open around the time of the frame, half before and half after. A sudden change (`ease step`) never blurs. `fit` and `anchor` use the size of the first pose of the animation, so a moving model does not wobble. A camera without `at` stands in front, 12 degrees up.
- **Devices:** a graphics card first, then a built-in chip, then the processor. `--device cpu` or part of a name chooses. Direct3D 12 does not pass the number of the first instance to the shader, so that number comes from a vertex buffer. The sky is sampled without anisotropy, because NVIDIA mixes sizes less exactly with it. A test compares the graphics card with the processor.
- **Known limits:** light from the sky throws no shadows (added on 2026-12-31, see below), and light does not bounce between objects (both by design of the raster renderer, path tracing comes in M6). Small bright highlights far out of focus show grains, because 64 lens points are too few for them (seen on the gold of the chess set).

## 2026-12-28: The six 3D scenes measured against Blender

- **Command:** `python suites/3d/compare.py` (machine A; Blender 5.3.1 pictures from M0). Blender's background colour is put behind chitrak's 3D for the main number, because chitrak keeps that colour exact by the owner's decision; the number without that is printed too.
- **Mean FLIP:** 0.125 from the 12 approved EEVEE previews (0.181 with the backgrounds as they are). 0.158 from the 6 exact Cycles pictures (0.214 as they are). EEVEE itself is 0.163 from Cycles. chitrak is nearer to Cycles than EEVEE in 4 of 6 scenes; the car and the hall are further away. The brief sets no limit for this comparison.
- **Lamps alone, no bounces:** the median difference from Cycles is 0 to 2 of 255, except for the car's cloth. **Sky alone** holds nearly all of the rest: chitrak's sky light passes through walls and folds. In the hall the sky part averages 129 of 255, Cycles 52 (green).
- **Fixed, each with a test that failed before:** bumps no longer glow in light that only grazes the surface (rule of Cycles, Apache-2.0, credited in `world.wgsl`); rough surfaces no longer lose up to 40% of the sky's shine; small sky pictures get enough pixels for their blurred copies.
- **Left as it is:** cloth. chitrak follows KHR_materials_sheen within 2% (test), Blender uses another cloth model.
- **`doctor` and the device test stop a device after 60 seconds.** Intel's faulty Vulkan driver froze once, instead of crashing, and both waited forever.

## 2026-12-31: Shadows from the light of the sky

- **How:** 128 directions of the sky (`--quality draft`: 16), half chosen by brightness and half evenly, get one shadow picture of 512 x 512 each, drawn at the middle of the frame and kept while nothing moves. Every subframe looks at the next 4. For matt light the blocked part is taken from the exact light of the whole sky, so a surface with nothing in its way keeps its exact value. For shine the share is worked out within one subframe, because very bright skies left dark specks at edges otherwise. A `ground` blocks the sky below it and gives back its own colour times the light from above, without the shadows on it.
- **The depth is drawn first**, so that only visible surfaces are lit.
- **Tests:** a floor under a roof is within 0.03 of the formula at four heights, measured on matt light alone, because the formula is for matt light. The top and underside of a ball over a floor are within 2% and 5% of the worked-out values. White in white stays within 2%.
- **Mean FLIP:** 0.133 from the 6 exact Cycles pictures (before: 0.158; EEVEE: 0.163). Hall 0.307 (0.435), chess set 0.162 (0.195), bottle 0.062 (0.065), car 0.080 (0.085); **chair 0.105 (0.095) and foxes 0.082 (0.070) got a little worse.** From the EEVEE previews 0.204 (0.125): in those, sky light passes through walls too.
- **The hall is now too dark:** 68 of 255 on average, Cycles 90. What is missing there should be mostly light that bounces off the floor and walls, which chitrak does not do; that share was not measured. Blotches show on its ceiling and walls.
- **Cost** (machine A, RTX 2060, 20 frames 1080p Final, start to file, middle of 3 runs): bottle 3.4 to 5.1 s, chess set 14.0 to 18.5 s, hall 7.7 to 8.8 s, foxes 3.4 to 5.3 s. Single 1080p Draft pictures on the processor: bottle 11.9 to 12.0 s, chess set 48.0 to 41.6 s (the depth pass saves more than the shadows cost).

## 2026-12-31: Titles in the 3D world, and models without a scene

- **Flat text and images** are drawn by the 2D part into a picture of at most 4096 pixels (Draft 2048) and placed in the world without lighting. They throw shadows.
- **Solid text** is built from the outlines of the letters, cut into strips by our own code. Overlapping outlines, as in variable fonts, count once. The owner approved using `skrifa` directly for the outlines (it was already in the lock file through `vello_cpu`).
- **`anchor bottom`** puts the lowest point of the letters on the floor, not the bottom of the line box. So "Higher" stands on its g.
- A solid text whose font has no outlines is an error.
- **A model file without a scene** becomes `crates/chitrak/src/turntable.scene`: 1920x1080, 30 fps, one turn in 8 seconds, studio sky, one area light, the whole model in view. A PNG shows the first frame. `--set` is refused, as there is no scene.
- The depth pass now leaves out the backs of closed things. Before, single samples on the edge between two faces could go missing.

## 2026-12-31: The 20 Khronos sample models

- 6 were on hand; the owner approved downloading 14 more (36 MB). `suites/models.json` records source, author, licence and checksum. The files are not committed. Eight of them, and two older ones, are CC BY 4.0: name the author wherever pictures are published.
- **All 20 are drawn without errors** (machine A, `cargo test -p chitrak-world --test khronos`). Named as not drawn: transmission (chess set, car, TransmissionTest), volume (chess set), variants (chair), XMP notes (TransmissionTest).
- **Movement:** 65 new moments of 13 animations are within 0.03% of the model's size of the reference, by the brief's strict rule (limit 0.1%). The first 20 moments stay at 19 of 20. The reference is Blender, except in two cases where its importer does not follow the file: it ignores the handles of smooth turns (worked out from the formula of the standard instead), and it starts an animation at its first key even when that comes later than 0 s (times corrected).
- **Fixed:** when a model turns or mirrors a bump picture and brings its own tangents, the direction of the bumps now turns too. The tiles of TextureTransformMultiTest then match its samples.
- **Kept:** a one-sided surface seen from behind is invisible but still throws a shadow. Otherwise light would come through the walls of rooms built with one-sided walls.
- `--size` may have any shape when a model is rendered without a scene.

## 2026-12-31: See-through glass

- **What is read:** KHR_materials_transmission, KHR_materials_volume and KHR_materials_ior. Only models can be glass; the frozen language has no word for it.
- **How:** in every subframe solid things are drawn first, then up to 4 layers of glass (Draft: 2), the farthest first, each over what lies behind it. Frosted glass follows 4 rays per pixel and subframe through the picture, spread as the GGX formula says, so near things stay sharp and far ones blur. Thick glass moves what is behind it as a flat plate of that depth would.
- **The 2D background is seen through glass**, with its exact colour times the tint, also when the sky lights the scene without being shown. Cycles shows the hidden sky there instead. A picture has one opacity for all colours, so the tint is exact over the plain `background`; over other 2D objects behind the world only the average strength is right.
- **Shadows** of glass are as strong as the light it keeps, but have no colour, and bright patches of focused light are missing.
- **Tests** (`crates/chitrak-world/tests/glass.rs`, 8 of the first 9 failed before): white in white within 2%; tint through 1, 2 and 3 panes within 0.01; frosted blur within 0.035 of the GGX formula at 8 places; shift by a thick plate 0.329 m, as Snell's law says; depth, shadow, background, lamps behind glass; the processor draws the same.
- **Known limits:** what the camera does not see cannot be seen through glass either (behind another thing or outside the picture; the nearest known place is used). Solid glass balls, as on the pawns of the chess set, do not turn the view upside down as real ones do. The backs of closed glass bodies are not drawn.
- **Mean FLIP from Cycles** over the 6 approved scenes: 0.132 (before 0.133); chess set 0.157 (0.162). From the EEVEE previews 0.206 (0.204).
- **Cost** (machine A, RTX 2060, 10 frames 1080p Final, start to file, middle of 3 runs): car 2.9 to 3.6 s, chess set 7.9 to 9.6 s, a scene without glass 2.3 and 2.2 s (no change). Single runs: 240 frames 720p with a large glass bottle 51.6 s; chess set on the processor, 1080p Draft, 46.8 s.
- 1.1 million damaged models in half a minute, no crash.

## 2026-12-31: M2 limits on machine A

- **G6:** 8 parity scenes with 3D on RTX 2060, Intel UHD and the processor: worst FLIP 0.0090 of 24 pairs, limit 0.02 (`python suites/parity/compare.py`). p01 to p06 are flat, use no graphics card and have no scene files yet: not tested.
- **G2:** first 1080p Final picture on the RTX 2060 with an empty shader cache: bottle 1.86 s, chess set 4.03 s (middle of 5 runs, before the change below). On the processor the bottle takes 91.7 s in Final (1 run) and 12.8 s in Draft (5 runs), limit 30 s. The brief does not name the quality; the owner decides.
- **G11** (`python bench/limits.py`, 5 runs): flat 5-second clips 0.95 to 2.80 s, limit 60 s. 1080p Draft 3D pictures 10.5 to 15.4 s for five scenes, limit 30 s; **the chess set misses it with 35.1 s** (before: about 47 s). Two rounds of speed-ups are used up; the owner decides what the limit applies to.
- **Longest graphics job** on the RTX 2060 at 3840x2160 Final: 35 ms, limit 250 ms.
- **Smaller copies of pictures** are made in Rust on all cores when the software device draws; its driver copies only about 45 MB in a second. For the same reason a **Draft on the software device** uses pictures of at most 1024 pixels a side. Final is not limited. Chess set, Draft, against the RTX 2060: FLIP 0.0188.
- **Shaders are translated side by side.** Intel UHD, Draft picture of the bottle scene: about 6 to 2.6 s (single runs).
- The light pass no longer writes depth, which the depth pass already did.
- Tried without gain and removed: fewer steps for slanted views, and not asking for pictures a material does not have.
- **Owner's decision on both limits:** the first picture without a graphics card (G2 on D) counts in Draft. The Draft 3D picture (G11) has 30 s up to 500,000 triangles and 40 s for the approved chess set (1,499,072 triangles; the other five scenes have at most 108,936). Before, the brief said 30 s without naming quality or scene. Always report the 35.1 s and the 91.7 s in Final too.

## 2026-12-31: The last M2 checks on machine A

- **p01 to p06 are written** from the approved `suites/parity/scenes.json`. On machine A they are byte-identical for every device, because the processor always draws flat things. p06: all five eased positions are within 0.01 pixel of the worked-out ones. G6 now covers 14 scenes and 42 pairs, worst FLIP 0.0090.
- **Longest graphics job on Intel UHD**, Final, 7 scenes: 140 ms at 1920x1080. At 3840x2160 the chess set took 261 ms and the glass bottle 278 ms, over the limit of 250 ms. Solid things and every layer of glass are now separate jobs: 135 and 141 ms, and the worst of all scenes is 164 ms (hall). The chess set at 1080p is byte-identical on both cards, and 10 frames on the RTX 2060 take 7.8 s (before 8.1 s).

## 2026-12-31: Windows only for now, and a check for other Windows PCs

- **The owner decided:** target only Windows for now, leave the other devices, and take the recommended options without asking. So the Mac encoder, Linux and machine C wait, and nothing was downloaded for the Mac. M2 stays open for machines B and C, because the brief asks for them.
- **Microsoft's C runtime is built into the program** (`.cargo/config.toml`). Before, it needed VCRUNTIME140.dll, which a clean PC may lack. Not yet tried on a clean PC.
- **`python bench/pack.py`** makes a folder for another Windows PC. `Check this PC.cmd` needs no installation there and runs: first 1080p picture (G2), devices, 20 sample models, two videos, and the 14 parity scenes on every device (G6), compared with all PCs in `results`. The unit tests do not run there, because they need Rust.
- **Rehearsed on machine A:** all passed in 223 s; a damaged model and an altered picture were both reported as failures.

## 2026-12-31: The speed test against Remotion is finished

- **G3 on machine A: 5.86 times faster** (middle of 12 clips, target 2.0; smallest 2.11, 60-second clip; largest 8.14). All 12 clips were timed again, because chitrak had changed. Five runs each, taking turns, GPU at most 83 C. `bench/results/versus-remotion-a.json` replaces the unfinished results of 2026-12-27.
- **Quality of the videos** (`bench/quality.py`), against each tool's own picture before compression: PSNR is better for chitrak on 11 of 12 clips, mean FLIP on 6 of 12. Most of the difference is one level of rounding in both. Remotion ran at its fastest setting, which smears small moving text visibly.
- **File size:** chitrak's files are smaller on 11 of 12 clips; the moving words are larger (29.6 against 10.3 MB).
- Not measured: Remotion at a slower, better setting.

## 2026-12-31: Start page, preview and six templates (M3, first part, Windows)

- **No new library.** The local page is served by about 350 lines on Rust's own networking: 127.0.0.1 only, a 128-bit token in the address, any other `Host` or `Origin` refused, limits on size, time and connections. The page may load nothing from elsewhere.
- **Fields come from `let` lines**, with the comment above as help. The language is unchanged. The start page saves values in the project's scene; `preview` never writes to a scene.
- **Refused values are remembered** and tried again with the next change. Without this, somebody who types Hindi and then adds a Hindi font would lose the words.
- **Preview pictures** are at most 960 pixels wide and 3D is in Draft. Played in Edge on machine A: 30 pictures a second in the five templates measured (`node bench/page.mjs`), sometimes less the first time through while other programs used the graphics card. Phone offer was not timed.
- **Template files:** Inter (OFL), the Khronos toy car (CC0), our own logo and drawings. The program grows from 11.1 to 18.5 MB, 10.6 MB zipped (G1 allows 25).
- **Fault found and fixed:** `align` had no effect on text since M1, because the text library aligns while it breaks lines. No approved clip used it.
- Projects are kept in `Videos\chitrak` of the user.
- Not tested: a real double-click, another PC, people who do not code (G9).

## 2026-12-31: Faults found by independent testing, fixed

- **Own files are safe:** a folder of frames never replaces a picture that the scene uses, and every render writes to a new temporary file of its own. Two renders to one name leave one whole video.
- **New limits, in `check` and `render`:** path numbers up to 1,000,000 (as elsewhere in a scene), 100,000 dashes on a line, and in SVG files 64 levels and 1,000,000 parts, counting every reference. For text, the number of dashes is estimated. No flag raises these yet.
- **Shapes wider than 200,000 pixels on the screen** are drawn with less exact curves, so that they cannot fill the memory.
- **Damaged files are refused:** JPEGs without an end, and fonts that lack a table needed for drawing.
- **A crash inside a drawing library is an error, not the end of the program.** For this, release builds unwind instead of aborting. A stack overflow or full memory still ends it; the limits above are there for those.
- **`fit contain`** leaves the space beside a photo empty. Before, it was filled with the photo's edge pixels.
- **Fields:** `image`, `model` and `font` in front of a name make it a file field, not the ending of its text. A change sent from a page that shows another project is refused. In `preview`, a typed value gives way when its own line changes in the file.
- **Limit, kept:** the start page's letters (Inter) have no Hindi and no emoji. The message says to add a font. Shipping more fonts would make the program larger.
- **Open:** a very long headline (about 250 letters) runs out of the picture without a warning. MP4 on Windows was refused at 32x32 and above 172 fps on machine A; the message now says what to change.

## 2027-01-01: `batch`, `inspect` and the MCP server (M3, second part, Windows)

- **`chitrak batch FILE --data people.csv`** makes one output per row. The first row names `let` lines. An unknown column is an error, unless the output is named after it; an empty cell keeps the scene's value. Every row is checked before the first output is made, and nothing that the batch reads is overwritten. Tables may use commas, semicolons or tabs, in UTF-8. The table reader is our own (about 120 lines), so no new library.
- **Speed on machine A, one run each:** 100 name tags as PNG in 1.9 s; five 3D videos (180 frames, 640x360, Draft) in 8.2 s, with the graphics card opened once.
- **`chitrak mcp --root FOLDER`** has the brief's four tools: `check`, `render`, `inspect`, `reference`. Their definitions are 2,127 bytes; the limit is 1,500 tokens, counted as at least 3 bytes each.
- **Files:** the server reads and writes only below `--root`, with links resolved. It writes only `.scene`, `.mp4` and `.png`. It never replaces an output that it did not make since it started, and keeps an earlier scene of somebody else as `NAME.before.scene`.
- **`check` can save a scene** (`text`), because some assistants cannot write files themselves.
- **The report** compares 24 moments. A text is judged only while it stands still, at its clearest moment, so that fades, slides and masks raise no alarm. Contrast is measured in the picture, with and without the texts; outlines and shadows of letters are not counted. Texts inside a 3D world are only checked for being in view.
- **Tried on the 6 templates and 18 approved scenes:** one false alarm (a masked title), fixed with a test. It found the price in the product template at 2.9 to 1; the colour is darker now. Approved scenes with low contrast were left alone (08, 11 and 12).
- **Libraries:** `rmcp` 3.17.1 (named in the brief) without its web parts, and `tokio`, which it runs on and brings along. The program is now about 25 MB, 12.6 MB zipped (G1 allows 25 compressed).
- Pictures of a folder render are written under another name first, like videos.
- Not tested: a real assistant (G8: 20 tasks), Claude Desktop or other clients, long renders beyond a client's own time limit.

## 2027-01-01: the Windows download (M3, version 0.1.0, not published)

- **`python packaging/package.py`** builds `out/release`: a zip (program, short guide, licences, uninstaller), its SHA-256 file and `install.ps1`, then tests them. No packaging tool is needed.
- **G1 on Windows: 12.6 MB** compressed; the limit is 25.
- **Two ways in:** extract the zip and double-click `chitrak.exe`, or one PowerShell command. The installer needs no administrator. It adds the program folder, the `chitrak` command, a Start menu entry and an entry under Settings > Apps, each undone by the uninstaller. Videos and projects stay.
- **The checksum is written into `install.ps1`** and checked before anything is opened. It protects against damaged or swapped downloads, not against somebody who can change both files; build attestations on GitHub are for that.
- **Personal paths:** the ordinary release build held the name of the Windows account 851 times, in Rust's error messages. The packaged build replaces those paths, and the packager stops if the name is still inside. Never give away `target/release/chitrak.exe`.
- **Icon and version details** come from a small `build.rs`, which writes the resource file itself.
- **Licences:** `LIBRARIES.txt` has the licence texts of all 221 libraries. Two came without a text and are used under Apache-2.0.
- **Tested on A:** install, first video with an empty profile, update while running, uninstall, changed download, folder of other files, one command from a local web address; in a separate folder, menu and registry key. Windows Defender found nothing.
- **Not tested:** a real new Windows account, another PC, a download from GitHub, the blue SmartScreen warning, Smart App Control.
- The program is unsigned. A certificate costs money and needs the owner's approval.

## 2027-01-01: README and guide (M3, not published)

- **README and seven pages** in `docs`: first video, scenes, 3D, tables, assistants, help and limits, speed. The language pages are unchanged.
- **`python docs/build.py`** follows the pages as a reader does: it runs their commands with the packaged program in an empty folder, compares messages, pictures and numbers, and checks links between pages. `--write` renews pictures and numbers. Blocks it cannot run carry the reason in a comment.
- **Benchmark numbers come from `bench/results/versus-remotion-a.json`** (brief 7.2.6), with the lost result (file size of the moving words) in the same table. The check is not in CI, which is started by hand.
- **The README says what is not tested:** AMD, other PCs, Windows 10, a real assistant.
- The start page pictures are made by `node bench/page.mjs guide`. `speed-clips.jpg` and `speed-close-up.jpg` were cut from the pictures of the M1 comparison.
- The install line and the releases page work only once the repository is public and has a release.

## 2027-01-01: How the assistant test (G8) is done, fixed before the first run

- **20 tasks in `suites/agent/tasks.py`**, in the words of an ordinary user: 11 flat, 4 in 3D, a repair, a change, a table title, a reveal and a three-part video. Each has assertions about the pictures, the sizes and the words.
- **The judge was tested first:** it accepts a sample solution for each task and refuses an almost empty scene (`run.py --samples`).
- **Claude gets chitrak's four tools and nothing else**, through Claude Code without the owner's settings. It never sees the assertions.
- **An attempt** is one scene saved with `check`. "By attempt 3" judges the third scene, or the last if there were fewer. Each task runs once.
- If the judge turns out to be wrong about a scene, the correction and the result before it are both reported.

## 2027-01-01: Claude did the 20 tasks (G8 met on machine A)

- **Claude Sonnet 5.6** (`claude-sonnet-5-6`) in Claude Code 2.1.358, chitrak's four tools only. **First run: 19 of 20 (95%) valid on attempt 1, and 19 of 20 (95%) by attempt 3.** Targets: 85% and 95%. Raw results: `bench/results/agents-a.json`.
- **The miss was chitrak's fault:** `inspect` gave the mistakes of a broken scene but not its text, so Claude had to write the scene again and chose another orange. Now the text comes with the mistakes. `check` also names the backup it made (`kept`); before, Claude told the user that there was none. Both have a test.
- **Second run with the corrected program: 20 of 20.** Tasks and judge were not changed between the runs.
- All 40 results were also looked at; the judge agreed with the eye each time.
- Tool definitions: 2,195 bytes, below 1,500 tokens.
- **Limits of this test:** one model, one run per state, tasks written by us, short descriptions. With 20 tasks, one task is 5%. Weaker models, Claude Desktop and other assistants are not tested. The connect commands in `docs/assistants.md` were not run; the test gave Claude Code the same settings in a file.

## 2027-01-01: Release pages, and a fresh copy

- **History scan:** all 592 files and commits of the 39 versions so far, searched as raw bytes: no keys, no passwords, no e-mail address but those of Claude's attribution and a font's author, no Windows account name, no private planning file. Author and committer are `chitrak <noreply@localhost>` throughout. Text inside compressed pictures was not read.
- **A fresh copy failed 2 of 189 tests**, because two things were only on the first PC. `hall.glb` and the 24 exact clip pictures (19 MB, our own work, textures CC0) are now in Git. Both tests pass in the fresh copy.
- **Security and conduct reports** go through GitHub's private reporting form, so that no e-mail address is published. It has to be switched on when the repository becomes public.
- **Code of conduct:** our own short text, not the Contributor Covenant.
- **Device reports** use `chitrak doctor --json`, which holds no name of a person, account or folder.
- Left of the release checklist: name check, a new Windows account, build attestations on GitHub, the owner's written yes. macOS and Linux programs are set aside by the owner.

## 2027-01-01: The name chitrak

- **Free** (looked up, nothing registered): crates.io, npm, PyPI, winget (folder `Chitrak`), Chocolatey, Scoop Main, Homebrew.
- **GitHub:** the account name `chitrak` is taken by an unused-looking account (since 2015, no public repositories). That does not matter for a repository under the owner's account. Of other repositories called exactly chitrak, the most visible is a walking robot (`marsiitr/chitrak`, 2 stars).
- **Web addresses:** chitrak.com is taken (since 2004). chitrak.dev, .app and .io were not registered; .org had no registry entry, and .video did not resolve.
- **Web search:** no video or graphics software with this name. Several Indian design firms have similar names (Chitrakaksh, Chitrakaya).
- **Meaning:** a Sanskrit and Hindi word, best known as a medicinal plant (Plumbago zeylanica); also cheetah. Not the word for painter, which is chitrakar. Web searches will show the plant first.
- **Not checked:** trademark registers themselves. A web search found no such mark, which proves little.
- **Kept:** chitrak, as the owner asked. Names stay free only until somebody takes them.

## 2027-01-01: Rules of the people test (G9), fixed before anybody took part

- **Target unchanged:** at least 4 of 5 people who do not code finish within 10 minutes, with the start page alone, no terminal, no help.
- **Finished** means: they have watched their own video, with another model than the template's and with their own words. Any hint counts as help, and as not passed. Everybody who starts counts.
- **"Their own model"** is one of three they pick (avocado, radio, lantern; CC0) or a `.glb` of their own, because most people who do not code have none. This is easier than finding a model, and the report will say so.
- **The time starts** when they see the start page. Unpacking and the Windows warning are noted separately.
- **The task sheet** says what to make, not how. It names no template and no button.
- **Found while trying the task:** on a 1366 × 650 page, the button that makes the video was out of sight for 5 of 6 templates. The picture now leaves room for it. `node bench/page.mjs people` checks this.
- **The PC's own part:** 26 to 31 s for the final video on the RTX 2060, 275 s on Intel UHD (draft: 27 s), machine A.

## 2027-01-01: `report` tests a PC and writes one page

- **One HTML file** with all pictures inside and the same facts as JSON. It can be read by anybody, compared by a program, and dropped into a GitHub form.
- **What it does:** everything `doctor` does; five 2D templates; the 3D template twice on every device; short videos in 1920 × 1080. Each picture is drawn by a new process, so a driver that crashes or freezes becomes a line in the report.
- **Passed** means: every picture is close to the one built into chitrak, the second 3D picture is byte-identical to the first, all videos were made, and no driver in use crashed. Exit code 4 otherwise.
- **Close** means a mean difference of at most 1 of 255 levels, and at most 8 in the worst square of 32 pixels. Measured on A: 0 on the RTX 2060 (the right pictures came from it), 0.03 and 0.13 on Intel UHD, 0.04 and 0.25 on the processor. A test makes sure that a missing price, a shift of two pixels and a picture a tenth darker fail. This is no FLIP and does not replace G6; the pictures in the report can be compared with FLIP later.
- **Privacy:** Windows version, processor, graphics cards and drivers. The names of the user's own, temporary and current folders are cut out of error texts. A test looks for the account name and the PC's name.
- **Time on A:** 87 s with three devices.
