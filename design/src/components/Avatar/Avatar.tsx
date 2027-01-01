import { useState, type HTMLAttributes } from "react";
import BoringAvatar from "boring-avatars";
import { cx } from "../../lib/cx";
import { drawFace, lookOf, type Look } from "../../lib/face";
import { useSchemeColors } from "../../lib/useSchemeColors";

export type AvatarProps = {
  /** The person's name: the accessible name, and what the face is drawn from without an account. */
  name: string;
  /** Their account: draws the face that is theirs, and lets `AgentPortraits` show their card. */
  userId?: string;
  /** The face they saved; without one, the account's own. Needs `userId`. */
  look?: Look | null;
  /** A photo; the drawn face shows when absent, and when it doesn't load. */
  src?: string;
  /** xs 22 (chat, as an agent's Sigil), sm 26 (lists), md 40 (menus), lg 56 (profile header); then the sizes a face is chosen at: 84, 112, 144 and 200. */
  size?: keyof typeof SIZES;
  /** A rounded square like an agent's Sigil, instead of a circle. */
  square?: boolean;
};

const SIZES = {
  xs: { box: "size-22", px: 22, radius: 6 },
  sm: { box: "size-26", px: 26, radius: 7 },
  md: { box: "size-40", px: 40, radius: 10 },
  lg: { box: "size-56", px: 56, radius: 13 },
  xl: { box: "size-84", px: 84, radius: 20 },
  "2xl": { box: "size-112", px: 112, radius: 27 },
  "3xl": { box: "size-144", px: 144, radius: 34 },
  "4xl": { box: "size-200", px: 200, radius: 48 },
};

// Monochrome plus live, as hex (boring-avatars reads hex to pick the face colour, so no CSS variables):
// live, ink and four greys. Light-theme values, used in both themes: the face is a picture, not a
// surface. A colour scheme replaces them, in the same order, with live, ink, three palette hues and border.
export const AVATAR_COLORS = ["#059669", "#111114", "#3f3f46", "#6b6b76", "#a1a1aa", "#e4e4e7"];

/**
 * A person: their photo, or the face drawn for their account. Someone without an account, such as a
 * sender on Discord who never linked one, gets a plain beam drawn from their name. Agents use Sigil.
 */
export function Avatar({ name, userId, look, src, size = "md", square, className, style, ...rest }: AvatarProps & HTMLAttributes<HTMLSpanElement>) {
  const { box, px, radius } = SIZES[size];
  const colors = useSchemeColors() ?? AVATAR_COLORS;
  const [broken, setBroken] = useState<string>();
  return (
    <span
      role="img"
      aria-label={name}
      data-person={userId}
      className={cx(
        "relative inline-flex shrink-0 overflow-hidden bg-border select-none",
        square ? "border border-border-strong" : "rounded-pill",
        box,
        className,
      )}
      style={square ? { borderRadius: radius, ...style } : style}
      {...rest}
    >
      <span aria-hidden className="contents">
        {userId === undefined ? (
          <BoringAvatar name={name} variant="beam" size={px} colors={colors} square={square} />
        ) : (
          <img src={drawFace(lookOf(userId, look))} alt="" className="size-full" />
        )}
      </span>
      {src && src !== broken && <img src={src} alt="" onError={() => setBroken(src)} className="absolute inset-0 size-full object-cover" />}
    </span>
  );
}
