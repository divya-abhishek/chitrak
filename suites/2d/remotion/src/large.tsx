// The approved clips, unchanged, laid out four times larger. Browsers round
// each line of text and each box to whole pixels; at this size the rounding is
// a quarter as large, so the shrunken pictures show where things really belong.
import { Composition, registerRoot } from "remotion";
import { CLIPS } from "./clips";

registerRoot(() => (
  <>
    {CLIPS.map(([id, Clip, seconds]) => {
      const Large = () => (
        <div style={{ position: "absolute", width: 1920, height: 1080, zoom: 4 }}>
          <Clip />
        </div>
      );
      return <Composition key={id} id={`clip-${id}`} component={Large} width={7680} height={4320} fps={30} durationInFrames={seconds * 30} />;
    })}
  </>
));
