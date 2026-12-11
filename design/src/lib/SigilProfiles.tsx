import { createContext, useContext, type ReactNode } from "react";
import type { AgentProfile } from "./agentFace";

/** Each agent's profile by id. A `Sigil` with only an agent id looks its face up here. */
export type SigilProfileMap = ReadonlyMap<string, AgentProfile> | Readonly<Record<string, AgentProfile | undefined>>;

const SigilProfiles = createContext<SigilProfileMap | null>(null);

/**
 * Tells every `Sigil` below it which face each agent has, so the many places that draw one from
 * just an id need no new prop. An agent that isn't listed draws the plain sigil.
 */
export function SigilProfilesProvider({ profiles, children }: { profiles: SigilProfileMap; children: ReactNode }) {
  return <SigilProfiles.Provider value={profiles}>{children}</SigilProfiles.Provider>;
}

/** The profile the surrounding provider has for this agent, if any. */
export function useSigilProfile(agentId: string): AgentProfile | undefined {
  const profiles = useContext(SigilProfiles);
  if (!profiles) return undefined;
  return profiles instanceof Map ? profiles.get(agentId) : (profiles as Record<string, AgentProfile | undefined>)[agentId];
}
