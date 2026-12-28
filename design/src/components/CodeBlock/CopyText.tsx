import { useState } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

/** The "Copy" of a block's header. It says "Copied" for 2 s after a successful copy. */
export function CopyText({ text, onCopy, quiet }: { text: string; onCopy?: () => void; /** Plain, beside other plain buttons. */ quiet?: boolean }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      onCopy?.();
      setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  };
  return (
    <button
      type="button"
      onClick={copy}
      className={cx(
        "flex items-center type-small-medium",
        quiet
          ? "gap-4 rounded-xs"
          : "key h-24 shrink-0 gap-6 rounded-sm border border-border-strong px-8 shadow-key transition-colors hover:bg-raised active:translate-y-1 active:shadow-none pointer-coarse:h-32",
        copied ? "text-fg" : quiet ? "text-faint hover:text-fg" : "text-muted hover:text-fg",
      )}
    >
      <Icon name={copied ? "check" : "copy"} size={13} />
      <span aria-live="polite">{copied ? "Copied" : "Copy"}</span>
    </button>
  );
}
