# Help and limits

## Windows shows a blue warning

"Windows protected your PC" appears because chitrak is not signed with a paid certificate. If you got it from [its own page](https://github.com/divya-abhishek/chitrak/releases), choose **More info**, then **Run anyway**.

If there is no such button, **Smart App Control** may be blocking it. It stops all programs it does not know, and has no exception for a single one. Then chitrak cannot run on that PC.

You can compare the download with the `.sha256` file next to it:

<!-- not tested here: needs the download -->
```powershell
Get-FileHash chitrak-0.1.0-windows-x64.zip
```

## The font has no letter for ...

The font that comes with the templates has Latin, Greek and Cyrillic letters. For Hindi, Arabic, Chinese, emoji and others, add a font that has them, for example from [Noto](https://fonts.google.com/noto). On the page, drop it on **Letters**. In a scene, copy it into the folder and write `font "its-name.ttf"`.

## The page does not open

Look at the black window: it shows an address that starts with `http://127.0.0.1`. Copy the whole address into your browser. If the window closed, open chitrak again and use the new page.

## The video looks grainy

It was made in Draft. Choose **Final**, or leave out `--quality draft`.

## 3D is slow

Check which graphics card is used:

```powershell
chitrak doctor
```

Then try Draft, a smaller `--size`, or less glass. On a laptop, plug in the charger.

## Known limits

**Video**
- No sound.
- Existing videos cannot be placed in a scene. Make see-through pictures instead, and lay them over your video in a video editor.
- MP4 cannot be see-through. Give `-o` a folder name to get see-through pictures.
- Clips full of small, fast moving things make large files.
- At most 10 minutes long.

**2D**
- SVG drawings with text, embedded pictures or filters are refused with an explanation. Turn text into paths in your drawing program first.
- A long line of text runs out of the picture without a warning, unless you use `wrap`.

**3D**
- Light does not bounce between objects, so rooms look too dark.
- Glass balls do not turn the view upside down, and coloured glass throws grey shadows.
- Large glass is slow to draw.
- Strongly blurred shiny metal can look speckled.
- Colour versions stored inside a model cannot be chosen.

**Computers**
- Windows only for now. [What has been tested](../README.md#tested-on)

## Test your PC

<!-- not tested here: takes minutes. crates/chitrak/tests/report.rs tests it -->
```powershell
chitrak report
```

This draws pictures on every graphics card, makes short videos, and writes the page `chitrak-report.html`. Close games first; it takes a few minutes. The page shows your pictures beside the right ones. It names your Windows version, processor and graphics cards, but no person, folder or file. chitrak sends it nowhere.

## Nothing here helps

Describe it [in an issue](https://github.com/divya-abhishek/chitrak/issues/new/choose). Issues are public, so leave out private files and names.

## Remove chitrak

Open Settings, Apps, find **chitrak** and choose **Uninstall**. If you only extracted the `.zip`, delete that folder. Your videos and projects stay in `Videos\chitrak`.
