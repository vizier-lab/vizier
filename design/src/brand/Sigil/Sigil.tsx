import type { HTMLAttributes } from "react";
import BoringAvatar from "boring-avatars";
import { rippleDelay } from "../../components/DotGrid/DotGrid";
import { cx } from "../../lib/cx";
import { useAgentColors } from "../../lib/useSchemeColors";
import { useSigilProfile } from "../../lib/SigilProfiles";
import { dotColor, mixHex, plainSigil, resolveProfile, themeEnds, toneRamp, type AgentProfile, type ProfileStyle } from "../../lib/agentFace";
import { sigilCells, sigilSignalCell } from "./sigilCells";

export type SigilSize = "mini" | "xs" | "sm" | "md" | "tile" | "rail" | "lg" | "xl";

export type SigilProps = {
  /** The agent id the pattern is drawn from, unless the profile gives a seed. */
  agentId: string;
  /** How the face looks. Defaults to the profile the surrounding `SigilProfilesProvider` has for this agent, then to the plain sigil. */
  profile?: AgentProfile;
  /** mini 15 (inside a folder tile on the rail), xs 14 (a line naming an agent), sm 22 (chat), md 34 (switcher, cards), tile 44 (a style choice), rail 42 (the app rail), lg 64 (new agent preview), xl 86 (config identity). */
  size?: SigilSize;
  /** Turns the signal dot emerald while the agent is live. Only a sigil has one. */
  live?: boolean;
  /** The agent is at work: its dots light in a ripple from the middle. A pattern or a picture has no dots and stays still. */
  working?: boolean;
  /** A picture the agent was given: drawn in place of the pattern, so there is no signal dot to show it live. */
  image?: string;
  /**
   * On the rail, what the face sits in. A `key`'s face fills it. In
   * a `well` a plain face is only its dots, and one with a fill of its own is smaller, so the well shows around it.
   */
  seat?: "key" | "well";
  /** Accessible name, e.g. the agent's name. Decorative when omitted. */
  label?: string;
} & HTMLAttributes<HTMLSpanElement>;

// Outer box, inner grid and corner radius in px, from the drawn Sm and Md.
export const SIGIL_SIZES: Record<SigilSize, { box: number; grid: number; radius: number }> = {
  mini: { box: 15, grid: 11, radius: 4 },
  xs: { box: 14, grid: 10, radius: 4 },
  sm: { box: 22, grid: 16, radius: 6 },
  md: { box: 34, grid: 25, radius: 7.5 },
  tile: { box: 44, grid: 32, radius: 10 },
  rail: { box: 42, grid: 31, radius: 9 },
  lg: { box: 64, grid: 47, radius: 14 },
  xl: { box: 86, grid: 63, radius: 19 },
};

/** The styles boring-avatars draws; the sigil is drawn here. */
const GENERATED: Record<Exclude<ProfileStyle, "sigil">, "bauhaus" | "ring" | "pixel"> = {
  bauhaus: "bauhaus",
  ring: "ring",
  pixel: "pixel",
};

/** An agent's face: the 8×8 identicon by default, or the style, color and pattern its owner chose (B3). */
export function Sigil({ agentId, profile, size = "md", live = false, working = false, image, seat, label, className, style, ...rest }: SigilProps) {
  const known = useSigilProfile(agentId);
  const face = resolveProfile(profile ?? known, agentId);
  const tokens = useAgentColors();

  // Color needs the theme's resolved values; without them (no stylesheet) the face stays plain.
  const shade = face.color !== "plain" && tokens ? tokens.slots[face.color] : null;
  const ends = tokens ? themeEnds(tokens) : null;
  const dots = shade && ends ? dotColor(shade, ends.light, ends.dark) : null;
  const edge = shade && ends ? mixHex(shade, ends.dark, 0.2) : null;

  const drawn = !image && face.style !== "sigil" && tokens ? face.style : null;
  const cells = !image && !drawn ? sigilCells(face.seed) : null;
  const plain = cells && !shade && tokens ? plainSigil(tokens) : null;
  const bare = seat === "well" && !!cells && !shade;
  const { box, grid, radius } = SIGIL_SIZES[seat === "well" && !bare ? "md" : size];
  const signal = live && cells ? sigilSignalCell(cells) : -1;

  return (
    <span
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      className={cx(
        "inline-flex shrink-0 items-center justify-center overflow-hidden border",
        bare ? "border-transparent" : shade ? undefined : "border-border-strong bg-ground",
        // The key around it draws the edge.
        seat === "key" && "border-0",
        className,
      )}
      style={{
        width: box,
        height: box,
        borderRadius: radius,
        ...(shade && !image ? { backgroundColor: shade, borderColor: edge ?? undefined } : null),
        ...(plain && !bare ? { backgroundColor: plain.ground } : null),
        ...(seat === "key" ? { width: "100%", height: "100%", borderRadius: "inherit" } : null),
        ...style,
      }}
      {...rest}
    >
      {image ? (
        <img src={image} alt="" draggable={false} className="size-full object-cover" />
      ) : drawn && tokens ? (
        <span aria-hidden className="contents">
          <BoringAvatar name={face.seed} variant={GENERATED[drawn]} size={box} square colors={toneRamp(shade, tokens)} />
        </span>
      ) : (
        /* 8 cells of 2 units; dots are 1.4 units wide. The signal dot gets a ring in the dot color on a colored face, so it shows on green and cyan. */
        <svg viewBox="0 0 16 16" width={grid} height={grid} aria-hidden>
          {cells?.map((lit, i) =>
            lit ? (
              <circle
                key={i}
                cx={(i % 8) * 2 + 1}
                cy={Math.floor(i / 8) * 2 + 1}
                r={i === signal && dots ? 0.8 : 0.7}
                className={cx(i === signal ? "fill-live" : dots ? undefined : "fill-fg", working && "animate-dot-ripple motion-reduce:animate-none")}
                style={{ ...(i !== signal && (dots ?? plain) ? { fill: dots ?? plain?.dots } : null), ...(working ? { animationDelay: rippleDelay(i) } : null) }}
                stroke={i === signal && dots ? dots : undefined}
                strokeWidth={i === signal && dots ? 0.28 : undefined}
              />
            ) : null,
          )}
        </svg>
      )}
    </span>
  );
}
