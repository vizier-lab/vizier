import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { MonthGrid, type MonthGridDay } from "./MonthGrid";

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

function month(selected: string, many = false): MonthGridDay[][] {
  return Array.from({ length: 5 }, (_, w) =>
    Array.from({ length: 7 }, (_, d) => {
      const n = w * 7 + d;
      const outside = n < 1 || n > 31;
      const day = n < 1 ? 30 : n > 31 ? n - 31 : n;
      const key = outside ? `outside-${n}` : `2026-12-${String(n).padStart(2, "0")}`;
      const report = !outside && d === 4;
      return {
        key,
        day,
        outside,
        today: n === 15,
        selected: key === selected,
        name: `${day} ${outside ? "of the next month" : "December"}`,
        entries: [
          ...(report ? [{ key: "report", title: "Weekly report", tone: n === 11 ? ("failed" as const) : n < 15 ? ("past" as const) : undefined }] : []),
          ...(n === 15 ? [{ key: "call", title: "Call the accountant" }] : []),
        ],
        more: many && !outside && d < 5 ? ((n * 7) % 5) + 1 : undefined,
      };
    }),
  );
}

const meta = {
  title: "Components/Data/Schedule",
  component: MonthGrid,
  tags: ["needs-review"],
  parameters: { vizier: { id: "D61", replaces: null } },
  args: { label: "December 2026", weekdays: WEEKDAYS, weeks: [], onSelectDay: () => {} },
  render: function Render(args) {
    const [day, setDay] = useState("2026-12-15");
    return (
      <div className="w-[944px] max-w-full">
        <MonthGrid {...args} weeks={month(day)} onSelectDay={setDay} />
      </div>
    );
  },
} satisfies Meta<typeof MonthGrid>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A few tasks: each is named on its day. Pressing a day selects it. */
export const Month: Story = {};

/** Many tasks: a day names a failure or a one-off, and counts the rest. */
export const Many: Story = {
  render: function Render(args) {
    const [day, setDay] = useState("2026-12-15");
    return (
      <div className="w-[944px] max-w-full">
        <MonthGrid {...args} weeks={month(day, true)} onSelectDay={setDay} />
      </div>
    );
  },
};

/** A phone's width: names become dots. */
export const Phone: Story = {
  render: function Render(args) {
    const [day, setDay] = useState("2026-12-15");
    return (
      <div className="w-[343px]">
        <MonthGrid {...args} weeks={month(day)} onSelectDay={setDay} />
      </div>
    );
  },
};
