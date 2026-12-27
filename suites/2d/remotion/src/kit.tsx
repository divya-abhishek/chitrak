// Small helpers that mirror how the scene language works: every animated value
// is a list of (time in seconds, value) with one easing between neighbours.
import type { CSSProperties, FC, ReactNode } from "react";
import { AbsoluteFill, Easing, cancelRender, continueRender, delayRender, staticFile, useCurrentFrame, useVideoConfig } from "remotion";

export const INK = "#101418", ORANGE = "#FF5A00", CREAM = "#F4EFE6", TEAL = "#1FB5A8", GOLD = "#F2C14E", BLUE = "#5B7DB1", ROSE = "#D64570";

// The same cubic curves as CSS.
export const linear = (x: number) => x;
export const out = Easing.bezier(0.16, 1, 0.3, 1);
export const inOut = Easing.bezier(0.65, 0, 0.35, 1);

export const keys = (t: number, list: [number, number][], ease: (x: number) => number = out) => {
  if (t <= list[0][0]) return list[0][1];
  for (let i = 1; i < list.length; i++) {
    const [t0, a] = list[i - 1], [t1, b] = list[i];
    if (t < t1) return a + (b - a) * ease((t - t0) / (t1 - t0));
  }
  return list[list.length - 1][1];
};

export const useSeconds = () => useCurrentFrame() / useVideoConfig().fps;

const waiting = delayRender("fonts");
Promise.all(
  [["Inter", "Inter"], ["Deva", "NotoSansDevanagari"], ["Arab", "NotoSansArabic"]].map(async ([family, file]) => {
    const face = new FontFace(family, `url(${staticFile(`fonts/${file}.ttf`)})`, { weight: "100 900" });
    document.fonts.add(await face.load());
  }),
).then(() => continueRender(waiting), cancelRender);

type TextProps = {
  x: number; y: number; size: number; children: ReactNode; weight?: number; fill?: string;
  font?: string; anchor?: "left" | "center" | "right"; opacity?: number; style?: CSSProperties; dir?: "rtl";
};
// (x, y) is the middle of the line's height, at its left, centre or right.
export const Text: FC<TextProps> = ({ x, y, size, children, weight = 400, fill = CREAM, font = "Inter", anchor = "left", opacity = 1, style, dir }) => (
  <div dir={dir} style={{
    position: "absolute", left: x, top: y, fontFamily: font, fontSize: size, fontWeight: weight, color: fill, opacity,
    lineHeight: 1.2, whiteSpace: "pre", fontOpticalSizing: "none", fontVariationSettings: font === "Inter" ? '"opsz" 14' : undefined,
    transform: `translate(${{ left: 0, center: -50, right: -100 }[anchor]}%, -50%)`, ...style,
  }}>{children}</div>
);

export const Box: FC<{ x: number; y: number; w: number; h: number; fill?: string; r?: number; opacity?: number; style?: CSSProperties; children?: ReactNode }> =
  ({ x, y, w, h, fill, r = 0, opacity = 1, style, children }) => (
    <div style={{ position: "absolute", left: x, top: y, width: w, height: h, background: fill, borderRadius: r, opacity, ...style }}>{children}</div>
  );

export const Back: FC<{ fill?: string; children: ReactNode }> = ({ fill = INK, children }) => (
  <AbsoluteFill style={{ background: fill, overflow: "hidden" }}>{children}</AbsoluteFill>
);
