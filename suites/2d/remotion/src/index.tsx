import { Composition, registerRoot } from "remotion";
import { CLIPS } from "./clips";

registerRoot(() => (
  <>
    {CLIPS.map(([id, component, seconds]) => (
      <Composition key={id} id={`clip-${id}`} component={component} width={1920} height={1080} fps={30} durationInFrames={seconds * 30} />
    ))}
  </>
));
