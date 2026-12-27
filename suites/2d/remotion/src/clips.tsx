import type { FC } from "react";
import { Img, staticFile } from "remotion";
import data from "../../data.json";
import { BLUE, Back, Box, CREAM, GOLD, INK, ORANGE, ROSE, TEAL, Text, inOut, keys, linear, out, useSeconds } from "./kit";

const photo = (n: number) => staticFile(`images/photo-${String(n % 24).padStart(2, "0")}.jpg`);

const TitleCard: FC = () => {
  const t = useSeconds();
  const leave = keys(t, [[4.5, 1], [5, 0]], inOut);
  return (
    <Back>
      <Text x={960} y={keys(t, [[0.2, 540], [1, 480]])} size={160} weight={700} anchor="center" opacity={keys(t, [[0.2, 0], [1, 1]]) * leave}>Fresh Press</Text>
      <Box x={960 - keys(t, [[0.7, 0], [1.6, 240]], inOut)} y={596} w={keys(t, [[0.7, 0], [1.6, 480]], inOut)} h={8} fill={ORANGE} opacity={leave} />
      <Text x={960} y={670} size={48} anchor="center" opacity={keys(t, [[1.2, 0], [2, 1]]) * leave}>Cold brew, made slowly</Text>
    </Back>
  );
};

const LowerThird: FC = () => {
  const t = useSeconds();
  const x = keys(t, [[0.3, -900], [1.1, 120], [3.2, 120], [3.8, -900]], inOut);
  return (
    <Back>
      <Img src={photo(3)} style={{ position: "absolute", width: 1920, height: 1080 }} />
      <Box x={x} y={800} w={760} h={150} fill="rgba(16,20,24,0.88)" r={12} />
      <Box x={x} y={800} w={14} h={150} fill={ORANGE} />
      <Text x={x + 50} y={852} size={54} weight={700}>Amara Okafor</Text>
      <Text x={x + 50} y={910} size={32} fill={GOLD}>Head roaster, Lagos</Text>
    </Back>
  );
};

const BARS: [string, number][] = [["Jan", 42], ["Feb", 55], ["Mar", 48], ["Apr", 67], ["May", 74], ["Jun", 91], ["Jul", 86], ["Aug", 100]];
const BarChart: FC = () => {
  const t = useSeconds();
  return (
    <Back fill={CREAM}>
      <Text x={200} y={130} size={64} weight={700} fill={INK}>Cups sold per month</Text>
      {[0, 25, 50, 75, 100].map((v) => (
        <div key={v}>
          <Box x={200} y={920 - v * 6.4} w={1520} h={2} fill="#10141826" />
          <Text x={180} y={920 - v * 6.4} size={26} fill={INK} anchor="right">{v}</Text>
        </div>
      ))}
      {BARS.map(([month, v], i) => {
        const start = 0.3 + i * 0.12, h = keys(t, [[start, 0], [start + 0.9, v * 6.4]]);
        return (
          <div key={month}>
            <Box x={250 + i * 185} y={920 - h} w={120} h={h} fill={i === 7 ? ORANGE : TEAL} />
            <Text x={310 + i * 185} y={960} size={30} fill={INK} anchor="center">{month}</Text>
            <Text x={310 + i * 185} y={892 - v * 6.4} size={34} weight={700} fill={INK} anchor="center" opacity={keys(t, [[start + 0.8, 0], [start + 1.1, 1]])}>{v}</Text>
          </div>
        );
      })}
    </Back>
  );
};

const MovingShapes: FC = () => {
  const p = inOut(Math.min(useSeconds() / 5, 1));
  return (
    <Back>
      <svg width={1920} height={1080} style={{ position: "absolute" }}>
        {data.shapes.map((s, i) => {
          const at = [0, 1].map((k) => s.from[k] + (s.to[k] - s.from[k]) * p), h = s.size / 2;
          return (
            <g key={i} transform={`translate(${at[0]} ${at[1]}) rotate(${s.turn * p})`} fill={s.fill} opacity={s.opacity}>
              {s.kind === "circle" ? <circle r={h} /> : s.kind === "box" ? <rect x={-h} y={-h} width={s.size} height={s.size} rx={s.size / 8} />
                : <path d={`M0 ${-h}L${h} ${h}H${-h}Z`} />}
            </g>
          );
        })}
      </svg>
    </Back>
  );
};

const MovingWords: FC = () => {
  const p = useSeconds() / 5;
  return (
    <Back>
      {data.words.map((w, i) => (
        <Text key={i} x={w.from[0] + w.move[0] * p} y={w.from[1] + w.move[1] * p} size={w.size} weight={w.weight} fill={w.fill} anchor="center">{w.text}</Text>
      ))}
    </Back>
  );
};

const LogoReveal: FC = () => {
  const t = useSeconds();
  const s = keys(t, [[0.2, 0.6], [1.4, 1]]);
  return (
    <Back fill={CREAM}>
      <div style={{ position: "absolute", left: 660, top: 130, width: 600, height: 600, transform: `scale(${s}) rotate(${keys(t, [[0.2, -30], [1.4, 0]])}deg)`,
        clipPath: `circle(${keys(t, [[0.2, 0], [1.4, 300]], inOut)}px at 300px 300px)` }}>
        <Img src={staticFile("images/logo.svg")} style={{ width: 600, height: 600 }} />
      </div>
      <Text x={960} y={keys(t, [[1.3, 900], [2.1, 860]])} size={96} weight={700} fill={INK} anchor="center" opacity={keys(t, [[1.3, 0], [2.1, 1]])}>Fresh Press</Text>
    </Back>
  );
};

const ImageWall: FC = () => {
  const t = useSeconds();
  const zoom = keys(t, [[0, 1.7], [5, 1]], inOut);
  return (
    <Back>
      <div style={{ position: "absolute", width: 1920, height: 1080, transform: `translate(${keys(t, [[0, 420], [5, 0]], inOut)}px, ${keys(t, [[0, 240], [5, 0]], inOut)}px) scale(${zoom})` }}>
        {Array.from({ length: 24 }, (_, i) => (
          <Img key={i} src={photo(i)} style={{ position: "absolute", left: 12 + (i % 6) * 317, top: 102 + Math.floor(i / 6) * 220, width: 304, height: 208,
            objectFit: "cover", borderRadius: 14, opacity: keys(t, [[i * 0.04, 0], [i * 0.04 + 0.5, 1]]) }} />
        ))}
      </div>
    </Back>
  );
};

const MaskWipe: FC = () => {
  const t = useSeconds();
  const edge = keys(t, [[0.5, -300], [3, 1920]], inOut);
  const mask = `linear-gradient(90deg, #000 ${edge}px, transparent ${edge + 300}px)`;
  return (
    <Back>
      <Img src={photo(7)} style={{ position: "absolute", width: 1920, height: 1080 }} />
      <div style={{ position: "absolute", width: 1920, height: 1080, background: `linear-gradient(135deg, ${ORANGE}, ${ROSE} 50%, ${BLUE})`, maskImage: mask }}>
        <Text x={960} y={540} size={220} weight={800} anchor="center" fill="transparent"
          style={{ backgroundImage: `linear-gradient(90deg, ${CREAM}, ${GOLD})`, backgroundClip: "text" }}>New season</Text>
      </div>
    </Back>
  );
};

const ShadowsBlur: FC = () => {
  const t = useSeconds();
  const blobs: [number, number, number, string][] = [[380, 300, 420, ORANGE], [1500, 260, 500, TEAL], [1000, 880, 460, ROSE]];
  return (
    <Back>
      {blobs.map(([x, y, d, fill], i) => (
        <Box key={i} x={x - d / 2 + keys(t, [[0, -120], [5, 120]], inOut) * (i % 2 ? -1 : 1)} y={y - d / 2} w={d} h={d} r={d / 2} fill={fill} style={{ filter: "blur(80px)" }} />
      ))}
      {Array.from({ length: 6 }, (_, i) => {
        const up = keys(t, [[0.2 + i * 0.12, 80], [1.2 + i * 0.12, 0]]);
        return (
          <Box key={i} x={210 + (i % 3) * 520} y={190 + Math.floor(i / 3) * 370 + up} w={460} h={310} r={24} fill={CREAM} opacity={keys(t, [[0.2 + i * 0.12, 0], [1.2 + i * 0.12, 1]])}
            style={{ boxShadow: "0 24px 48px rgba(0,0,0,0.45)", filter: i === 4 ? `blur(${keys(t, [[2, 0], [3, 16], [4, 0]], inOut)}px)` : undefined }}>
            <Box x={32} y={32} w={396} h={170} r={14} fill={[ORANGE, TEAL, GOLD, BLUE, ROSE, INK][i]} />
            <Text x={32} y={252} size={40} weight={700} fill={INK}>{["Bloom", "Pour", "Steep", "Press", "Chill", "Serve"][i]}</Text>
          </Box>
        );
      })}
    </Back>
  );
};

const TwoScripts: FC = () => {
  const t = useSeconds();
  return (
    <Back fill="#1B1330">
      <Text x={960} y={keys(t, [[0.2, 420], [1.1, 370]])} size={130} weight={700} font="Deva" anchor="center" opacity={keys(t, [[0.2, 0], [1.1, 1]])}>ताज़ी कॉफ़ी, हर सुबह</Text>
      <Box x={660} y={522} w={600} h={6} fill={ORANGE} style={{ transform: `scaleX(${keys(t, [[0.8, 0], [1.6, 1]], inOut)})` }} />
      <Text x={960} y={keys(t, [[1.2, 740], [2.1, 690]])} size={130} weight={700} font="Arab" dir="rtl" anchor="center" fill={GOLD} opacity={keys(t, [[1.2, 0], [2.1, 1]])}>قهوة طازجة كل صباح</Text>
      <Text x={960} y={900} size={36} anchor="center" opacity={keys(t, [[2.2, 0], [3, 0.8]])}>Fresh coffee, every morning</Text>
    </Back>
  );
};

const Overlay: FC = () => {
  const t = useSeconds();
  return (
    <div>
      <Box x={1590} y={70} w={250} h={92} r={46} fill={ORANGE} opacity={keys(t, [[0.2, 0], [0.7, 1]])} style={{ boxShadow: "0 12px 32px rgba(0,0,0,0.5)" }} />
      <Box x={1624} y={104} w={24} h={24} r={12} fill="#FFFFFF" opacity={keys(t, [[0.5, 1], [1, 0.2], [1.5, 1], [2, 0.2], [2.5, 1], [3, 0.2], [3.5, 1]], inOut)} />
      <Text x={1664} y={116} size={40} weight={700} fill="#FFFFFF" opacity={keys(t, [[0.2, 0], [0.7, 1]])}>ON AIR</Text>
      <Box x={120} y={keys(t, [[0.4, 1100], [1.2, 790]])} w={1680} h={200} r={28} fill="rgba(16,20,24,0.55)" />
      <Text x={170} y={keys(t, [[0.4, 1200], [1.2, 890]])} size={60} weight={700}>Drop this over any footage</Text>
    </div>
  );
};

const PARTS: [string, string, string][] = [
  ["Pick", "Ripe cherries, chosen by hand", ORANGE], ["Wash", "Clean water, twelve hours", TEAL], ["Dry", "Ten days of mountain sun", GOLD],
  ["Roast", "Eleven minutes, never rushed", ROSE], ["Rest", "Three quiet days", BLUE], ["Pour", "Your cup is ready", ORANGE],
];
const SixtySeconds: FC = () => {
  const t = useSeconds();
  const n = Math.min(Math.floor(t / 10), 5), s = t - n * 10;
  const [head, body, fill] = PARTS[n];
  const show = keys(s, [[0, 0], [0.6, 1], [9.4, 1], [10, 0]], inOut);
  return (
    <Back>
      <Img src={photo(n * 4)} style={{ position: "absolute", left: 960, top: 0, width: 960, height: 1080, objectFit: "cover", opacity: show,
        transform: `scale(${keys(s, [[0, 1], [10, 1.08]], linear)})` }} />
      <Box x={0} y={0} w={960} h={1080} fill={INK} />
      <Text x={120} y={300} size={44} weight={700} fill={fill} opacity={show}>{`Step ${n + 1} of 6`}</Text>
      <Text x={120} y={keys(s, [[0.1, 500], [0.9, 450]], out)} size={170} weight={700} opacity={show}>{head}</Text>
      <Text x={120} y={610} size={46} opacity={show * keys(s, [[0.5, 0], [1.2, 1]])}>{body}</Text>
      <Box x={0} y={1064} w={(1920 * t) / 60} h={16} fill={ORANGE} />
    </Back>
  );
};

export const CLIPS: [string, FC, number][] = [
  ["01-title-card", TitleCard, 5], ["02-lower-third", LowerThird, 4], ["03-bar-chart", BarChart, 4], ["04-moving-shapes", MovingShapes, 5],
  ["05-moving-words", MovingWords, 5], ["06-logo-reveal", LogoReveal, 4], ["07-image-wall", ImageWall, 5], ["08-mask-wipe", MaskWipe, 4],
  ["09-shadows-blur", ShadowsBlur, 5], ["10-two-scripts", TwoScripts, 5], ["11-overlay", Overlay, 4], ["12-sixty-seconds", SixtySeconds, 60],
];
