import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, within } from "storybook/test";
import type { AgentProfile } from "../../lib/agentFace";
import { Dialog } from "../Dialog/Dialog";
import { ImageCropper } from "../ImageCropper/ImageCropper";
import { FacePanel, type FacePanelProps } from "./FacePanel";

const PICTURE =
  "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'%3E%3Crect width='8' height='8' fill='%236aa7d8'/%3E%3Crect y='5' width='8' height='3' fill='%233d7a5a'/%3E%3C/svg%3E";

/** A working face: every control changes it, and a chosen file goes through the cropper. */
function Working(props: Partial<FacePanelProps> & { start?: AgentProfile; picture?: string }) {
  const [profile, setProfile] = useState<AgentProfile>(props.start ?? { color: "blue" });
  const [picture, setPicture] = useState<string | undefined>(props.picture);
  const [file, setFile] = useState<File>();
  const [problem, setProblem] = useState<string>();
  return (
    <>
      <FacePanel
        agentId="talos"
        profile={profile}
        imageSrc={picture}
        problem={problem ?? props.problem}
        size={props.size}
        onProfile={(next, dropPicture) => {
          setProfile(next);
          if (dropPicture) setPicture(undefined);
          setProblem(undefined);
        }}
        onPicture={(f) => (f.type.startsWith("image/") ? setFile(f) : setProblem("That file isn’t a picture this browser can open."))}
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
    </>
  );
}

const meta = {
  title: "Components/Actions & inputs/FacePanel",
  component: FacePanel,
  parameters: {
    vizier: { id: "X99", replaces: null },
    docs: {
      description: {
        component:
          "An agent's face as a button that opens one small panel: four drawn styles, nine colors, another pattern (and back to the first), or a picture of one's own. The same panel in Guided, Custom and Config. Changes show on the face at once; the page around it saves them. Closes on its close button, Escape and a press outside, and inside a dialog only the panel closes.",
      },
    },
  },
  args: { agentId: "talos", onProfile: () => {}, onPicture: () => {} },
} satisfies Meta<typeof FacePanel>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Open the panel, change style and color, ask for another pattern and go back to the first. */
export const Playground: Story = {
  render: () => <Working />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const page = within(canvasElement.ownerDocument.body);
    await userEvent.click(canvas.getByRole("button", { name: "Change its face" }));
    const panel = within(page.getByRole("dialog", { name: "Its face" }));
    await userEvent.click(panel.getByRole("radio", { name: "Ring" }));
    expect(panel.getByRole("radio", { name: "Ring" })).toHaveAttribute("aria-checked", "true");
    await userEvent.click(panel.getByRole("button", { name: "Another pattern" }));
    await userEvent.click(panel.getByRole("button", { name: "Back to the first" }));
    expect(panel.queryByRole("button", { name: "Back to the first" })).toBeNull();
    await userEvent.keyboard("{Escape}");
    expect(page.queryByRole("dialog", { name: "Its face" })).toBeNull();
    expect(canvas.getByRole("button", { name: "Change its face" })).toHaveFocus();
  },
};

/** A picture stands in for the pattern: Color still marks its name, and there is no other pattern. */
export const WithPicture: Story = {
  render: () => <Working picture={PICTURE} />,
};

/** A file that isn't a picture: the panel says so and the face stays. */
export const RefusedFile: Story = {
  render: () => <Working problem="That file isn’t a picture this browser can open." />,
};

/** Small, as on Guided's first page. */
export const Tile: Story = {
  render: () => <Working size="tile" start={{ style: "bauhaus", color: "green" }} />,
};

/** Inside a dialog: a press outside the panel closes the panel and leaves the dialog open. */
export const InDialog: Story = {
  render: function Render() {
    const [open, setOpen] = useState(true);
    return (
      <Dialog open={open} title="Who is it?" confirmLabel="Continue" onConfirm={() => setOpen(false)} onCancel={() => setOpen(false)}>
        <Working size="tile" />
      </Dialog>
    );
  },
};
