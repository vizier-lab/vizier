// The mockup's people, what the signed-in one has saved, and the card that shows a person.
import { useEffect, useState, type HTMLAttributes, type ReactNode } from "react";
import { AgentPortrait, Badge, Icon, Sigil } from "../../src/index";
import { useHoverCard } from "../../src/lib/useHoverCard";
import { draw, lookOf, type Look } from "./face";

export const go = (id: string) => { location.hash = id; };

export type Profile = { id: string; name: string; role: string; bio: string; notes: string; aliases: string; look: Look; photo?: string; /** The agents you both may use. */ agents: string[] };
const kept: { people: Profile[] } = {
  people: [
    { id: "danu", name: "Danu", role: "Owner", bio: "Builds Vizier. Ask me about releases and the desktop app.", notes: "I write Rust and TypeScript. Keep answers short and show the command before the explanation. I’m in Jakarta.", aliases: "dan", look: { ...lookOf("danu"), hair: "variant36", eyes: "variant18", eyebrows: "variant10", mouth: "happy04", glasses: "variant02", ground: "#c4dbee" }, agents: ["aria", "milo", "nori"] },
    { id: "rina", name: "Rina Hartono", role: "Member", bio: "Plans what ships and when. Best reached before lunch.", notes: "", aliases: "", look: { ...lookOf("rina"), hair: "variant12", eyes: "variant05", mouth: "happy10", glasses: null, hairColor: "#4a2c1d", skin: "#ecc8a5", ground: "#f0cfd0" }, agents: ["aria", "milo"] },
    { id: "bayu", name: "bayu", role: "Member", bio: "", notes: "", aliases: "", look: lookOf("bayu"), agents: ["milo"] },
    { id: "maya", name: "Maya", role: "Guest", bio: "Designs the website and the app’s icons, and draws most of what you see in the release notes every month.", notes: "", aliases: "", look: { ...lookOf("maya"), hairAccessories: "flowers", hairColor: "#6d3a5d", ground: "#d8cfee" }, agents: [] },
  ],
};
const changed = () => dispatchEvent(new Event("people"));
export function usePeople() {
  const [, tick] = useState(0);
  useEffect(() => {
    const on = () => tick((n) => n + 1);
    addEventListener("people", on);
    return () => removeEventListener("people", on);
  }, []);
  return kept.people;
}
export const person = (id: string) => kept.people.find((p) => p.id === id);
export function save(change: Partial<Profile>) {
  kept.people = kept.people.map((p) => (p.id === "danu" ? { ...p, ...change } : p));
  changed();
}
export const faceOf = (p: Profile, wide?: boolean) => p.photo ?? draw(p.look, wide);

/** A person's face at any size, square as an agent's. */
export const Face = ({ src, size, className = "" }: { src: string; size: number; className?: string }) => (
  <img src={src} alt="" width={size} height={size} className={`shrink-0 border border-border-strong object-cover ${className}`} style={{ borderRadius: Math.round(size * 0.24) }} />
);

/** Agents drawn on a card, the ones you talked to last; the number beside them counts them all. */
const FACES = 4;

/**
 * Who a person is, as a card: an agent's portrait with a person in it. The same size, glass and
 * order of lines. The name keeps the text color, which is how a person's card differs from an agent's.
 */
export function PersonPortrait({ p, className = "", ...rest }: { p: Profile } & HTMLAttributes<HTMLDivElement>) {
  const face = <img src={faceOf(p, true)} alt="" className="size-full object-cover" />;
  return (
    <div className={`relative h-336 w-240 shrink-0 overflow-hidden rounded-2xl surface-glass ${className}`} {...rest}>
      <span aria-hidden className="absolute -inset-20 portrait-glow">{face}</span>
      <span aria-hidden className="absolute inset-0 portrait-shade" />
      <span aria-hidden className="absolute inset-0 portrait-dots" />
      <div className="absolute inset-x-0 top-0 h-240 portrait-melt">{face}</div>
      <div className="absolute inset-x-0 bottom-0 flex min-w-0 flex-col px-16 pb-14">
        <div className="flex min-w-0 items-center gap-8">
          <span className="min-w-0 truncate type-title text-fg">{p.name}</span>
        </div>
        <div className="mt-2 flex min-w-0 items-baseline gap-6">
          <span className="min-w-0 truncate type-mono-xs text-muted">@{p.id}</span>
          <span aria-hidden className="shrink-0 type-mono-xs text-faint">·</span>
          <span className="shrink-0 type-small text-muted">{p.role}</span>
        </div>
        {p.bio && <p className="mt-4 line-clamp-4 type-small-para wrap-anywhere text-soft">{p.bio}</p>}
        {p.agents.length > 0 && (
          <>
            <span aria-hidden className="dotted-rule mt-8 mb-6 h-4 flex-none" />
            <div className="flex items-center gap-6">
              {p.agents.slice(0, FACES).map((id) => <Sigil key={id} agentId={id} size="sm" />)}
              <span className="type-small text-muted">{p.agents.length === 1 ? "1 agent" : `${p.agents.length.toLocaleString("en")} agents`}</span>
            </div>
          </>
        )}
      </div>
      <span aria-hidden className="pointer-events-none absolute inset-0 rounded-2xl portrait-edge" />
    </div>
  );
}

const AGENT_CARD: Record<string, ReactNode> = {
  aria: <AgentPortrait agentId="aria" name="Aria" description="Keeps the plan, the calendar and the notes." model="Claude Sonnet 5.6" owner="danu" capabilities={["memory", "skills", "schedule", "web", "dreams"]} managesAgents />,
  milo: <AgentPortrait agentId="milo" name="Milo" description="Builds, tests and looks after the release." model="GPT-5" owner="danu" capabilities={["memory", "skills", "schedule", "commands"]} />,
  nori: <AgentPortrait agentId="nori" name="Nori" description="Writes and edits." model="Claude Haiku 5.5" owner="danu" capabilities={["memory", "skills", "docs"]} />,
};
export const agentCard = (id: string) => AGENT_CARD[id];

/** What under the pointer is a person: something marked `data-person`, or the face or name over their message. */
function find(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof Element) || target.closest("[data-no-portrait]")) return null;
  const agent = target.closest<HTMLElement>("[data-agent]");
  if (agent) return agent.parentElement?.closest<HTMLElement>("[data-agent]") ?? agent;
  return target.closest<HTMLElement>("[data-person], [data-by] [data-meta] > [role=img], [data-by] [data-meta] > .type-body-strong");
}
const who = (on: HTMLElement) => on.dataset.person ?? on.closest<HTMLElement>("[data-by]")?.dataset.by;

/** AgentPortraits, for people as well. */
export function Cards({ children }: { children: ReactNode }) {
  usePeople();
  const cardFor = (on: HTMLElement) => {
    if (on.dataset.agent) return agentCard(on.dataset.agent) ?? null;
    const p = person(who(on) ?? "");
    return p ? <PersonPortrait p={p} /> : null;
  };
  const card = useHoverCard({
    find,
    focusable: "[data-agent], [data-person]",
    rest: (on) => (on.matches("a, button") ? 200 : 400),
    place: (on) => {
      if (!cardFor(on)) return null;
      const r = on.getBoundingClientRect();
      const right = r.right + 10;
      const left = right + 248 <= innerWidth ? right : r.left - 250;
      return { left: Math.max(8, left), top: Math.max(8, Math.min(r.top - 8, innerHeight - 344)) };
    },
    card: cardFor,
  });
  return <>{children}{card}</>;
}

/** Opens a card by itself, so a screen shows it without the pointer. */
export function useShown(selector: string) {
  useEffect(() => {
    const t = setTimeout(() => document.querySelector(selector)?.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, pointerType: "mouse" })), 300);
    return () => clearTimeout(t);
  }, [selector]);
}

export const Role = ({ children }: { children: ReactNode }) => <Badge tone="rank">{children}</Badge>;
export const Pencil = () => (
  <span aria-hidden className="absolute -right-4 -bottom-4 inline-flex size-22 items-center justify-center rounded-full border border-border-strong bg-ground text-muted group-hover:text-fg"><Icon name="pencil" size={11} /></span>
);
