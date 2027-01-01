# Help with chitrak

You do not have to program to help:

- **Tell us how it runs on your PC.** chitrak was tested on one laptop. [Fill in this form](https://github.com/divya-abhishek/chitrak/issues/new?template=device.yml), also when all is well.
- **Report what goes wrong**, or where the [guide](README.md#guides) lost you.
- **Say which video you could not make.**

Security problems go [here](SECURITY.md), not into an issue. Everybody follows the [code of conduct](CODE_OF_CONDUCT.md).

## Change the program

Please open an issue before you start something large, so that nobody works in vain.

You need Windows, [Rust](https://rustup.rs), the Microsoft C++ Build Tools, and Python 3.11 or newer.

<!-- not tested here: installs tools and downloads files. The tests themselves passed in a fresh copy on 2027-01-01 -->
```powershell
pip install numpy Pillow opencv-python==4.11.0.86
cargo install cargo-deny
python suites/fetch.py
python suites/2d/make_data.py
powershell -ExecutionPolicy Bypass -File check.ps1
```

`fetch.py` downloads sample fonts and models and checks them. `check.ps1` runs formatting, lint, all tests, and the licence check.

| Folder | Holds |
|---|---|
| `crates/chitrak` | the commands, start page, templates, and server for assistants |
| `crates/chitrak-scene` | reading scenes, and messages about mistakes |
| `crates/chitrak-draw` | 2D: text, shapes, pictures |
| `crates/chitrak-model`, `chitrak-world` | 3D models, light and camera |
| `crates/chitrak-encode` | MP4 files |
| `suites` | the scenes for comparisons, and the tasks for assistants |
| `packaging` | the download for Windows |

[DECISIONS.md](DECISIONS.md) says why things are as they are, with measurements.

## Rules

1. **Test first.** New behaviour starts with a test that fails. No test is weakened or left out to make it pass.
2. **The same scene gives the same picture.** A frame depends only on the scene, its number and the quality.
3. **Say what is wrong.** A missing font, letter or feature is an error with a name and a fix, never a silent replacement.
4. **The scene language changes only after a discussion** in an issue.
5. **Measure before you claim.** Name the PC and the command, and show results that got worse too.
6. **Libraries** need an allowed licence, listed in `deny.toml`. Ask before you add one.
7. **Code from others** needs a fitting licence and a line in [THIRD_PARTY.md](THIRD_PARTY.md). Nothing may come from GPL programs such as Blender; its renderer Cycles is allowed, with credit.
8. **Help from AI is fine.** You answer for what you send: understand it and test it.

After changing a guide page, run `python docs/build.py`. It follows the pages as a reader would, and needs the program built by `python packaging/package.py`.

What you send in is under the [Apache License 2.0](LICENSE), like the rest.
