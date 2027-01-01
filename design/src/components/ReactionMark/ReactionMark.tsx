export type ReactionMarkProps = {
  emoji: string;
  /** Who reacted: "Aria". */
  who: string;
};

/** A reaction with nothing to press: the emoji alone, naming who on hover. */
export function ReactionMark({ emoji, who }: ReactionMarkProps) {
  return (
    <span
      role="img"
      title={who}
      aria-label={`${emoji} from ${who}`}
      className="inline-flex h-23 items-center rounded-pill border border-border-strong bg-surface px-8 type-small"
    >
      {emoji}
    </span>
  );
}
