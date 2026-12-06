// lint-tokens-exempt: a story has to supply a palette that isn't the page's own.
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useState } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Button } from "../Button";
import { CallIcons } from "../CallIcons";
import { CodeBlock } from "../CodeBlock";
import { FilterTabs } from "../FilterTabs";
import { NavItem } from "../NavItem";
import { TextLink } from "../TextLink";
import { ThemeScope } from "./ThemeScope";

const VARS = {
  "--vz-panel": "#282a36",
  "--vz-surface": "#343746",
  "--vz-border": "#44475a",
  "--vz-text": "#f8f8f2",
  "--vz-text-soft": "#f8f8f2",
  "--vz-text-faint": "#9aa5ce",
  "--vz-ink": "#bd93f9",
  "--vz-border-strong": "#44475a",
  "--vz-ground": "#282a36",
  "--vz-code-keyword": "#ff79c6",
  "--vz-code-string": "#f1fa8c",
  "--vz-code-number": "#bd93f9",
  "--vz-code-comment": "#9aa5ce",
  "--vz-code-function": "#50fa7b",
  "--vz-code-punctuation": "#f8f8f2",
};

const meta = {
  title: "Components/Surfaces & data/ThemeScope",
  component: ThemeScope,
  tags: ["approved"],
  parameters: { vizier: { id: "D63", replaces: null } },
  args: { vars: VARS, appearance: "dark" },
} satisfies Meta<typeof ThemeScope>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Real components inside the scope draw in its colours, whatever the page around them shows. */
export const Default: Story = {
  render: (args) => (
    <ThemeScope {...args} className="flex w-420 flex-col gap-12 rounded-lg bg-panel p-16">
      <CodeBlock
        language="python"
        code={'# note\nreturn "hits", 5\n'}
        tokens={[
          [{ text: "# note", tone: "comment" }],
          [
            { text: "return", tone: "keyword" },
            { text: " " },
            { text: '"hits"', tone: "string" },
            { text: ",", tone: "punctuation" },
            { text: " " },
            { text: "5", tone: "number" },
          ],
        ]}
      />
      <div>
        <Button variant="primary">Send</Button>
      </div>
    </ThemeScope>
  ),
};

// Catppuccin Mocha as the theme derivation gives it: the accent washes the selection and colours
// links and focus, and the palette's own hues mark agents and tool categories.
const PALETTE = {
  "--vz-panel": "#1e1e2e",
  "--vz-ground": "#1e1e2e",
  "--vz-surface": "#313244",
  "--vz-raised": "#45475a",
  "--vz-border": "#45475a",
  "--vz-border-strong": "#45475a",
  "--vz-text": "#cdd6f4",
  "--vz-text-muted": "#bac2de",
  "--vz-text-faint": "#a6adc8",
  "--vz-accent-text": "#cba6f7",
  "--vz-ink": "#cba6f7",
  "--vz-select": "#3b3550",
  "--vz-select-text": "#cba6f7",
  "--vz-focus": "#cba6f7",
  "--vz-hue-1": "#89b4fa",
  "--vz-hue-2": "#fab387",
  "--vz-hue-3": "#94e2d5",
  "--vz-hue-4": "#f9e2af",
  "--vz-hue-5": "#f5c2e7",
};

/** Paints the palette on the page for as long as the story shows: sigils and glyphs read hues from there. */
function usePaintedPage(vars: Record<string, string>) {
  useEffect(() => {
    const html = document.documentElement;
    for (const [name, value] of Object.entries(vars)) html.style.setProperty(name, value);
    return () => Object.keys(vars).forEach((name) => html.style.removeProperty(name));
  }, [vars]);
}

function PaletteDemo() {
  usePaintedPage(PALETTE);
  const [mode, setMode] = useState("chat");
  return (
    <ThemeScope vars={PALETTE} appearance="dark" className="flex w-420 flex-col gap-14 rounded-lg bg-panel p-16">
      <div className="flex flex-col gap-2">
        <NavItem icon="chat" label="Trip to Kyoto" active />
        <NavItem icon="chat" label="Weekly report" />
      </div>
      <FilterTabs
        options={[
          { value: "chat", label: "Chat" },
          { value: "memory", label: "Memory" },
          { value: "tasks", label: "Tasks" },
        ]}
        value={mode}
        onChange={setMode}
        aria-label="View"
      />
      <div className="flex items-center gap-8">
        {["shen", "nancy", "vizier-ops", "scout"].map((id) => (
          <Sigil key={id} agentId={id} size="md" label={id} />
        ))}
      </div>
      <CallIcons
        items={[
          { key: "memory", label: "Memory", glyph: { icon: "memory" }, count: 4 },
          { key: "web", label: "Web", glyph: { icon: "search" }, count: 2 },
          { key: "mcp:github", label: "GitHub (MCP)", glyph: { brand: "github" }, count: 1 },
        ]}
      />
      <p className="type-body text-fg">
        Saved to memory. <TextLink>Open the note</TextLink>
      </p>
      <div>
        <Button variant="primary">Send</Button>
      </div>
    </ThemeScope>
  );
}

/**
 * A scheme with a coloured accent and a palette: the selected row, the active segment and links take
 * the accent, and each agent and tool category keeps one of five palette hues. Vizier has a grey
 * accent and no palette, so the same components draw exactly as they always have.
 */
export const Palette: Story = { render: () => <PaletteDemo /> };
