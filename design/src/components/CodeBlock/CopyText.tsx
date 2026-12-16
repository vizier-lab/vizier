import { useState } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

/** The "Copy" of a block's header. It says "Copied" for 2 s after a successful copy. */
export function CopyText({ text, onCopy }: { text: string; onCopy?: () => void }) {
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
      className={cx("flex items-center gap-4 rounded-xs type-small-medium", copied ? "text-fg" : "text-faint hover:text-fg")}
    >
      <Icon name={copied ? "check" : "copy"} size={13} />
      <span aria-live="polite">{copied ? "Copied" : "Copy"}</span>
    </button>
  );
}
