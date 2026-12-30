import { useEffect, useRef } from "react";
import { cx } from "../../lib/cx";

/** Between two dots, how far the light reaches, and a dot's radius unlit and what light adds. In px. */
const PITCH = 12;
const REACH = 95;
const DOT = 1.4;
const GROW = 2;

/** A field of dots, lit around where the files are held. Drawn only when they move: nothing loops. */
export function DropField({ className }: { className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const el = canvas.current;
    const host = el?.parentElement;
    const pen = el?.getContext("2d");
    if (!el || !host || !pen) return;
    let at: { x: number; y: number } | null = null;
    let frame = 0;
    const draw = () => {
      frame = 0;
      const { clientWidth: w, clientHeight: h } = el;
      const scale = window.devicePixelRatio || 1;
      el.width = Math.round(w * scale);
      el.height = Math.round(h * scale);
      pen.scale(scale, scale);
      const look = getComputedStyle(el);
      const [lit, unlit] = [look.color, look.getPropertyValue("--vz-unlit")];
      const dot = (x: number, y: number, r: number, fill: string, alpha: number) => {
        pen.globalAlpha = alpha;
        pen.fillStyle = fill;
        pen.beginPath();
        pen.arc(x, y, r, 0, Math.PI * 2);
        pen.fill();
      };
      for (let x = (w % PITCH) / 2; x <= w; x += PITCH)
        for (let y = (h % PITCH) / 2; y <= h; y += PITCH) {
          dot(x, y, DOT, unlit, 1);
          const near = at ? 1 - Math.hypot(x - at.x, y - at.y) / REACH : 0;
          if (near > 0) dot(x, y, DOT + near * GROW, lit, near);
        }
    };
    const soon = () => (frame ||= requestAnimationFrame(draw));
    const move = (e: DragEvent) => {
      const box = el.getBoundingClientRect();
      at = { x: e.clientX - box.left, y: e.clientY - box.top };
      soon();
    };
    soon();
    host.addEventListener("dragover", move);
    const resized = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(soon);
    resized?.observe(el);
    return () => {
      cancelAnimationFrame(frame);
      host.removeEventListener("dragover", move);
      resized?.disconnect();
    };
  }, []);
  return <canvas ref={canvas} aria-hidden className={cx("pointer-events-none absolute inset-0 size-full text-fg", className)} />;
}
