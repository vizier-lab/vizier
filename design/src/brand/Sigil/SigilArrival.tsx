import { useEffect, useState, type CSSProperties } from "react";
import { DotGrid } from "../../components/DotGrid/DotGrid";
import { cx } from "../../lib/cx";
import { resolveProfile } from "../../lib/agentFace";
import { useSigilProfile } from "../../lib/SigilProfiles";
import { SIGIL_SIZES, Sigil, type SigilProps } from "./Sigil";

/**
 * A new agent's face, once: the dots that flickered while it was made go out as the face shows
 * through dots in the same places, which grow until they join. It works for any face, since the
 * face is only uncovered: a pattern or a picture is seen through the dots first. A picture that is
 * still loading keeps the dots flickering.
 */
export function SigilArrival({ onArrived, ...face }: SigilProps & { onArrived?: () => void }) {
  const { agentId, profile, image, seat, size = "md" } = face;
  const [loaded, setLoaded] = useState<string>();
  useEffect(() => {
    if (!image) return;
    let here = true;
    const picture = new Image();
    // One that can't be loaded arrives too: the face then shows what it always shows for it.
    picture.onload = picture.onerror = () => here && setLoaded(image);
    picture.src = image;
    return () => void (here = false);
  }, [image]);
  const known = useSigilProfile(agentId);
  const look = resolveProfile(profile ?? known, agentId);
  const plain = !image && look.style === "sigil" && look.color === "plain";
  const { box, grid } = SIGIL_SIZES[seat === "well" && !plain ? "md" : size];
  const ready = !image || loaded === image;
  return (
    <span className="relative inline-flex size-full items-center justify-center" style={{ borderRadius: "inherit" }}>
      {ready && (
        <span
          onAnimationEnd={(e) => e.target === e.currentTarget && onArrived?.()}
          className={cx(
            "inline-flex animate-face-arrive items-center justify-center motion-reduce:animate-none",
            // A plain face is dots already, in the same places: it only fades in.
            !plain && "face-dots",
            seat === "key" && "size-full",
          )}
          style={{ "--face-pitch": `${grid / 8}px`, borderRadius: "inherit", ...(seat === "key" ? null : { width: box, height: box }) } as CSSProperties}
        >
          <Sigil {...face} />
        </span>
      )}
      <span aria-hidden className="pointer-events-none absolute inset-0 flex items-center justify-center">
        <DotGrid size={grid} motion="flicker" leaving={ready} />
      </span>
    </span>
  );
}
