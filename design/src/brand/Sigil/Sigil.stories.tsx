import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, waitFor } from "storybook/test";
import { Button } from "../../components/Button/Button";
import { DotGrid } from "../../components/DotGrid/DotGrid";
import { AGENT_SLOTS, COLOR_LABEL, PROFILE_STYLES, STYLE_LABEL, type ProfileColor } from "../../lib/agentFace";
import { Sigil, SIGIL_SIZES, type SigilSize } from "./Sigil";
import { SigilArrival } from "./SigilArrival";
import { sigilCells, SIGIL_MAX_LIT, SIGIL_MIN_LIT } from "./sigilCells";

const AGENTS = [
  "Archivist",
  "Scout",
  "Herald",
  "Treasurer",
  "Scribe",
  "Chamberlain",
  "Steward",
  "Cartographer",
  "Envoy",
  "Sentinel",
  "Alchemist",
  "Warden",
];

const meta = {
  title: "Brand/Sigil",
  component: Sigil,
  tags: ["approved"],
  parameters: {
    vizier: { id: "B3", replaces: "webui/app/components/avatar.tsx" },
    docs: {
      description: {
        component: `An agent's seal: a mirror-symmetric 8×8 dot pattern drawn from its id, so it looks the same everywhere.

**Rule** (\`sigilCells\` in \`sigil.ts\`): hash the id with 32-bit FNV-1a; read its 32 bits into the left four columns row by row; mirror them onto the right four. If fewer than ${SIGIL_MIN_LIT} or more than ${SIGIL_MAX_LIT} dots are lit, rehash with "#" appended. While the agent is live, the lit dot nearest the top right turns emerald, as on the mark.

**Profile**: an owner can give the face a style (sigil, bauhaus, ring, pixel), one of eight theme colors and a pattern seed. The color is a slot, so each viewer sees their own theme's shade. A sigil takes the color as its background and draws its dots in the theme's lightest color, or its darkest when the lightest would fall under 3:1. The seed replaces the agent id as what the pattern is drawn from; with none, the id is used and every existing sigil is unchanged. A live sigil's signal dot gets a ring in the dot color so it shows on every color. Only a sigil has a signal dot, as a picture has none.`,
      },
    },
  },
  args: { agentId: "Archivist", size: "md", live: false, label: "Archivist" },
  argTypes: { size: { control: "inline-radio", options: ["mini", "xs", "sm", "md", "tile", "rail", "lg", "xl"] } },
} satisfies Meta<typeof Sigil>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const Live: Story = { args: { live: true } };

/** At work: the dots light in a ripple from the middle. A pattern has none and stays still. */
export const Working: Story = {
  render: () => (
    <div className="flex items-center gap-16">
      <Sigil agentId="Archivist" size="rail" live working />
      <Sigil agentId="Scout" size="rail" profile={{ color: "blue" }} live working />
      <Sigil agentId="Quill" size="rail" profile={{ color: "red", style: "ring" }} live working />
      <Sigil agentId="Herald" size="sm" live working />
    </div>
  ),
};

const PICTURE = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'%3E%3Crect width='8' height='8' fill='%236aa7d8'/%3E%3Crect y='5' width='8' height='3' fill='%233d7a5a'/%3E%3C/svg%3E";

/** An agent being made, then its face, whatever kind it is. */
function Arrivals() {
  const [run, setRun] = useState({ n: 0, made: true });
  const again = () => {
    setRun((r) => ({ n: r.n + 1, made: false }));
    setTimeout(() => setRun((r) => ({ ...r, made: true })), 1500);
  };
  const faces = [
    { agentId: "Archivist" },
    { agentId: "Scout", profile: { color: "blue" } },
    { agentId: "Quill", profile: { color: "red", style: "ring" } },
    { agentId: "Herald", image: PICTURE },
  ] as const;
  return (
    <div className="flex items-center gap-16">
      {faces.map((face) => (
        <span key={face.agentId} className="inline-flex size-42 items-center justify-center rounded-md border border-border bg-ground">
          {run.made ? <SigilArrival key={run.n} size="rail" seat="key" {...face} /> : <DotGrid size={SIGIL_SIZES.rail.grid} motion="flicker" />}
        </span>
      ))}
      <Button onClick={again}>Make them again</Button>
    </div>
  );
}
export const Arrival: Story = { render: () => <Arrivals /> };

const SIZES = Object.keys(SIGIL_SIZES) as SigilSize[];
const COLORS: ProfileColor[] = ["plain", ...AGENT_SLOTS];

/** Xs 14 in a line naming an agent, Sm 22 in chat, Md 34 in the switcher and cards, Tile 44 in the style choice, Rail 42, Lg 64 on the new-agent preview, Xl 86 on the config identity. */
export const Sizes: Story = {
  render: (args) => (
    <div className="flex items-end gap-16">
      {SIZES.map((size) => (
        <Sigil key={size} {...args} size={size} />
      ))}
    </div>
  ),
};

/** The four styles, in one color. Bauhaus, Ring and Pixel are drawn from the same pattern seed. */
export const Styles: Story = {
  args: { profile: { color: "blue" } },
  render: (args) => (
    <ul className="flex gap-16">
      {PROFILE_STYLES.map((style) => (
        <li key={style} className="flex flex-col items-center gap-8">
          <Sigil {...args} profile={{ ...args.profile, style }} size="xl" />
          <span className="type-small text-muted">{STYLE_LABEL[style]}</span>
        </li>
      ))}
    </ul>
  ),
};

/** Plain and the eight slots, in the theme shown: switch the theme and the mode and each takes that theme's shade. */
export const Colors: Story = {
  render: (args) => (
    <ul className="grid grid-cols-9 gap-12">
      {COLORS.map((color) => (
        <li key={color} className="flex flex-col items-center gap-8">
          <Sigil {...args} profile={{ color }} size="lg" />
          <span className="type-small text-muted">{COLOR_LABEL[color]}</span>
        </li>
      ))}
    </ul>
  ),
};

Colors.play = async ({ canvasElement }) => {
  // A scheme switch repaints the slots on the page; a face keeps its slot and takes the new shade.
  // Red is given blue's shade, so red's face must come to look like blue's.
  const root = document.documentElement;
  const faces = () => [...canvasElement.querySelectorAll<HTMLElement>("[role=img]")];
  const shade = (index: number) => getComputedStyle(faces()[index]).backgroundColor;
  const [red, blue] = [AGENT_SLOTS.indexOf("red") + 1, AGENT_SLOTS.indexOf("blue") + 1];
  const before = shade(red);
  expect(before).not.toBe(shade(blue));
  root.style.setProperty("--vz-agent-red", getComputedStyle(root).getPropertyValue("--vz-agent-blue"));
  try {
    await waitFor(() => expect(shade(red)).toBe(shade(blue)));
  } finally {
    root.style.removeProperty("--vz-agent-red");
  }
  await waitFor(() => expect(shade(red)).toBe(before));
};

/** The live signal on every color at every size: the ring in the dot color keeps it findable on green and cyan. */
export const LiveOnEveryColor: Story = {
  args: { live: true },
  render: (args) => (
    <div className="flex flex-col gap-12">
      {COLORS.map((color) => (
        <div key={color} className="flex items-end gap-12">
          <span className="w-72 type-small text-muted">{COLOR_LABEL[color]}</span>
          {SIZES.map((size) => (
            <Sigil key={size} {...args} profile={{ color }} size={size} />
          ))}
        </div>
      ))}
    </div>
  ),
};

/** Every style at every size. At 14 and 22 px Bauhaus and Ring become a few broad shapes rather than detail, which still tells one agent from another by color and shape, so every style is offered at every size. */
export const StylesAtEverySize: Story = {
  args: { profile: { color: "orange" } },
  render: (args) => (
    <div className="flex flex-col gap-12">
      {PROFILE_STYLES.map((style) => (
        <div key={style} className="flex items-end gap-12">
          <span className="w-72 type-small text-muted">{STYLE_LABEL[style]}</span>
          {SIZES.map((size) => (
            <Sigil key={size} {...args} profile={{ ...args.profile, style }} size={size} />
          ))}
        </div>
      ))}
    </div>
  ),
};

/** A rerolled pattern: the seed, not the id, is what is drawn. */
export const Rerolled: Story = {
  args: { profile: { color: "purple", seed: "k3f9zq" }, size: "xl" },
};

/** A picture replaces the face, whatever the profile underneath says. */
export const WithPicture: Story = {
  args: {
    profile: { color: "red", style: "ring" },
    image: PICTURE,
    size: "xl",
  },
};

/** Twelve agents. Each id always gives the same pattern; the check below fails the story if it doesn't. */
export const Agents: Story = {
  render: (args) => (
    <ul className="grid grid-cols-6 gap-16">
      {AGENTS.map((id) => (
        <li key={id} className="flex flex-col items-center gap-8">
          <Sigil {...args} agentId={id} label={id} size="lg" />
          <span className="type-small text-muted">{id}</span>
        </li>
      ))}
    </ul>
  ),
  play: async () => {
    for (const id of AGENTS) {
      const a = sigilCells(id).join();
      const b = sigilCells(id).join();
      if (a !== b) throw new Error(`${id}: sigil is not stable`);
      const cells = sigilCells(id);
      const lit = cells.filter(Boolean).length;
      if (lit < SIGIL_MIN_LIT || lit > SIGIL_MAX_LIT) throw new Error(`${id}: ${lit} lit cells`);
      for (let r = 0; r < 8; r++) {
        for (let c = 0; c < 4; c++) {
          if (cells[r * 8 + c] !== cells[r * 8 + 7 - c]) throw new Error(`${id}: row ${r} is not mirrored`);
        }
      }
    }
  },
};
