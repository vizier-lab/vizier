import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import type { AgentProfile, ProfileColor, ProfileStyle } from "../../lib/agentFace";
import { Button } from "../Button/Button";
import { Card } from "../Card/Card";
import { PatternHint, ProfileControls } from "../SigilPicker/SigilPicker";

export type ProfileCardProps = {
  agentId: string;
  profile?: AgentProfile;
  onStyle: (style: ProfileStyle) => void;
  onColor: (color: ProfileColor) => void;
  /** Another pattern; the caller makes the seed. */
  onReroll: () => void;
  /** Back to the pattern the agent id gives. */
  onResetSeed: () => void;
  className?: string;
};

/**
 * The Profile card of the new agent dialog: style, color and pattern for an agent that does
 * not exist yet. Below the width where the Preview card is hidden it shows the face itself.
 */
export function ProfileCard({ agentId, profile, onStyle, onColor, onReroll, onResetSeed, className }: ProfileCardProps) {
  return (
    <Card
      title="Profile"
      description="Its face in the rail and in chat."
      headerTrailing={
        <>
          <PatternHint seeded={!!profile?.seed} onReset={onResetSeed} className="max-sm:hidden" />
          <Button variant="secondary" size="sm" icon="dice" onClick={onReroll}>
            Reroll
          </Button>
        </>
      }
      className={className}
    >
      <div className={cx("flex items-center gap-12 lg:hidden")}>
        <Sigil agentId={agentId} profile={profile} size="lg" label="Agent face" />
        <PatternHint seeded={!!profile?.seed} onReset={onResetSeed} className="sm:hidden" />
      </div>
      <ProfileControls agentId={agentId} profile={profile} onStyle={onStyle} onColor={onColor} />
    </Card>
  );
}
