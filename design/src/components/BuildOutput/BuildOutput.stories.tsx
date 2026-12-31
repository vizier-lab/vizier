import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useState } from "react";
import { BuildOutput } from "./BuildOutput";

const LOG = "$ sh ./install.sh\nadded 84 packages in 6s\n\n> data-guard@1.4.0 build\n> tsc -p .\n";

const meta = {
  title: "Components/Plugins/BuildOutput",
  component: BuildOutput,
  tags: ["needs-review"],
  parameters: { vizier: { id: "X143" } },
  args: { label: "Build output", text: LOG },
  decorators: [(Story) => <div className="w-640 max-w-full">{Story()}</div>],
} satisfies Meta<typeof BuildOutput>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
export const Empty: Story = { args: { text: "", live: true } };

function Running() {
  const [lines, setLines] = useState(1);
  useEffect(() => {
    const timer = setInterval(() => setLines((n) => Math.min(n + 1, 80)), 300);
    return () => clearInterval(timer);
  }, []);
  return <BuildOutput label="Build output" live text={Array.from({ length: lines }, (_, i) => `[${i + 1}/80] compiling part ${i + 1}`).join("\n")} />;
}

/** It follows the end until somebody scrolls up. */
export const Live: Story = { render: () => <Running /> };
