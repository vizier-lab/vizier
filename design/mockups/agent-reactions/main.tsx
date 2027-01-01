// Personal chat › Reactions: an agent's emoji on the corner of the person's bubble. Everything is the real
// component except ReactPill, the one new piece. Send a message to see a reaction arrive.
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  ActivityTrail, AgentHeader, AgentReply, CallGlyphIcon, Composer, MotionProvider, PageBar, PageCrown, Prose, Reaction, Sigil,
  SigilProfilesProvider, TopicHeader, TrailCall, UserMessage, type IconName,
} from "../../src/index";
import "./mock.css";

/** Emoji → who reacted. "you" is the person; anyone else is an agent. */
type Reacts = Record<string, string[]>;

/** Not a button under your own message: there is nothing to press. */
function ReactPill({ reacts }: { reacts: Reacts }) {
  return (
    <div className="absolute -bottom-13 left-8 flex w-max items-center gap-4">
      {Object.entries(reacts).map(([emoji, by]) => {
        const agents = by.filter((x) => x !== "you");
        const names = by.map((x) => (x === "you" ? "You" : "Aria")).join(", ");
        return (
          <span key={emoji} role="img" title={names} aria-label={`${emoji} from ${names}`} className="inline-flex h-23 animate-rise-in items-center gap-4 rounded-pill border border-border-strong bg-surface px-8 motion-reduce:animate-none">
            <span aria-hidden className="type-small">{emoji}</span>
            {agents.map((id) => <span key={id} aria-hidden className="inline-flex" style={{ zoom: 0.64 }}><Sigil agentId={id} size="sm" /></span>)}
            {by.length > agents.length && <span aria-hidden className="type-mono-xs text-fg">{by.length}</span>}
          </span>
        );
      })}
    </div>
  );
}

const Said = ({ time, text, reacts }: { time: string; text: string; reacts?: Reacts }) => (
  // Built for real, UserMessage takes `reactions` and puts them on its own bubble.
  <UserMessage name="You" seed="you" time={time} className={reacts && "[&_[data-bubble]]:relative [&_[data-bubble]]:mb-13"}>
    <p>{text}</p>
    {reacts && <ReactPill reacts={reacts} />}
  </UserMessage>
);

type Call = { icon: IconName; label: string; time?: string };
function Answer({ time, calls, live, children }: { time: string; calls?: Call[]; live?: boolean; children?: string }) {
  return (
    <div className="flex flex-col gap-8">
      <AgentHeader agentId="aria" name="Aria" live working={live} time={time} />
      {calls && (
        <ActivityTrail state={live ? "live" : "done"} agentId="aria" agentName="Aria" title={live ? "Comparing hotels" : "worked"} counts={live ? undefined : "8.1s"} tools={calls.map((c, i) => <CallGlyphIcon key={i} glyph={{ icon: c.icon }} size={13} />)} defaultExpanded={live}>
          {calls.map((c, i) => <TrailCall key={c.label} agentId="aria" label={c.label} icon={<CallGlyphIcon glyph={{ icon: c.icon }} size={13} />} duration={c.time} state={live && i === calls.length - 1 ? "running" : "done"} />)}
        </ActivityTrail>
      )}
      {children && (
        <AgentReply onReply={() => {}} onCopy={() => {}} reactions={<Reaction emoji="👍" count={1} mine onClick={() => {}} />}>
          <Prose><p>{children}</p></Prose>
        </AgentReply>
      )}
    </div>
  );
}

const now = () => new Date().toTimeString().slice(0, 5);

function Chat() {
  const [sent, setSent] = useState<{ time: string; text: string; reacts?: Reacts }[]>([]);
  const [text, setText] = useState("");
  const timers = useRef<number[]>([]);
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => { end.current?.scrollIntoView(); }, [sent.length]);
  useEffect(() => () => timers.current.forEach(clearTimeout), []);
  const send = () => {
    if (!text.trim()) return;
    const at = sent.length;
    setSent([...sent, { time: now(), text: text.trim() }]);
    setText("");
    timers.current.push(window.setTimeout(() => setSent((l) => l.map((m, i) => (i === at ? { ...m, reacts: { "👍": ["aria"] } } : m))), 1200));
  };
  return (
    <div data-chat-area className="relative isolate flex h-dvh flex-col bg-panel text-fg">
      <PageCrown agentId="aria" />
      <div className="absolute inset-x-0 top-0 z-20">
        <PageBar><TopicHeader topic="Trip to Yogyakarta" /></PageBar>
      </div>
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-24 pt-80">
        <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-20 pb-24">
          <Said time="19:02" text="Find me a train to Yogyakarta on Friday after 5 pm." />
          <Answer time="19:02" calls={[{ icon: "globe", label: "Look up Friday’s trains", time: "6.2s" }]}>There’s one at 17.30 that arrives at 23.48, and one at 20.15 that arrives at 02.40. I’d take the first.</Answer>
          {/* A reaction is the whole answer: no reply follows. */}
          <Said time="19:05" text="17.30 it is, I’ve booked it." reacts={{ "🎉": ["aria"] }} />
          {/* Work done: 👀 was taken back for ✅, and reacting is no step of the trail. */}
          <Said time="19:06" text="Put it in my calendar, and from now on give times in 24-hour format." reacts={{ "✅": ["aria"] }} />
          <Answer time="19:06" calls={[{ icon: "file-text", label: "Add the train to the calendar", time: "2.4s" }]}>Added: Friday, 17.30 to 23.48.</Answer>
          {/* Still working: the reaction is already there. */}
          <Said time="19:08" text="Now find a hotel near Tugu station, two nights." reacts={{ "👀": ["aria"] }} />
          <Answer time="19:08" live calls={[{ icon: "globe", label: "Search hotels near Tugu", time: "3.8s" }, { icon: "globe", label: "Check prices for two nights" }]} />
          {/* Sent mid-turn: read at the next step and reacted to, without stopping. */}
          <Said time="19:09" text="Under 600k a night, please." reacts={{ "👍": ["aria"] }} />
          {sent.map((m, i) => <Said key={i} {...m} />)}
          <div ref={end} />
        </div>
      </div>
      <div className="shrink-0 px-24 pt-8 pb-16">
        <div className="mx-auto w-full max-w-[calc(var(--container-4xl)+28px)]">
          <Composer agentId="aria" agentName="Aria" value={text} onValueChange={setText} onSend={send} onAttach={() => {}} onMic={() => {}} mic />
        </div>
      </div>
    </div>
  );
}

const html = document.documentElement;
html.dataset.theme = new URLSearchParams(location.search).get("theme") ?? (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");
createRoot(document.getElementById("root")!).render(
  <MotionProvider><SigilProfilesProvider profiles={{ aria: { style: "sigil", color: "blue" } }}><Chat /></SigilProfilesProvider></MotionProvider>,
);
