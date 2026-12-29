import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { SigilProfilesProvider } from "../../lib/SigilProfiles";
import { BackdropPanel } from "../Backdrop/BackdropPanel";
import { PromptRuler } from "./PromptRuler";

const SAMPLE: [string, string | undefined][] = [
  ["Write a function that fetches the weather for a city", "Here is get_weather. It asks Open-Meteo for the current conditions and returns the temperature, wind and a short description."],
  ["Make it cache results for 10 minutes", "Results are kept in memory for ten minutes, so asking twice for the same city makes one request."],
  ["Why is the hourly table empty for Tokyo?", "The request asked for hours in UTC and the table filtered them in local time, so nothing matched. Both now use the city's own zone."],
  ["Add Bandung and Tokyo to the defaults", "Both are in the default list, after Jakarta."],
  ["ok, cache it per city", "The cache key is now the city's coordinates instead of one shared entry."],
  ["And add an hourly forecast for tomorrow, with the chance of rain next to each hour so I can see when to leave the house", "Tomorrow now has its own table, one row per hour from 06:00 to 22:00, with the chance of rain in the last column. Hours over 60% are marked."],
  ["Retry Open-Meteo on 502", "It tries three times, waiting one, two and four seconds. Other errors are reported straight away."],
  ["Compare Open-Meteo with BMKG data", "They agree within one degree for Jakarta. For Bandung, Open-Meteo runs about two degrees warmer in the afternoon."],
  ["Can it warn me before it rains?", undefined],
];

const preview = (index: number) => ({
  text: SAMPLE[index % SAMPLE.length][0],
  reply: SAMPLE[index % SAMPLE.length][1],
  time: `${String(9 + (index % 12)).padStart(2, "0")}:${String((index * 7) % 60).padStart(2, "0")}`,
});

/** Holds `current` the way the chat does: a jump moves it. */
function Live({ total, start, agentId = "ledger" }: { total: number; start: number; agentId?: string }) {
  const [current, setCurrent] = useState(start);
  return (
    <div className="relative h-480 bg-panel">
      <p className="p-24 type-ui text-muted">Reading prompt {current + 1}</p>
      <PromptRuler total={total} current={current} preview={preview} onJump={setCurrent} agentId={agentId} agentName="Ledger" />
    </div>
  );
}

const meta = {
  title: "Components/Chat/PromptRuler",
  component: PromptRuler,
  tags: ["approved"],
  parameters: { vizier: { id: "X92", replaces: null } },
  args: { total: 9, current: 7, preview, onJump: () => {} },
} satisfies Meta<typeof PromptRuler>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A few prompts: a mark for each. Rest the pointer on it, then scroll. */
export const Few: Story = { render: () => <Live total={9} start={4} /> };

/** 1,240 prompts, thinned to the marks that fit. Once rolled, each mark is one prompt from the next. */
export const Many: Story = { render: () => <Live total={1240} start={411} /> };

/** Over a background the page's color eases in behind the marks, and they are brighter. */
export const OverABackground: Story = {
  render: () => (
    <div className="flex h-480 bg-panel">
      <BackdropPanel page="chat" backdrop={{ scene: "tide", strength: 100, play: false }}>
        <PromptRuler total={1240} current={700} preview={preview} onJump={() => {}} agentId="ledger" agentName="Ledger" />
      </BackdropPanel>
    </div>
  ),
};

/** The arrow keys roll it and Enter goes there; Escape closes it. */
export const WithTheKeys: Story = {
  render: () => <Live total={1240} start={411} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const ruler = canvas.getByRole("slider");
    ruler.focus();
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowUp}");
    await expect(ruler).toHaveAttribute("aria-valuenow", "413");
    await canvas.findByText("413 / 1,240");
    // Browsing leaves the conversation where it is.
    canvas.getByText("Reading prompt 412");
    await userEvent.keyboard("{Escape}");
    await expect(ruler).toHaveAttribute("aria-valuenow", "412");
    await userEvent.keyboard("{Home}{Enter}");
    await canvas.findByText("Reading prompt 1");
    await waitFor(() => expect(canvas.queryByText("1 / 1,240")).toBeNull());
  },
};

/** Typing finds a prompt, starting from the one being read. */
export const Finding: Story = {
  render: () => <Live total={27} start={10} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    canvas.getByRole("slider").focus();
    await userEvent.keyboard("bmkg");
    const field = canvas.getByRole("combobox");
    await expect(field).toHaveValue("bmkg");
    await expect(canvas.getAllByRole("option")).toHaveLength(3);
    await expect(canvas.getByRole("slider")).toHaveAttribute("aria-valuenow", "17");
    // Escape empties the field first.
    await userEvent.keyboard("{Escape}");
    await expect(field).toHaveValue("");
    await userEvent.type(field, "nothing like it");
    canvas.getByText("No prompts match");
    await userEvent.clear(field);
    await userEvent.type(field, "bmkg{ArrowDown}{Enter}");
    await canvas.findByText("Reading prompt 26");
    await expect(canvas.getByRole("slider")).toHaveFocus();
  },
};

/** The prompt being read is marked in the agent's color. */
export const InAgentColor: Story = {
  render: () => <Live total={40} start={12} />,
  decorators: [(Story) => <SigilProfilesProvider profiles={{ ledger: { color: "blue" } }}>{Story()}</SigilProfilesProvider>],
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll<HTMLElement>("[data-mark=reading]")];
    expect(marks).toHaveLength(1);
    expect(marks[0].style.backgroundColor).not.toBe("");
  },
};
