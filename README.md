# chitrak

Make videos on your own PC: titles, photos, and lit 3D models, together in one scene.
Fill in a template, or write a short text file. It needs no account and sends nothing.

![Five videos made with chitrak: a title, a turning toy car with its price, a photo with a caption, a logo, and an upright sale offer](docs/pictures/hero.png)

## Install (Windows 10 and 11)

Open PowerShell and paste this line. It needs no administrator.

<!-- not tested here: packaging/test_install.py runs the installer -->
```powershell
irm https://github.com/divya-abhishek/chitrak/releases/latest/download/install.ps1 | iex
```

Or download the `.zip` from the [releases page](https://github.com/divya-abhishek/chitrak/releases), extract it, and double-click `chitrak.exe`. Windows may show a blue warning, because the program is not signed: [what to do then](docs/help.md#windows-shows-a-blue-warning).

## Make your first video

Open **chitrak** from the Start menu. A page opens in your browser: choose a template, change the words, drop in your own photo or 3D model, and press **Render video**. [Step by step](docs/start.md)

Or turn a 3D model into a video with one command:

<!-- not tested here: docs/3d.md does the same with a model that everybody has -->
```powershell
chitrak render bottle.glb -o spin.mp4
```

## Or write it

A scene is a text file. This one is a title that slides up over a moving line:

<!-- not tested here: docs/scenes.md builds scenes like it -->
```
size 1920x1080  fps 30  length 4s
background #101418
font "Inter.ttf"

text "Fresh Press" size 160 weight 700 fill #F4EFE6 at 50%,480 anchor center
  y: 0.2s 540, 1s 480
box size 480x8 fill #FF5A00 at 50%,596 anchor top
  width: 0.7s 0, 1.6s 480
```

`chitrak preview title.scene` plays it and follows every change you save.

## Guides

| I want to | Read |
|---|---|
| make a video from a template | [Your first video](docs/start.md) |
| write my own scenes | [Write a scene](docs/scenes.md) |
| show a 3D model | [3D models](docs/3d.md) |
| make many videos from a table | [Many videos at once](docs/batch.md) |
| let Claude or another AI assistant do it | [AI assistants](docs/assistants.md) |
| solve a problem | [Help and limits](docs/help.md) |
| look up a word of the language | [2D](docs/language.md), [3D](docs/language-3d.md) |

## What it cannot do

- **No sound** yet, and it cannot place existing videos in a scene.
- **3D light does not bounce** between objects, so rooms look too dark.
- **No timeline editor.** The page changes words, colours and files; everything else is in the text file.

[All known limits](docs/help.md#known-limits)

## Tested on

| | |
|---|---|
| Windows 11, NVIDIA GeForce RTX 2060 | tested |
| Windows 11, Intel UHD Graphics (10th generation) | tested |
| Windows 11 without a graphics card | tested, slower in 3D |
| AMD graphics, other Windows PCs, Windows 10 | not tested yet |
| macOS, Linux | not ready |

All tests ran on one laptop. `chitrak report` tests your PC and writes one page about it. [Send it to us](https://github.com/divya-abhishek/chitrak/issues/new?template=device.yml)

## Speed

The time to make the same 12 videos with chitrak and with Remotion, a tool that turns web pages into video. [How this was measured, and picture quality](docs/speed.md)

<!-- numbers: readme -->

**chitrak was 5.9 times faster** in the middle of the 12 videos, from 2.1 to 8.1 times. Its file was larger for: moving words.

| Video | chitrak | Remotion | Times faster | chitrak file | Remotion file |
|---|---|---|---|---|---|
| Title card | 0.9 s | 7.0 s | 7.6 | 0.3 MB | 1.1 MB |
| Lower third | 1.9 s | 6.7 s | 3.5 | 0.2 MB | 4.5 MB |
| Bar chart | 0.8 s | 6.7 s | 8.1 | 0.1 MB | 0.4 MB |
| Moving shapes | 1.5 s | 7.0 s | 4.7 | 6.4 MB | 8.4 MB |
| Moving words | 1.6 s | 9.5 s | 5.8 | 29.6 MB | 10.3 MB |
| Logo reveal | 0.9 s | 6.7 s | 7.8 | 0.2 MB | 1.2 MB |
| Image wall | 1.4 s | 8.3 s | 6.0 | 2.4 MB | 8.6 MB |
| Mask wipe | 2.1 s | 6.9 s | 3.3 | 0.3 MB | 3.5 MB |
| Shadows blur | 3.0 s | 7.7 s | 2.6 | 0.9 MB | 2.9 MB |
| Two scripts | 0.9 s | 6.7 s | 7.3 | 0.4 MB | 1.8 MB |
| Overlay | 1.0 s | 6.6 s | 6.8 | 0.2 MB | 0.6 MB |
| Sixty seconds | 19.7 s | 41.7 s | 2.1 | 4.9 MB | 85.9 MB |

Remotion 4.0.551, chitrak at commit f8660da; 2026-12-31; Windows 11, Intel Core i7-10750H, NVIDIA GeForce RTX 2060, driver 610.47, plugged in.

<!-- end -->

3D speed has not been compared with other programs yet.

## Build it yourself

With [Rust](https://rustup.rs) and the Microsoft C++ Build Tools:

<!-- not tested here: packaging/package.py builds the same program -->
```powershell
cargo build --release -p chitrak
```

[How to run the tests and help](CONTRIBUTING.md) · [Changes](CHANGELOG.md) · [Security](SECURITY.md)

## Licence

[Apache License 2.0](LICENSE): free to use, also for work. [Parts made by others](THIRD_PARTY.md)
