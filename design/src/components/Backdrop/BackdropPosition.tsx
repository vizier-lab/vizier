import { useRef, type KeyboardEvent, type PointerEvent } from "react";
import { BackdropLayer, type BackdropSpec } from "./BackdropLayer";
import { dragged, type Position } from "./picture";
import { useBackdropColors } from "./useBackdropColors";

export type BackdropPositionProps = {
  spec: Extract<BackdropSpec, { picture: unknown }>;
  onChange: (position: Position) => void;
};

/** One arrow key press. */
const STEP = 0.05;
const KEYS: Record<string, Position> = {
  ArrowLeft: { x: -STEP, y: 0 },
  ArrowRight: { x: STEP, y: 0 },
  ArrowUp: { x: 0, y: -STEP },
  ArrowDown: { x: 0, y: STEP },
};
const hold = (v: number) => Math.min(1, Math.max(0, v));

/** Home in miniature over the person's picture: drag it, or use the arrow keys, to choose what stays in view. */
export function BackdropPosition({ spec, onChange }: BackdropPositionProps) {
  const box = useRef<HTMLDivElement>(null);
  const colors = useBackdropColors(box);
  const from = useRef<{ x: number; y: number; position: Position } | null>(null);
  const position = spec.position ?? { x: 0.5, y: 0.5 };
  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    from.current = { x: e.clientX, y: e.clientY, position };
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const start = from.current;
    if (!start) return;
    const size = { width: e.currentTarget.clientWidth, height: e.currentTarget.clientHeight };
    onChange(dragged(spec.picture, size, start.position, { x: e.clientX - start.x, y: e.clientY - start.y }));
  };
  const up = () => {
    from.current = null;
  };
  const key = (e: KeyboardEvent) => {
    const by = KEYS[e.key];
    if (!by) return;
    e.preventDefault();
    onChange({ x: hold(position.x + by.x), y: hold(position.y + by.y) });
  };
  return (
    <div
      ref={box}
      role="group"
      tabIndex={0}
      aria-label="What stays in view: drag, or use the arrow keys"
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onKeyDown={key}
      className="relative isolate h-112 w-180 shrink-0 cursor-grab touch-none overflow-hidden rounded-lg border border-border bg-panel active:cursor-grabbing"
    >
      {colors && <BackdropLayer spec={spec} colors={colors} />}
      <div aria-hidden className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-8">
        <span className="type-small-medium text-fg">Good evening</span>
        <span className="h-20 w-100 rounded-sm surface-lifted shadow-lift" />
      </div>
    </div>
  );
}
