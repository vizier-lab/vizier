// Before the app: the first account as it is today, and the new step after it.
import { useState, type ReactNode } from "react";
import { Button, DotBoard, IconButton, TextField, Wordmark } from "../../src/index";
import { Editor, shuffled, type Chosen } from "./editor";
import { draw, lookOf } from "./face";
import { Face, go, save } from "./people";
import { Over } from "./shell";

/** webui's AuthFrame, without its GitHub link. */
const Frame = ({ children, over }: { children: ReactNode; over?: ReactNode }) => (
  <div className="relative flex min-h-0 min-w-0 flex-1 bg-shell p-12 text-fg max-lg:bg-panel max-lg:p-0">
    <div className="relative flex min-w-0 flex-1 overflow-hidden rounded-2xl surface-sheet max-lg:rounded-none max-lg:shadow-none">
      <DotBoard live header={<Wordmark size={28} state="live" />} footer={
        <div className="flex min-w-0 flex-1 items-center gap-16">
          <p className="flex min-w-0 flex-1 items-center gap-8 type-mono-xs text-faint"><span aria-hidden className="size-6 shrink-0 rounded-pill bg-live" /><span className="truncate">Server online · vizier.local · v0.20.5</span></p>
          <p className="type-small text-faint max-sm:hidden">Your own inner circle.</p>
        </div>
      }>{children}</DotBoard>
      <span aria-hidden className="pointer-events-none absolute inset-0 rounded-2xl sheet-edge max-lg:hidden" />
    </div>
    {over}
  </div>
);
const Heading = ({ title, children }: { title: string; children: ReactNode }) => (
  <div className="flex flex-col gap-6 text-center text-balance"><h1 className="type-display text-fg">{title}</h1><p className="type-ui-para text-muted">{children}</p></div>
);

export const Account = () => (
  <Frame>
    <form className="flex flex-col gap-16" onSubmit={(e) => { e.preventDefault(); go("n1"); }}>
      <Heading title="Welcome to Vizier">Create your admin account. You’ll be the superadmin of this Vizier.</Heading>
      <TextField label="Username" size="lg" defaultValue="danu" />
      <TextField label="Password" size="lg" type="password" defaultValue="correct horse" helper="At least 8 characters." />
      <TextField label="Confirm password" size="lg" type="password" defaultValue="correct horse" />
      <Button type="submit" variant="primary" size="lg" block>Create account</Button>
    </form>
  </Frame>
);

/** Shown once, to someone whose account is new. Nothing in it has to be answered. */
export function ThisIsYou({ phone }: { phone?: boolean }) {
  const id = "danu";
  const given: Chosen = { look: lookOf(id), photo: undefined };
  const [face, setFace] = useState(given);
  const [before, setBefore] = useState<Chosen>();
  const [name, setName] = useState(id);
  const [editing, setEditing] = useState(false);
  const enter = (c: Chosen, n: string) => { save({ ...c, name: n.trim() || id }); go(phone ? "ph" : "h2"); };
  const src = face.photo ?? draw(face.look);
  return (
    <Frame over={editing && (
      <Over flush={phone} onClose={() => setEditing(false)}>
        <Editor phone={phone} from={face} onDone={(c) => { if (c) { setFace(c); setBefore(undefined); } setEditing(false); }} />
      </Over>
    )}>
      <form className="flex flex-col gap-20" onSubmit={(e) => { e.preventDefault(); enter(face, name); }}>
        <Heading title="This is you">How people and agents here see you. You can change it any time.</Heading>
        {/* In a short window the face sits beside its buttons, so Continue stays in view. */}
        <div className="flex flex-col items-center gap-14 short:flex-row">
          <Face src={src} size={144} className="short:hidden" />
          <Face src={src} size={84} className="hidden short:block" />
          <div className="flex w-full min-w-0 flex-1 gap-8 short:flex-wrap">
            <Button icon="dice" className="flex-1" onClick={() => { setBefore(face); setFace({ look: shuffled(face.look) }); }}>Shuffle</Button>
            <IconButton icon="undo" aria-label="Undo shuffle" disabled={!before} onClick={() => { setFace(before!); setBefore(undefined); }} />
            <Button icon="pencil" className="flex-1 short:basis-full" onClick={() => setEditing(true)}>Customize</Button>
          </div>
        </div>
        <TextField label="Name" size="lg" value={name} maxLength={60} placeholder={id} helper="You still sign in as danu." onChange={(e) => setName(e.target.value)} />
        <div className="flex gap-10">
          <Button size="lg" onClick={() => enter(given, id)}>Skip</Button>
          <Button type="submit" variant="primary" size="lg" className="flex-1">Continue</Button>
        </div>
      </form>
    </Frame>
  );
}
