import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { moveRadio } from "../../lib/radioKeys";
import { PROFILE_STYLES, STYLE_LABEL, type AgentProfile, type ProfileStyle } from "../../lib/agentFace";

export type StyleTilesProps = {
  agentId: string;
  /** What each tile is drawn with: the agent's color and pattern, so a tile shows what choosing it gives. */
  profile?: AgentProfile;
  /** The agent has an uploaded picture, which is then the chosen tile. */
  picture?: boolean;
  onStyle: (style: ProfileStyle) => void;
  /** The Picture tile: the caller opens its file picker. */
  onPicture?: () => void;
  disabled?: boolean;
  className?: string;
};

/** The styles an agent's face can take, and the picture it can have instead. */
export function StyleTiles({ agentId, profile, picture = false, onStyle, onPicture, disabled, className }: StyleTilesProps) {
  const chosen = picture ? null : (profile?.style ?? "sigil");
  const tile =
    "flex w-62 flex-col items-center gap-4 rounded-lg border key py-6 type-small text-muted shadow-key enabled:hover:bg-surface aria-checked:translate-y-1 aria-checked:border-ink aria-checked:well aria-checked:text-fg aria-checked:shadow-well disabled:opacity-40";
  return (
    <div role="radiogroup" aria-label="Style" data-no-portrait className={cx("flex flex-wrap gap-6", className)}>
      {PROFILE_STYLES.map((style) => {
        const checked = chosen === style;
        return (
          <button
            key={style}
            type="button"
            role="radio"
            aria-checked={checked}
            aria-label={STYLE_LABEL[style]}
            tabIndex={checked ? 0 : -1}
            disabled={disabled}
            onClick={() => onStyle(style)}
            onKeyDown={moveRadio}
            className={cx(tile, "border-border-strong")}
          >
            <Sigil agentId={agentId} profile={{ ...profile, style }} size="tile" />
            {STYLE_LABEL[style]}
          </button>
        );
      })}
      {onPicture && (
        <button
          type="button"
          role="radio"
          aria-checked={picture}
          aria-label="Picture"
          data-opens
          tabIndex={picture ? 0 : -1}
          disabled={disabled}
          onClick={onPicture}
          onKeyDown={moveRadio}
          className={cx(tile, "border-border-strong")}
        >
          <span className="grid size-44 place-items-center rounded-lg border border-dashed border-border-strong text-faint">
            <Icon name="image" size={17} />
          </span>
          Picture
        </button>
      )}
    </div>
  );
}
