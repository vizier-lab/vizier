import type { Meta, StoryObj } from "@storybook/react-vite";
import { render } from "pele";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { DiagramBlock } from "./DiagramBlock";

const FLOW = `flowchart LR
  user[Person] --> gw[Gateway]
  gw --> auth{Signed in?}
  auth -->|no| login[Sign in]
  login --> gw
  auth -->|yes| client[Agents client]
  client --> worker[Agent worker]
  worker --> tools[Tools]
  worker --> model[Model provider]
  worker --> mem[(Memory)]
  tools --> mem`;

const SEQUENCE = `sequenceDiagram
  participant P as Person
  participant G as Gateway
  participant A as Agent
  P->>G: Send a message
  G->>A: Start a turn
  A-->>G: Stream the reply
  G-->>P: Show it`;

const PIE = `pie title Where the tokens went
  "Chat" : 48
  "Tasks" : 27
  "Dreams" : 15
  "Triggers" : 10`;

const draw = (code: string, idPrefix: string) => ({ code, svg: render(code, { fontSize: 14, idPrefix, links: false, images: false }).svg });

const meta = {
  title: "Components/Surfaces & data/DiagramBlock",
  component: DiagramBlock,
  tags: ["needs-review"],
  parameters: {
    vizier: { id: "X116", replaces: "webui/app/screens/shared/Mermaid.tsx" },
    docs: {
      description: {
        component:
          "A mermaid diagram in a reply: drag it to look around, zoom with the wheel, a pinch or the buttons, switch to the source it was drawn from, or open it over the whole window. The renderer is the caller's; the colours are the theme's.",
      },
    },
  },
  args: draw(FLOW, "story-flow"),
  decorators: [(Story) => <div className="w-full max-w-3xl">{Story()}</div>],
} satisfies Meta<typeof DiagramBlock>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Wider than its card: fitted to it until it is zoomed. */
export const Default: Story = {};

/** Smaller than its card: at its own size, in the middle. */
export const Small: Story = { args: draw(SEQUENCE, "story-sequence") };

/** Parts of a whole take the chart colours. */
export const Pie: Story = { args: draw(PIE, "story-pie") };

/** Over the whole window, as large as it fits; the same controls, and a close in place of the button that opened it. */
export const FullScreen: Story = {
  play: async ({ canvasElement }) => {
    const open = within(canvasElement).getByRole("button", { name: "Full screen" });
    await userEvent.click(open);
    const dialog = await within(document.body).findByRole("dialog", { name: "Diagram, full screen" });
    const drawing = within(dialog).getByRole("group", { name: /^Diagram\./ });
    await waitFor(() => expect(drawing).toHaveFocus());
    await waitFor(() => expect(drawing.clientHeight).toBeGreaterThan(window.innerHeight / 2));
    await userEvent.click(within(dialog).getByRole("button", { name: "Close full screen" }));
    await waitFor(() => expect(dialog).not.toHaveAttribute("open"));
    await expect(open).toHaveFocus();
    // Left open, to be seen.
    await userEvent.click(open);
    await waitFor(() => expect(dialog).toHaveAttribute("open"));
  },
};
