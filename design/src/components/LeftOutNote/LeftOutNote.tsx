import { Notice } from "../Notice/Notice";

export type LeftOutItem = { name: string; reason: string };

export type LeftOutNoteProps = {
  agentName: string;
  items: LeftOutItem[];
};

/**
 * What an import leaves out because the person's role can't give it (X123). Those items stay
 * off the page; someone who may can add them later.
 */
export function LeftOutNote({ agentName, items }: LeftOutNoteProps) {
  if (items.length === 0) return null;
  return (
    <Notice title="Left out: your role can’t give an agent these">
      <ul className="flex flex-col gap-2">
        {items.map((item) => (
          <li key={`${item.name}:${item.reason}`}>
            <span className="text-fg">{item.name}</span>
            <span className="text-muted"> · {item.reason}</span>
          </li>
        ))}
      </ul>
      <p className="mt-4">Someone who can may add them to {agentName} later.</p>
    </Notice>
  );
}
