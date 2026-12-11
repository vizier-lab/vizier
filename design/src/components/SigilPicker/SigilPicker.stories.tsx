import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import { newSeed, type AgentProfile } from "../../lib/agentFace";
import { Card } from "../Card/Card";
import { ImageCropper } from "../ImageCropper/ImageCropper";
import { ProfileControls, SigilPicker } from "./SigilPicker";

const meta = {
  title: "Components/Actions & inputs/SigilPicker",
  component: SigilPicker,
  tags: ["approved"],
  parameters: {
    vizier: { id: "X22", replaces: "webui/app/components/AvatarCropModal.tsx" },
    docs: {
      description: {
        component:
          "An agent's face on Config: the face with a Reroll button and where its pattern comes from (`SigilPicker`), and the Style and Color groups under it (`ProfileControls`). Choices are a draft that the page saves with its own Save changes button. While a picture is chosen, Color and Reroll are dimmed; choosing a style brings the generated face back.",
      },
    },
  },
  args: { agentId: "archivist", onReroll: () => {}, onResetSeed: () => {} },
} satisfies Meta<typeof SigilPicker>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The Identity card of Config, working: every control changes the face. */
export const Playground: Story = {
  render: function Render(args) {
    const [profile, setProfile] = useState<AgentProfile>({ color: "blue" });
    const [picture, setPicture] = useState<string>();
    const [file, setFile] = useState<File>();
    const change = (next: AgentProfile) => {
      setProfile(next);
      setPicture(undefined);
    };
    return (
      <Card title="Identity" className="max-w-640">
        <div className="flex gap-24">
          <SigilPicker
            {...args}
            profile={profile}
            imageSrc={picture}
            onReroll={() => setProfile({ ...profile, seed: newSeed(profile.seed) })}
            onResetSeed={() => setProfile({ ...profile, seed: undefined })}
          />
          <p className="type-small text-faint">Name, Agent ID and Description sit beside the face.</p>
        </div>
        <ProfileControls
          agentId={args.agentId}
          profile={profile}
          hasPicture={!!picture}
          onStyle={(style) => change({ ...profile, style })}
          onColor={(color) => setProfile({ ...profile, color })}
          onUpload={setFile}
          className="border-t border-border pt-16"
        />
        {file && (
          <ImageCropper
            file={file}
            onCancel={() => setFile(undefined)}
            onCrop={(blob) => {
              setPicture(URL.createObjectURL(blob));
              setFile(undefined);
            }}
          />
        )}
      </Card>
    );
  },
};

Playground.play = async ({ canvasElement }) => {
  const canvas = within(canvasElement);
  const style = within(canvas.getByRole("radiogroup", { name: "Style" }));
  const color = within(canvas.getByRole("radiogroup", { name: "Color" }));

  // One tab stop per group: the chosen option.
  for (const group of [style, color]) {
    expect(group.getAllByRole("radio").filter((r) => r.tabIndex === 0)).toHaveLength(1);
  }

  // Every option is named, including the picture tile and each color.
  for (const name of ["Sigil", "Bauhaus", "Ring", "Pixel", "Picture"]) expect(style.getByRole("radio", { name })).toBeVisible();
  for (const name of ["Plain", "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Purple", "Magenta"]) expect(color.getByRole("radio", { name })).toBeVisible();

  // Arrows move the choice and wrap round.
  style.getByRole("radio", { name: "Sigil" }).focus();
  await userEvent.keyboard("{ArrowRight}");
  expect(style.getByRole("radio", { name: "Bauhaus" })).toHaveAttribute("aria-checked", "true");
  await userEvent.keyboard("{ArrowLeft}{ArrowLeft}");
  // The picture tile opens a file picker, so the arrows only focus it.
  expect(style.getByRole("radio", { name: "Picture" })).toHaveFocus();
  expect(style.getByRole("radio", { name: "Sigil" })).toHaveAttribute("aria-checked", "true");

  // A color is chosen by a click and named beside the group.
  await userEvent.click(color.getByRole("radio", { name: "Green" }));
  expect(color.getByRole("radio", { name: "Green" })).toHaveAttribute("aria-checked", "true");
  expect(canvas.getByText("Green")).toBeVisible();
};

/** A fresh agent: the sigil from its id, plain. */
export const Default: Story = {
  render: (args) => <SigilPicker {...args} />,
};

/** Rerolled and colored, with the way back to the agent id. */
export const Rerolled: Story = {
  render: (args) => <SigilPicker {...args} profile={{ style: "bauhaus", color: "green", seed: "k3f9zq" }} />,
};

/** A picture stands in for the face: Reroll is dimmed and the hint is gone. */
export const WithPicture: Story = {
  render: (args) => <SigilPicker {...args} imageSrc="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'%3E%3Crect width='8' height='8' fill='%236aa7d8'/%3E%3Crect y='5' width='8' height='3' fill='%233d7a5a'/%3E%3C/svg%3E" />,
};
