import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { Button } from "../Button/Button";
import { Kbd } from "../Kbd/Kbd";
import { ListItem } from "../ListItem/ListItem";
import { HighlightMatch, Picker, PickerAction } from "../Picker/Picker";
import { SearchDialog } from "./SearchDialog";

const meta = {
  title: "Components/Actions & inputs/SearchDialog",
  component: SearchDialog,
  parameters: {
    vizier: { id: "X125", replaces: null },
    docs: {
      description: {
        component:
          "The box search opens in: 600px near the top over a scrim, or the whole screen on a phone. Holds a Picker with `fill`. Escape, a press outside and, on a phone, Cancel close it.",
      },
    },
  },
} satisfies Meta<typeof SearchDialog>;

export default meta;
type Story = StoryObj<typeof meta>;

const pages = ["API keys", "Providers", "Appearance", "Users", "Roles"];

function Demo({ sheet }: { sheet?: boolean }) {
  const [open, setOpen] = useState(true);
  const [q, setQ] = useState("");
  return (
    <div className="h-560">
      <Button onClick={() => setOpen(true)}>Open search</Button>
      <SearchDialog open={open} onOpenChange={setOpen} label="Search" sheet={sheet}>
        <Picker
          fill
          label="Results"
          itemHeight={sheet ? 52 : 40}
          search={{
            placeholder: "Search every agent",
            value: q,
            onChange: setQ,
            autoFocus: true,
            suffix: sheet ? <PickerAction onClick={() => setOpen(false)}>Cancel</PickerAction> : undefined,
          }}
          sections={[{ label: "Pages", items: pages.filter((p) => p.toLowerCase().includes(q.toLowerCase())) }]}
          getKey={(p) => p}
          renderItem={(p, { query }) => <ListItem shape="bare" className="w-full" title={<HighlightMatch text={p} query={query} />} />}
          onSelect={() => setOpen(false)}
          empty="Nothing found"
          footer={
            sheet ? undefined : (
              <span className="flex w-full items-center justify-between">
                <PickerAction icon="plus">New chat with Pele</PickerAction>
                <span className="flex items-center gap-6 type-small text-faint">
                  <Kbd>tab</Kbd> filter <Kbd>&gt;</Kbd> commands
                </span>
              </span>
            )
          }
        />
      </SearchDialog>
    </div>
  );
}

export const Box: Story = { args: {} as never, render: () => <Demo /> };
export const Sheet: Story = { args: {} as never, render: () => <Demo sheet /> };
