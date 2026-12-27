import { useRef, useState, type ButtonHTMLAttributes } from "react";
import { PickTile } from "../ThemeTile/PickTile";
import { BackdropLayer, SceneCanvas, type BackdropPicture } from "./BackdropLayer";
import { useLessMotion } from "./clock";
import type { SceneId } from "./catalogue";
import { useBackdropColors } from "./useBackdropColors";

export type BackdropTileProps = {
  name: string;
  /** Neither this nor `picture` is no background: the plain page. */
  scene?: SceneId;
  picture?: BackdropPicture;
  selected?: boolean;
  /** Off holds it still even while selected. */
  play?: boolean;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "name">;

/** One background to pick, drawn small in the page's own theme. It moves while selected or under the pointer. */
export function BackdropTile({ name, scene, picture, selected, play = true, ...rest }: BackdropTileProps) {
  const box = useRef<HTMLSpanElement>(null);
  const colors = useBackdropColors(box);
  const less = useLessMotion();
  const [near, setNear] = useState(false);
  return (
    <PickTile
      name={name}
      selected={selected}
      onPointerEnter={() => setNear(true)}
      onPointerLeave={() => setNear(false)}
      onFocus={() => setNear(true)}
      onBlur={() => setNear(false)}
      {...rest}
    >
      <span ref={box} aria-hidden className="relative isolate block h-58 overflow-hidden rounded-sm border border-border bg-panel">
        {colors && scene && <SceneCanvas scene={scene} colors={colors} scale={0.34} play={!less && (near || (!!selected && play))} />}
        {colors && picture && <BackdropLayer spec={{ picture, play: near || (!!selected && play) }} colors={colors} />}
      </span>
    </PickTile>
  );
}
