import { cssOf, type Rgb } from "./color";
import { isLight, quieted, type BackdropColors } from "./palette";

export type Position = { x: number; y: number };

/** The part of a picture that covers a box, with the overflow shared out by `position` (0 to 1 each way). */
export function covering(width: number, height: number, box: { width: number; height: number }, position: Position) {
  const scale = Math.max(box.width / width, box.height / height);
  const [w, h] = [box.width / scale, box.height / scale];
  return { x: (width - w) * position.x, y: (height - h) * position.y, width: w, height: h };
}

/** Where a picture's position goes when it is dragged by so many px in a box. */
export function dragged(size: { width: number; height: number }, box: { width: number; height: number }, from: Position, by: Position): Position {
  const scale = Math.max(box.width / size.width, box.height / size.height);
  const move = (at: number, delta: number, spare: number) => (spare < 1 ? at : Math.min(1, Math.max(0, at - delta / spare)));
  return { x: move(from.x, by.x, size.width * scale - box.width), y: move(from.y, by.y, size.height * scale - box.height) };
}

const SAMPLE = { width: 80, height: 50 };

/** Colors from all over a picture. Empty when it can't be read. */
export function sampled(image: CanvasImageSource): Rgb[] {
  const canvas = document.createElement("canvas");
  canvas.width = SAMPLE.width;
  canvas.height = SAMPLE.height;
  const pen = canvas.getContext("2d", { willReadFrequently: true });
  if (!pen) return [];
  try {
    pen.drawImage(image, 0, 0, SAMPLE.width, SAMPLE.height);
    const { data } = pen.getImageData(0, 0, SAMPLE.width, SAMPLE.height);
    const out: Rgb[] = [];
    // What is see-through shows the page, which needs no fitting.
    for (let i = 0; i < data.length; i += 4) if (data[i + 3] > 8) out.push([data[i], data[i + 1], data[i + 2]]);
    return out;
  } catch {
    return [];
  }
}

/** The space between two dots: on a page, and in a small preview. */
const PITCH = 7;
const SMALL_PITCH = 4;

/** Draws a picture as dots in the theme's grey, larger where it is lighter on a dark page and where it is darker on a light one. */
export function drawDots(
  canvas: HTMLCanvasElement,
  image: CanvasImageSource,
  size: { width: number; height: number },
  box: { width: number; height: number },
  { position, colors, reading }: { position: Position; colors: BackdropColors; /** A conversation: smaller dots. */ reading: boolean },
) {
  const pen = canvas.getContext("2d");
  const { width, height } = box;
  if (!pen || width < 1 || height < 1) return;
  const density = Math.min(globalThis.devicePixelRatio || 1, 2);
  canvas.width = Math.round(width * density);
  canvas.height = Math.round(height * density);
  pen.setTransform(density, 0, 0, density, 0, 0);
  pen.fillStyle = cssOf(colors.panel);
  pen.fillRect(0, 0, width, height);

  const pitch = width < 250 ? SMALL_PITCH : PITCH;
  const [cols, rows] = [Math.ceil(width / pitch), Math.ceil(height / pitch)];
  const small = document.createElement("canvas");
  small.width = cols;
  small.height = rows;
  const from = covering(size.width, size.height, box, position);
  const shrink = small.getContext("2d", { willReadFrequently: true });
  if (!shrink) return;
  shrink.fillStyle = cssOf(colors.panel);
  shrink.fillRect(0, 0, cols, rows);
  shrink.imageSmoothingQuality = "high";
  shrink.drawImage(image, from.x, from.y, from.width, from.height, 0, 0, cols, rows);
  const { data } = shrink.getImageData(0, 0, cols, rows);
  const levels = Array.from({ length: cols * rows }, (_, i) => data[i * 4] * 0.3 + data[i * 4 + 1] * 0.59 + data[i * 4 + 2] * 0.11);
  const [low, high] = levels.reduce(([a, b], v) => [Math.min(a, v), Math.max(b, v)], [255, 0]);

  const light = isLight(colors);
  const falloff = reading && light ? 3.4 : 1.7;
  const most = pitch * (reading ? 0.25 : 0.45);
  pen.fillStyle = cssOf(quieted(colors, colors.unlit));
  pen.beginPath();
  levels.forEach((level, i) => {
    const bright = Math.min(1, Math.max(0, ((level - low) / (high - low || 1) - 0.12) / 0.76));
    const r = Math.sqrt((light ? 1 - bright : bright) ** falloff) * most;
    if (r < 0.3) return;
    const [x, y] = [((i % cols) + 0.5) * pitch, (Math.floor(i / cols) + 0.5) * pitch];
    pen.moveTo(x + r, y);
    pen.arc(x, y, r, 0, Math.PI * 2);
  });
  pen.fill();
}

type Decoded = { image: CanvasImageSource & { close(): void }; duration: number | null };
type Decoder = {
  tracks: { ready: Promise<void>; selectedTrack: { frameCount: number } | null };
  decode(options: { frameIndex: number }): Promise<{ image: Decoded["image"] & { duration: number | null } }>;
  close(): void;
};
type DecoderClass = new (init: { data: ArrayBuffer; type: string }) => Decoder;
const decoderClass = () => (globalThis as { ImageDecoder?: DecoderClass }).ImageDecoder;

/** Whether this browser can read an animation frame by frame, which drawing it as dots needs. */
export const canReadFrames = () => !!decoderClass();

/** Shows each frame of an animation in turn, for as long as it lasts, until stopped. */
export function playFrames(file: Blob, show: (frame: CanvasImageSource) => void): () => void {
  const Decoder = decoderClass();
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let decoder: Decoder | undefined;
  const run = async () => {
    if (!Decoder) return;
    decoder = new Decoder({ data: await file.arrayBuffer(), type: file.type });
    await decoder.tracks.ready;
    const count = decoder.tracks.selectedTrack?.frameCount ?? 1;
    for (let i = 0; !stopped; i = (i + 1) % count) {
      if (!document.hidden) {
        const { image } = await decoder.decode({ frameIndex: i });
        if (!stopped) show(image);
        // Frames are timed in microseconds; one with no time of its own gets a tenth of a second.
        const wait = Math.max(50, (image.duration ?? 100_000) / 1000);
        image.close();
        if (count === 1) return;
        await new Promise((next) => (timer = setTimeout(next, wait)));
      } else await new Promise((next) => (timer = setTimeout(next, 500)));
    }
  };
  // A file that can't be decoded keeps the still it already shows.
  run().catch(() => {});
  return () => {
    stopped = true;
    clearTimeout(timer);
    decoder?.close();
  };
}

