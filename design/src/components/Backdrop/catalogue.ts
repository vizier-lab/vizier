// Names only, so what lists the backgrounds needn't load what draws them (`@vizier/design/scenes`).

/** The backgrounds Vizier draws itself, in the order they are offered. */
export const SCENES = [
  { id: "tide", name: "Tide", about: "a field of dots that swells and shrinks in slow waves" },
  { id: "circle", name: "Inner circle", about: "rings of dots turning at different speeds" },
  { id: "drizzle", name: "Drizzle", about: "dots falling in columns" },
  { id: "contours", name: "Contours", about: "map lines that slowly change shape" },
  { id: "hills", name: "Hills", about: "layers of hills drifting past a sun" },
  { id: "aurora", name: "Aurora", about: "soft, moving color" },
  { id: "colony", name: "Colony", about: "Conway's Game of Life in dots" },
] as const;
export type SceneId = (typeof SCENES)[number]["id"];

export const isScene = (id: unknown): id is SceneId => SCENES.some((scene) => scene.id === id);
