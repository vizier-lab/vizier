import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { moveRadio } from "../../lib/radioKeys";
import { useAgentColors } from "../../lib/useSchemeColors";
import { AGENT_SLOTS, COLOR_LABEL, dotColor, plainSigil, themeEnds, type ProfileColor } from "../../lib/agentFace";

export type ColorSwatchesProps = {
  /** Defaults to plain. */
  value?: ProfileColor;
  onChange: (color: ProfileColor) => void;
  /** Dimmed and inert, as while a picture stands in for the generated face. */
  disabled?: boolean;
  className?: string;
};

// A plain swatch is five dots in a plain sigil's black and white.
const PLAIN_DOTS = [
  [4, 4],
  [12, 4],
  [4, 12],
  [12, 12],
  [8, 8],
] as const;

/** Plain and the eight accent slots, each in the theme the viewer is using. */
export function ColorSwatches({ value = "plain", onChange, disabled, className }: ColorSwatchesProps) {
  const tokens = useAgentColors();
  const ends = tokens ? themeEnds(tokens) : null;
  const plain = tokens ? plainSigil(tokens) : null;
  const options: ProfileColor[] = ["plain", ...AGENT_SLOTS];
  return (
    <div role="radiogroup" aria-label="Color" aria-disabled={disabled || undefined} className={cx("flex flex-wrap gap-8", className)}>
      {options.map((color) => {
        const checked = value === color;
        const shade = color !== "plain" && tokens ? tokens.slots[color] : undefined;
        return (
          <button
            key={color}
            type="button"
            role="radio"
            aria-checked={checked}
            aria-label={COLOR_LABEL[color]}
            title={COLOR_LABEL[color]}
            tabIndex={checked ? 0 : -1}
            disabled={disabled}
            onClick={() => onChange(color)}
            onKeyDown={moveRadio}
            className={cx(
              "relative grid size-28 place-items-center rounded-md disabled:opacity-40",
              checked ? "translate-y-1 shadow-well" : "shadow-key",
              color === "plain" ? "border border-border-strong bg-ground" : !shade && "bg-border",
              checked && "outline-2 outline-offset-2 outline-ink",
            )}
            style={shade ? { backgroundColor: shade } : color === "plain" && plain ? { backgroundColor: plain.ground } : undefined}
          >
            {color === "plain" ? (
              <svg viewBox="0 0 16 16" width={16} height={16} aria-hidden>
                {PLAIN_DOTS.map(([x, y]) => (
                  <circle key={`${x}-${y}`} cx={x} cy={y} r={1.4} className="fill-fg" style={plain ? { fill: plain.dots } : undefined} />
                ))}
              </svg>
            ) : (
              checked &&
              shade &&
              ends && <Icon name="check" size={14} style={{ color: dotColor(shade, ends.light, ends.dark) }} />
            )}
          </button>
        );
      })}
    </div>
  );
}
