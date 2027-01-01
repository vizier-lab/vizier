// lint-tokens-exempt: the scheme story has to supply a palette that isn't the page's own.
import { useEffect } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { defaultLook, FACE_GROUNDS, FACE_HAIRS, FACE_SKINS } from "../../lib/face";
import { Avatar } from "./Avatar";

const meta = {
  title: "Components/Surfaces & data/Avatar",
  component: Avatar,
  tags: ["approved"],
  parameters: { vizier: { id: "D40", replaces: "webui/app/components/avatar.tsx" } },
  args: { name: "ganesha", size: "md" },
  argTypes: { size: { control: "inline-radio", options: ["sm", "md", "lg"] } },
} satisfies Meta<typeof Avatar>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The face drawn for an account, the same wherever it shows. Nothing is saved until its person changes it. */
export const Drawn: Story = { args: { userId: "bayu", name: "bayu", size: "lg", square: true } };

/** A face its person put together. */
export const Chosen: Story = {
  args: { userId: "rina", name: "Rina Hartono", size: "lg", square: true, look: { ...defaultLook("rina"), glasses: "variant02", hair_color: FACE_HAIRS.Brown, skin: FACE_SKINS.Sand, ground: FACE_GROUNDS.Rose } },
};

const PHOTO =
  "data:image/svg+xml;utf8," +
  encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="midnightblue"/><circle cx="43" cy="20" r="9" fill="moccasin"/><path d="M0 42 16 27l13 12 10-8 25 19v14H0z" fill="slategray"/></svg>');

/** A photo, and the drawn face in its place when the photo doesn't load. */
export const Photo: Story = {
  render: () => (
    <div className="flex items-end gap-16">
      <Avatar userId="rina" name="Rina" src={PHOTO} size="lg" square />
      <Avatar userId="rina" name="Rina" src="data:image/png;base64,broken" size="lg" square />
    </div>
  ),
};

/** From a message to the editor. */
export const EverySize: Story = {
  render: () => (
    <div className="flex flex-wrap items-end gap-16">
      {(["xs", "sm", "md", "lg", "xl", "2xl", "3xl", "4xl"] as const).map((size) => (
        <Avatar key={size} userId="sari" name="Sari" size={size} square />
      ))}
    </div>
  ),
};

/** Sm in lists, Md in menus, Lg on the profile header. */
export const Sizes: Story = {
  render: () => (
    <div className="flex items-end gap-16">
      <Avatar name="ganesha" size="sm" />
      <Avatar name="ganesha" size="md" />
      <Avatar name="ganesha" size="lg" />
    </div>
  ),
};

const SCHEME = { "--vz-live": "#50fa7b", "--vz-ink": "#bd93f9", "--vz-text-soft": "#f8f8f2", "--vz-chart-4": "#ff79c6", "--vz-chart-5": "#8be9fd", "--vz-border": "#44475a" };

function WithScheme() {
  useEffect(() => {
    const { style } = document.documentElement;
    for (const [name, value] of Object.entries(SCHEME)) style.setProperty(name, value);
    return () => {
      for (const name of Object.keys(SCHEME)) style.removeProperty(name);
    };
  }, []);
  return <Avatar name="ganesha" size="lg" />;
}

/** Today's fixed colours, as long as no scheme has painted the page. */
export const FixedColors: Story = { args: { size: "lg" } };

/** A scheme painted on the page recolours the face and keeps its shape. */
export const SchemeColors: Story = { render: () => <WithScheme /> };
