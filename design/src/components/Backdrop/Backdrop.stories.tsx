import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fireEvent, waitFor } from "storybook/test";
import { AgentHeader } from "../AgentHeader/AgentHeader";
import { ChatGreeting } from "../ChatGreeting/ChatGreeting";
import { UserMessage } from "../UserMessage/UserMessage";
import type { BackdropPicture } from "./BackdropLayer";
import { BackdropPanel } from "./BackdropPanel";
import { BackdropPosition } from "./BackdropPosition";
import { BackdropTile } from "./BackdropTile";
import { SCENES } from "./catalogue";

/** A picture made here, so the stories carry no file: a sky, a sun and dark land. */
const VIEW = `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900"><defs><linearGradient id="s" x2="0" y2="1"><stop stop-color="steelblue"/><stop offset=".6" stop-color="moccasin"/><stop offset="1" stop-color="coral"/></linearGradient></defs><path fill="url(#s)" d="M0 0h1200v900H0z"/><circle cx="820" cy="430" r="80" fill="white"/><path fill="darkslategray" d="M0 620l260-150 240 130 300-190 400 230v260H0z"/><path fill="midnightblue" d="M0 740l400-120 330 110 470-130v300H0z"/></svg>`;
const PICTURE: BackdropPicture = { src: `data:image/svg+xml,${encodeURIComponent(VIEW)}`, width: 1200, height: 900 };

const meta = {
  title: "Components/Surfaces & data/Backdrop",
  component: BackdropPanel,
  tags: ["autodocs"],
  parameters: { vizier: { id: "D78", replaces: null } },
  args: { page: "home", backdrop: { scene: "tide", play: false } },
  decorators: [(Story) => <div className="flex h-560 w-960 max-w-full overflow-hidden rounded-2xl border border-border bg-panel">{Story()}</div>],
} satisfies Meta<typeof BackdropPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

const home = (
  <div className="m-auto flex flex-col items-center gap-16 text-center">
    <h1 className="type-display text-fg">2 things wait for you</h1>
    <p className="type-small text-faint">Pick up the October release with linus, 2h ago</p>
  </div>
);

const talk = (
  <div className="mx-auto flex w-full max-w-3xl flex-col gap-20 px-24 py-32">
    <UserMessage time="14:02">What is left before we can ship?</UserMessage>
    <AgentHeader agentId="linus" name="linus" time="14:03" />
    <p className="type-prose text-fg">
      Three things are open. The migration has been tested on SQLite but not on PostgreSQL, the changelog has no entry for shared chats, and one check is failing on Windows.
    </p>
    <p className="type-small text-faint">Read 6 files and searched memory</p>
  </div>
);

const painted = (canvas: HTMLCanvasElement) => new Set(canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height).data).size > 6;

/** Home: nothing is laid over the background, and its dots get finer behind the words. */
export const Home: Story = {
  args: { children: home },
  play: async ({ canvasElement }) => {
    await waitFor(() => expect(painted(canvasElement.querySelector("canvas")!)).toBe(true));
  },
};

export const NewChat: Story = {
  args: { page: "new", backdrop: { scene: "circle", play: false }, children: <div className="m-auto"><ChatGreeting agentId="linus" name="linus" greeting="What are we working on?" meta="Nothing sent yet" /></div> },
};

/** A conversation: the middle takes the page's own color, easing away at the sides, and the foot sinks into it. */
export const Conversation: Story = { args: { page: "chat", backdrop: { scene: "contours", play: false }, children: talk } };

/** The person's own picture, its brightness fitted to the theme. */
export const Picture: Story = {
  args: { backdrop: { picture: PICTURE }, children: home },
  play: async ({ canvasElement }) => {
    await waitFor(() => expect(canvasElement.querySelector("img")).not.toBeNull());
  },
};

export const PictureInConversation: Story = { args: { page: "chat", backdrop: { picture: PICTURE }, children: talk } };

export const PictureInDots: Story = { args: { backdrop: { picture: PICTURE, dots: true }, children: home } };

/** Everything Vizier draws itself, moving. */
export const Scenes: Story = {
  decorators: [(Story) => <div className="flex">{Story()}</div>],
  render: () => (
    <div className="grid w-960 grid-cols-2 gap-16">
      {SCENES.map(({ id, name }) => (
        <div key={id} className="flex h-271 overflow-hidden rounded-xl border border-border">
          <BackdropPanel page="home" backdrop={{ scene: id }}>
            <p className="m-auto type-heading text-fg">{name}</p>
          </BackdropPanel>
        </div>
      ))}
    </div>
  ),
};

/** Settings: a tile per background. One moves while it is selected or under the pointer. */
export const Tiles: Story = {
  decorators: [(Story) => <div className="flex">{Story()}</div>],
  render: function Tiles() {
    const [picked, setPicked] = useState<string>("tide");
    return (
      <div className="grid w-560 gap-8" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(112px, 1fr))" }}>
        <BackdropTile name="None" selected={picked === "none"} onClick={() => setPicked("none")} />
        {SCENES.map(({ id, name }) => (
          <BackdropTile key={id} name={name} scene={id} selected={picked === id} onClick={() => setPicked(id)} />
        ))}
        <BackdropTile name="Your picture" picture={PICTURE} selected={picked === "own"} onClick={() => setPicked("own")} />
      </div>
    );
  },
  play: async ({ canvas }) => {
    await fireEvent.click(canvas.getByRole("button", { name: "Hills" }));
    await expect(canvas.getByRole("button", { name: "Hills" })).toHaveAttribute("aria-pressed", "true");
  },
};

/** Settings: which part of a picture stays in view. */
export const Placing: Story = {
  decorators: [(Story) => <div className="flex">{Story()}</div>],
  render: function Placing() {
    const [position, setPosition] = useState({ x: 0.5, y: 0.5 });
    return (
      <div className="flex items-center gap-16">
        <BackdropPosition spec={{ picture: PICTURE, position }} onChange={setPosition} />
        <output className="type-mono-sm text-muted">{`${Math.round(position.x * 100)} ${Math.round(position.y * 100)}`}</output>
      </div>
    );
  },
  play: async ({ canvas }) => {
    const box = canvas.getByRole("group");
    await fireEvent.keyDown(box, { key: "ArrowDown" });
    await expect(canvas.getByText("50 55")).toBeInTheDocument();
  },
};
