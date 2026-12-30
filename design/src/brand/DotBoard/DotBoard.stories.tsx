import type { Meta, StoryObj } from "@storybook/react-vite";
import { Button } from "../../components/Button/Button";
import { TextField } from "../../components/TextField/TextField";
import { Wordmark } from "../Wordmark/Wordmark";
import { DotBoard } from "./DotBoard";

const form = (
  <div className="flex flex-col gap-16">
    <h1 className="text-center type-display text-fg">Welcome back</h1>
    <TextField label="Username" size="lg" defaultValue="sam" />
    <TextField label="Password" size="lg" type="password" placeholder="Enter your password" />
    <Button variant="primary" size="lg" block>
      Sign in
    </Button>
  </div>
);

const meta = {
  title: "Brand/DotBoard",
  component: DotBoard,
  tags: ["approved"],
  parameters: {
    layout: "fullscreen",
    vizier: { id: "B4", replaces: "webui/app/routes/login.tsx" },
    docs: {
      description: {
        component:
          "A page's inset as one field of dots, with the mark drawn on it and a column of content under it. Every sign-in screen stands on it. The star says the server answers; rings run out from the mark while it is being asked. Dots light around the pointer.",
      },
    },
  },
  args: {
    live: true,
    busy: false,
    arriving: false,
    header: <Wordmark size={28} state="live" />,
    footer: <span className="type-mono-xs text-faint">Server online · localhost:9999</span>,
    children: form,
  },
  decorators: [
    (Story) => (
      <div className="flex h-dvh min-h-640 bg-shell p-12">
        <div className="flex flex-1 overflow-hidden rounded-2xl surface-sheet">
          <Story />
        </div>
      </div>
    ),
  ],
} satisfies Meta<typeof DotBoard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

/** The server doesn't answer: the star is a dot like the rest. */
export const Off: Story = { args: { live: false, header: <Wordmark size={28} /> } };

export const Busy: Story = { args: { busy: true } };

/** A first visit: the mark grows out of the field, and its star lights last. */
export const Arriving: Story = { args: { arriving: true } };

/** More than fits under the large mark: it gets smaller, and the content keeps its size. */
export const Long: Story = {
  args: {
    children: (
      <div className="flex flex-col gap-16">
        {form}
        {form}
      </div>
    ),
  },
};
