/** Cells kept past each side of the view, where gliders go to die instead of piling up at its edge. */
const MARGIN = 12;
/** The size a board needs for the glider gun, and for patches of life beside it. */
const GUN_COLS = 38;
const WIDE_COLS = 60;
/** Generations between two new patches, and between two repairs of the gun. */
const SOW_EVERY = 150;
const MEND_EVERY = 1500;

/** Gosper's glider gun, as [column, row]. */
const GUN: [number, number][] = [
  [24, 0], [22, 1], [24, 1], [12, 2], [13, 2], [20, 2], [21, 2], [34, 2], [35, 2], [11, 3], [15, 3], [20, 3], [21, 3], [34, 3], [35, 3],
  [0, 4], [1, 4], [10, 4], [16, 4], [20, 4], [21, 4], [0, 5], [1, 5], [10, 5], [14, 5], [16, 5], [17, 5], [22, 5], [24, 5],
  [10, 6], [16, 6], [24, 6], [11, 7], [15, 7], [12, 8], [13, 8],
];

/** The same number between 0 and 1 for the same input. */
export const scatter = (n: number) => {
  const s = Math.sin(n * 127.1 + 11.7) * 43758.5453;
  return s - Math.floor(s);
};

/**
 * Conway's Game of Life with a glider gun in the corner and small patches sown now and then, so it
 * never settles. Every board of one size lives the same life.
 */
export class Life {
  generation = 0;
  private now: Uint8Array;
  private was: Uint8Array;
  private readonly width: number;
  private readonly height: number;

  constructor(
    readonly cols: number,
    readonly rows: number,
  ) {
    this.width = cols + 2 * MARGIN;
    this.height = rows + 2 * MARGIN;
    this.now = new Uint8Array(this.width * this.height);
    this.was = this.now;
    this.placeGun();
    if (cols >= WIDE_COLS) {
      this.sow(1, 0.72, 0.12);
      this.sow(2, 0.12, 0.74);
      this.sow(3, 0.86, 0.6);
    } else if (cols < GUN_COLS) {
      this.sow(1, 0.3, 0.2);
      this.sow(2, 0.6, 0.75);
    }
  }

  private at(col: number, row: number) {
    return (row + MARGIN) * this.width + col + MARGIN;
  }

  /** Whether a cell is dead, lived through the last step, or was born in it. */
  cell(col: number, row: number): "dead" | "old" | "born" {
    const k = this.at(col, row);
    return !this.now[k] ? "dead" : this.was[k] ? "old" : "born";
  }

  set(cells: [number, number][]) {
    this.now = new Uint8Array(this.width * this.height);
    for (const [col, row] of cells) this.now[this.at(col, row)] = 1;
    this.was = this.now;
  }

  private placeGun() {
    if (this.cols < GUN_COLS) return;
    const inset = this.cols < WIDE_COLS ? 1 : 3;
    for (let row = -1; row < 11; row++) for (let col = -1; col < 38; col++) this.now[this.at(col + inset, row + inset)] = 0;
    for (const [col, row] of GUN) this.now[this.at(col + inset, row + inset)] = 1;
  }

  private sow(seed: number, x: number, y: number) {
    const [col, row] = [Math.floor(this.cols * x), Math.floor(this.rows * y)];
    for (let j = 0; j < 9; j++) for (let i = 0; i < 9; i++) if (scatter(seed * 97 + j * 9 + i) < 0.42) this.now[this.at(col + i - 4, row + j - 4)] = 1;
  }

  /** By the rules alone: a cell with three neighbours lives, one with two stays as it is. */
  step() {
    const { width: w, height: h, now } = this;
    const next = new Uint8Array(w * h);
    this.generation++;
    // Whatever settled out of sight is swept away now and then, or it would come back into view.
    const edge = this.generation % 120 ? 4 : MARGIN - 2;
    for (let row = edge; row < h - edge; row++)
      for (let k = row * w + edge, end = row * w + w - edge; k < end; k++) {
        const near = now[k - w - 1] + now[k - w] + now[k - w + 1] + now[k - 1] + now[k + 1] + now[k + w - 1] + now[k + w] + now[k + w + 1];
        if (near === 3 || (near === 2 && now[k])) next[k] = 1;
      }
    this.was = now;
    this.now = next;
  }

  /** One step, then what keeps the board from settling. */
  live() {
    this.step();
    const n = this.generation;
    if (n % MEND_EVERY === 0) this.placeGun();
    const wide = this.cols >= WIDE_COLS;
    if (n % SOW_EVERY || (!wide && this.cols >= GUN_COLS)) return;
    const [side, place] = [scatter(n), scatter(n + 1)];
    // On a wide board, away from the gun and the middle, where the words are.
    if (wide) this.sow(n, side < 0.5 ? 0.12 + side * 0.2 : 0.66 + side * 0.26, side < 0.5 ? 0.62 + place * 0.28 : 0.12 + place * 0.76);
    else this.sow(n, 0.2 + side * 0.6, 0.15 + place * 0.7);
  }
}

/** Generations a second, and how many a new board has already lived when it is first seen. */
const PACE = 6;
const LIVED = 240;
/** The most steps made at once: past this the board carries on from where it was. */
const CATCH_UP = 30;

/** A board that keeps pace with a clock. */
export class LivingBoard {
  readonly life: Life;
  private due: number;

  constructor(cols: number, rows: number, time: number) {
    this.life = new Life(cols, rows);
    for (let i = 0; i < LIVED; i++) this.life.live();
    this.due = Math.floor(time * PACE);
  }

  at(time: number): Life {
    const beat = Math.floor(time * PACE);
    const steps = Math.min(CATCH_UP, Math.max(0, beat - this.due));
    for (let i = 0; i < steps; i++) this.life.live();
    this.due = beat;
    return this.life;
  }
}
