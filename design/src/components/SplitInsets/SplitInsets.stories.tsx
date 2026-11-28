import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { SplitInsets } from "./SplitInsets";

const meta = {
  title: "Components/Apps/SplitInsets",
  component: SplitInsets,
  parameters: { vizier: { id: "A2", replaces: null }, layout: "fullscreen" },
  args: { children: null, side: null, mainLabel: "App", sideLabel: "Chat", sideWidth: 380, onSideWidthChange: () => {} },
} satisfies Meta<typeof SplitInsets>;

export default meta;
type Story = StoryObj<typeof meta>;

function Demo() {
  const [width, setWidth] = useState(380);
  return (
    <div className="flex h-600 bg-shell p-12 text-fg">
      <SplitInsets
        mainLabel="App"
        sideLabel="Chat"
        sideWidth={width}
        onSideWidthChange={setWidth}
        handleLabel="Resize the chat"
        side={<div className="grid flex-1 place-items-center type-mono-xs text-faint">chat · {width}px</div>}
      >
        <div className="grid flex-1 place-items-center type-mono-xs text-faint">app</div>
      </SplitInsets>
    </div>
  );
}

export const Default: Story = { render: () => <Demo /> };
