import { useEffect, useId, useMemo, useRef, useState } from "react";
import type { SceneId } from "./catalogue";
import { onBeat, sceneTime, useLessMotion } from "./clock";
import { scenePalette, type BackdropColors } from "./palette";
import { drawDots, playFrames, sampled, type Position } from "./picture";
import { drawScene, type SceneMemory } from "./scenes";
import { matrixValues, toneFor } from "./tone";

export type BackdropPicture = {
  /** An address the page can read back, such as a `blob:` one. */
  src: string;
  width: number;
  height: number;
  /** It is an animation. */
  moving?: boolean;
  /** The file itself, which an animation drawn in dots is read from. */
  file?: Blob;
};

/** What is behind a page: one of Vizier's own scenes, or a person's picture. */
export type BackdropSpec = {
  /** 0 to 100. */
  strength?: number;
  /** Off holds an animation still. It is still anyway when the device asks for less motion. */
  play?: boolean;
} & (
  | { scene: SceneId }
  | {
      picture: BackdropPicture;
      /** Drawn in dots, in the theme's greys, instead of its own colors. */
      dots?: boolean;
      /** Which part stays in view: 0 to 1 from the left and the top. */
      position?: Position;
    }
);

const CENTERED: Position = { x: 0.5, y: 0.5 };
/** About 30 frames a second, and what Life needs. */
const FRAME = 33;
const LIFE_FRAME = 80;

const FILL = "absolute inset-0 size-full";

/** Calls back with the element's size, now and whenever it changes. */
function onSize(el: HTMLElement, call: (box: { width: number; height: number }) => void) {
  const read = () => call({ width: el.clientWidth, height: el.clientHeight });
  read();
  if (typeof ResizeObserver === "undefined") return () => {};
  const observer = new ResizeObserver(read);
  observer.observe(el);
  return () => observer.disconnect();
}

export function SceneCanvas({ scene, colors, scale = 1, hush, play }: { scene: SceneId; colors: BackdropColors; scale?: number; hush?: boolean; play: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const memory = useRef<SceneMemory>({});
  const palette = useMemo(() => scenePalette(colors), [colors]);
  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const draw = () => drawScene(el, scene, { width: el.clientWidth, height: el.clientHeight, time: sceneTime(), palette, scale, hush, memory: memory.current });
    const unsize = onSize(el, draw);
    const stop = play ? onBeat(draw, scene === "colony" ? LIFE_FRAME : FRAME) : undefined;
    return () => {
      unsize();
      stop?.();
    };
  }, [scene, palette, scale, hush, play]);
  return <canvas ref={canvas} data-scene={scene} className={FILL} />;
}

/** The picture once it has loaded, so nothing is shown before it can be fitted to the theme. */
function useLoaded(src: string): HTMLImageElement | null {
  const [image, setImage] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    let live = true;
    setImage(null);
    const el = new Image();
    el.onload = () => live && setImage(el);
    el.src = src;
    return () => {
      live = false;
    };
  }, [src]);
  return image;
}

type PictureProps = { picture: BackdropPicture; position: Position; colors: BackdropColors; play: boolean };

/** In its own colors, its brightness fitted to the theme. */
function Toned({ picture, position, colors, play }: PictureProps) {
  const image = useLoaded(picture.src);
  const id = useId();
  const still = useRef<HTMLCanvasElement>(null);
  const samples = useMemo(() => (image ? sampled(image) : []), [image]);
  const tone = useMemo(() => toneFor(samples, colors, picture.moving), [samples, colors, picture.moving]);
  const held = !!picture.moving && !play;
  // An animation can't be paused, but a canvas takes only its first frame.
  useEffect(() => {
    const el = still.current;
    if (!held || !image || !el) return;
    el.width = picture.width;
    el.height = picture.height;
    el.getContext("2d")?.drawImage(image, 0, 0, picture.width, picture.height);
  }, [held, image, picture.width, picture.height]);
  if (!image) return null;
  const style = { filter: `url(#${id})`, objectPosition: `${position.x * 100}% ${position.y * 100}%` };
  return (
    <>
      <svg className="absolute size-0">
        <filter id={id} colorInterpolationFilters="sRGB" x="0" y="0" width="100%" height="100%">
          <feComponentTransfer>
            <feFuncR type="gamma" exponent={tone.gamma} />
            <feFuncG type="gamma" exponent={tone.gamma} />
            <feFuncB type="gamma" exponent={tone.gamma} />
          </feComponentTransfer>
          <feColorMatrix type="matrix" values={matrixValues(tone)} />
        </filter>
      </svg>
      {held ? (
        <canvas ref={still} className={`${FILL} object-cover`} style={style} />
      ) : (
        <img src={picture.src} alt="" draggable={false} className={`${FILL} object-cover`} style={style} />
      )}
    </>
  );
}

function Dotted({ picture, position, colors, play, reading }: PictureProps & { reading: boolean }) {
  const image = useLoaded(picture.src);
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height, moving, file } = picture;
  const { x, y } = position;
  useEffect(() => {
    const el = canvas.current;
    if (!el || !image) return;
    const draw = (frame: CanvasImageSource) =>
      drawDots(el, frame, { width, height }, { width: el.clientWidth, height: el.clientHeight }, { position: { x, y }, colors, reading });
    const unsize = onSize(el, () => draw(image));
    const stop = moving && play && file ? playFrames(file, draw) : undefined;
    return () => {
      unsize();
      stop?.();
    };
  }, [image, width, height, moving, file, x, y, colors, play, reading]);
  return <canvas ref={canvas} className={FILL} />;
}

export type BackdropLayerProps = {
  spec: BackdropSpec;
  colors: BackdropColors;
  /** 1 on a page; smaller on a phone. */
  scale?: number;
  /** See `SceneFrame.hush`. */
  hush?: boolean;
  /** Behind a conversation, where there is more to read. */
  reading?: boolean;
};

/** The background itself, filling its parent. Decoration: hidden from assistive technology. */
export function BackdropLayer({ spec, colors, scale, hush, reading = false }: BackdropLayerProps) {
  const less = useLessMotion();
  const play = spec.play !== false && !less;
  const veil = (1 - (spec.strength ?? 100) / 100) * 0.9;
  return (
    <div aria-hidden className="pointer-events-none absolute inset-0 overflow-hidden bg-panel">
      {"scene" in spec ? (
        <SceneCanvas scene={spec.scene} colors={colors} scale={scale} hush={hush} play={play} />
      ) : spec.dots ? (
        <Dotted picture={spec.picture} position={spec.position ?? CENTERED} colors={colors} play={play} reading={reading} />
      ) : (
        <Toned picture={spec.picture} position={spec.position ?? CENTERED} colors={colors} play={play} />
      )}
      {veil > 0 && <div className="absolute inset-0 bg-panel" style={{ opacity: veil }} />}
    </div>
  );
}
