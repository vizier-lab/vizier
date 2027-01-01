import { useState, type ReactNode } from "react";
import { AgentHeader, AgentReply, Avatar, Button, Composer, ContextButton, EntryList, EntryRow, IconButton, IntegrationLogo, MenuItem, MobileTopBar, MoreMenu, PageBar, PageCrown, PageHeader, Prose, SaveBar, SettingsSection, Textarea, TextField, TopicHeader, UserMessage } from "../../src/index";
import { Editor } from "./editor";
import { draw, lookOf } from "./face";
import { Account, ThisIsYou } from "./welcome";
import { agentCard, Face, faceOf, go, Pencil, person, PersonPortrait, save, usePeople, useShown, type Profile } from "./people";
import { Bell, Over, Page } from "./shell";

const FIELDS = ["name", "aliases", "bio", "notes"] as const;

function ProfileForm({ phone }: { phone?: boolean }) {
  usePeople();
  const me = person("danu")!;
  const [draft, setDraft] = useState<Partial<Profile>>({});
  const now = { ...me, ...draft };
  const dirty = FIELDS.some((f) => now[f] !== me[f]);
  const put = (f: (typeof FIELDS)[number]) => (e: { target: { value: string } }) => setDraft({ ...draft, [f]: e.target.value });
  return (
    <>
      <div className="@container/profile">
      <div className="flex items-start gap-32 @min-[940px]/profile:gap-40">
      <div className="flex min-w-0 flex-1 flex-col [&>section:first-child]:pt-8">
        <SettingsSection title="You">
          <div className="flex items-start gap-20">
            <button type="button" data-no-portrait aria-label="Change your avatar" title="Change your avatar" onClick={() => go(phone ? "pe" : "u2")} className="group relative mt-4 flex shrink-0 rounded-2xl @min-[890px]/profile:hidden focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-live">
              <Face src={faceOf(me)} size={80} /><Pencil />
            </button>
            <div className="flex min-w-0 flex-1 flex-col gap-14">
              <TextField label="Name" value={now.name} maxLength={60} placeholder={me.id} helper="What people and agents call you." onChange={put("name")} />
              <TextField label="Username" value={me.id} mono locked helper="You sign in with it, and people mention you as @danu." />
            </div>
          </div>
          <TextField label="Other names" value={now.aliases} helper="Nicknames and the like, comma-separated. Agents know these are you." onChange={put("aliases")} />
          <Textarea label="Bio" rows={3} maxLength={120} value={now.bio} placeholder="What you do, or what to ask you about." helper="On your card. Everyone on this Vizier can read it, and so can agents." onChange={put("bio")} />
        </SettingsSection>
        <SettingsSection title="For agents" description="Write it once, and every agent knows.">
          <Textarea label="What agents should know about you" rows={5} maxLength={2000} value={now.notes} placeholder="Your work, how you like answers, where you are." helper="Every agent you talk to reads this, also one that belongs to someone else. It isn’t on your card." onChange={put("notes")} />
        </SettingsSection>
        <SettingsSection title="Connected accounts" description="So agents know your messages are yours.">
          <EntryList aria-label="Connected accounts">
            <EntryRow lead={<IntegrationLogo kind="discord" size={24} aria-hidden />} name="Discord" detail="@danu" fact="Since 3 December 2026" action={<MoreMenu label="More for Discord" size="sm"><MenuItem label="Unlink" tone="danger" /></MoreMenu>} />
            <EntryRow lead={<IntegrationLogo kind="telegram" size={24} aria-hidden className="opacity-40" />} name="Telegram" fact="Not connected" off />
          </EntryList>
        </SettingsSection>
        <SettingsSection title="Password"><Button className="self-start">Change password</Button></SettingsSection>
      </div>
      {/* Beside the form where there is room; narrower, the small face in the form is the way to the editor. */}
      <aside aria-label="Your card" className="sticky top-24 hidden w-240 shrink-0 flex-col gap-14 pt-8 @min-[890px]/profile:flex">
        <PersonPortrait p={{ ...now, name: now.name.trim() || me.id }} />
        <Button icon="pencil" className="w-full" onClick={() => go("u2")}>Change avatar</Button>
        <p className="type-small text-faint">People see this card when they rest on your name or face.</p>
      </aside>
      </div>
      </div>
      {dirty && <SaveBar message="Your profile has changed." className="mt-auto -mb-20 sm:-mb-24" onDiscard={() => setDraft({})} onSave={() => { save({ name: now.name.trim() || me.id, aliases: now.aliases, bio: now.bio.trim(), notes: now.notes }); setDraft({}); }} />}
    </>
  );
}
const ProfilePage = () => <Page title="Profile" wide><ProfileForm /></Page>;

const Said = ({ by, time, children }: { by: string; time: string; children: ReactNode }) => {
  const p = person(by)!;
  const mine = by === "danu";
  return <div data-by={by}><UserMessage name={mine ? "You" : p.name} seed={p.id} avatarSrc={faceOf(p)} side={mine ? "right" : "left"} time={time}><p>{children}</p></UserMessage></div>;
};
const At = ({ id }: { id: string }) => <span data-person={id} className="inline-flex items-center rounded-sm bg-ink px-4 type-code-medium text-ground">@{id}</span>;

function Chat({ room, still }: { room?: boolean; still?: boolean }) {
  usePeople();
  const [text, setText] = useState("");
  useShown(still ? "[data-none]" : room ? "[data-by=rina] [data-meta] > [role=img]" : "[data-by=danu] [data-meta] > [role=img]");
  return (
    <div data-chat-area className="relative isolate flex min-h-0 flex-1 flex-col">
      <PageCrown agentId={room ? undefined : "aria"} />
      <div className="absolute inset-x-0 top-0 z-20"><PageBar actions={<><IconButton variant="ghost" icon={room ? "users" : "plus"} aria-label={room ? "Members" : "New conversation"} /><Bell /></>}>{room ? <PageHeader size="bar" title="#deployment-room" /> : <TopicHeader topic="Trip to Yogyakarta" />}</PageBar></div>
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-24 pt-80">
        <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-20 pb-24">
          {room ? (
            <>
              <Said by="rina" time="10:41">Are we still on for Thursday?</Said>
              <div className="flex flex-col gap-8">
                <AgentHeader agentId="milo" name="Milo" live time="10:44" />
                <AgentReply stats="gpt · 12.4k in · 420 out · ~$0.02" onReply={() => {}} onCopy={() => {}}><Prose><p>The build passes on a clean runner. <At id="danu" /> can you approve clearing the cache before each nightly build?</p></Prose></AgentReply>
              </div>
              <Said by="danu" time="10:46">Approved. <At id="rina" /> Thursday holds.</Said>
              <Said by="bayu" time="10:47">Nice, I’ll write the changelog.</Said>
            </>
          ) : (
            <>
              <Said by="danu" time="19:02">Find me a train to Yogyakarta on Friday after 5 pm.</Said>
              <div className="flex flex-col gap-8">
                <AgentHeader agentId="aria" name="Aria" live time="19:02" />
                <AgentReply stats="claude-sonnet · 4.1k in · 120 out · ~$0.01" onReply={() => {}} onCopy={() => {}}><Prose><p>There’s one at 17.30 that arrives at 23.48, and one at 20.15 that arrives at 02.40. I’d take the first.</p></Prose></AgentReply>
              </div>
              <Said by="danu" time="19:05">17.30 it is, I’ve booked it.</Said>
            </>
          )}
        </div>
      </div>
      <div className="shrink-0 px-24 pt-8 pb-16"><div className="mx-auto w-full max-w-[calc(var(--container-4xl)+28px)]">
        <Composer agentId={room ? undefined : "aria"} agentName={room ? "#deployment-room" : "Aria"} value={text} onValueChange={setText} onSend={() => setText("")} onAttach={() => {}} beforeSend={room ? undefined : <ContextButton model="Claude Sonnet" label="Claude Sonnet" context={{ used: 4100, window: 200000 }} />} />
      </div></div>
    </div>
  );
}

function Users() {
  const people = usePeople();
  useShown("[data-person=maya]");
  return (
    <Page title="Users" actions={<Button variant="primary" icon="plus">Add user</Button>}>
      <EntryList aria-label="Users" className="mt-0 mb-0">
        {people.map((p) => (
          <EntryRow key={p.id} lead={<span data-person={p.id} className="flex"><Face src={faceOf(p)} size={22} /></span>} name={<span data-person={p.id}>{p.name}{p.id === "danu" && <span className="font-normal text-faint"> (you)</span>}</span>} detail={<span className="type-mono-xs">@{p.id}</span>} fact={p.role}>
            <p className="type-small text-faint">Joined 3 December 2026</p>
            {p.id !== "danu" && <div className="flex gap-8"><Button size="sm">Reset name, bio and avatar</Button><Button size="sm" variant="danger">Delete {p.id}</Button></div>}
          </EntryRow>
        ))}
      </EntryList>
      <p className="pt-16 type-small text-faint">Everyone who can sign in to this Vizier. Their role decides what they can do.</p>
    </Page>
  );
}

const MANY: Profile = { id: "sari", name: "Sari", role: "Admin", bio: "Runs the support desk.", notes: "", aliases: "", look: lookOf("sari"), agents: ["aria", "milo", "nori", ...Array.from({ length: 997 }, (_, i) => `agent-${i}`)] };

function CardKinds() {
  const people = usePeople();
  return (
    <Page title="Cards" wide>
      <div className="flex flex-wrap items-start gap-24">
        {people.map((p) => <PersonPortrait key={p.id} p={p} />)}
        <PersonPortrait p={MANY} />
        <div data-no-portrait className="contents">{agentCard("aria")}{agentCard("milo")}</div>
      </div>
      <p className="pt-20 type-small text-faint">Five people, then two agents for comparison. bayu hasn’t changed anything: a drawn face from the account, and no bio. Sari shares 1,000 agents with you: four faces, then the number.</p>
    </Page>
  );
}

const SAMPLE = ["bayu", "sari", "tom", "ines", "ken", "putri", "leo", "wulan", "adi", "noor"];
function Faces() {
  return (
    <Page title="Faces nobody has changed yet" wide>
      {[["Today", false], ["Proposed", true]].map(([label, drawn]) => (
        <SettingsSection key={String(label)} title={label as string} description={drawn ? "Drawn from the account, always the same for the same person. Calm and friendly; beards, winks and frowns are there to pick." : "Drawn from the username."}>
          {[56, 40, 26, 22].map((px) => (
            <div key={px} className="flex flex-wrap items-center gap-14">
              <span className="w-32 type-mono-xs text-faint">{px}</span>
              {SAMPLE.map((n) => (drawn ? <Face key={n} src={draw(lookOf(n))} size={px} /> : <Avatar key={n} name={n} square size={({ 56: "lg", 40: "md", 26: "sm", 22: "xs" } as const)[px as 56]} />))}
            </div>
          ))}
        </SettingsSection>
      ))}
    </Page>
  );
}

export const SCREENS: Record<string, { group: string; tab: string; note: string; phone?: boolean; /** Before the app: no rail or sidebar around it. */ bare?: boolean; draw: () => ReactNode }> = {
  n0: { group: "New user", tab: "First account", note: "As it is today, for the first owner. Create account leads to the new step. Someone an administrator added signs in instead, and gets the same step once.", bare: true, draw: () => <Account /> },
  n1: { group: "New user", tab: "This is you", note: "New, and shown once. The face is drawn from the account. Shuffle, Customize, or change the name; Continue and Skip both open the app.", bare: true, draw: () => <ThisIsYou /> },
  u1: { group: "Your profile", tab: "Profile", note: "Settings › Profile. Type in Name or Bio: the card beside it follows and stays in view. Change avatar opens the editor.", draw: () => <ProfilePage /> },
  u2: { group: "Your profile", tab: "Draw an avatar", note: "Shuffle, then change any part. Everything works, and the face you save shows on every screen.", draw: () => <><ProfilePage /><Over close="u1"><Editor /></Over></> },
  u3: { group: "Your profile", tab: "Use a photo", note: "The cropper agents already use, here with a sample picture. Save picture, then Save avatar.", draw: () => <><ProfilePage /><Over close="u1"><Editor cropping /></Over></> },
  h2: { group: "Card on hover", tab: "Your chat", note: "Rest on a face or a name: people and agents both have a card.", draw: () => <Chat /> },
  h1: { group: "Card on hover", tab: "In a room", note: "How it looks once Spaces is here (109). Rest on rina, bayu, Milo or an @mention.", draw: () => <Chat room /> },
  h3: { group: "Card on hover", tab: "Users", note: "Settings › Users. Open a row: an administrator can reset a name, bio or avatar that shouldn’t be there.", draw: () => <Users /> },
  h4: { group: "Card on hover", tab: "All kinds", note: "Full, with a bio, with nothing filled in, with no agents in common, with 1,000; beside two agents’ cards.", draw: () => <CardKinds /> },
  m1: { group: "Elsewhere", tab: "Your menu", note: "The menu on your face in the rail. Today it only has Sign out.", draw: () => <Chat still /> },
  f1: { group: "Elsewhere", tab: "Default faces", note: "What everyone gets before they choose, next to today’s.", draw: () => <Faces /> },
  pn: { group: "Phone", tab: "This is you", note: "The new step at 390px.", phone: true, draw: () => <ThisIsYou phone /> },
  ph: { group: "Phone", tab: "Profile", note: "The same page at 390px. Click the face to open the editor.", phone: true, draw: () => <Phone /> },
  pe: { group: "Phone", tab: "Draw an avatar", note: "The editor fills the phone’s screen.", phone: true, draw: () => <div className="flex min-h-0 flex-1 flex-col overflow-y-auto"><Editor phone /></div> },
};

function Phone() {
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <MobileTopBar title="Settings" onMenu={() => {}} trailing={<Bell />} />
      <PageBar><h1 className="type-ui-strong text-fg">Profile</h1></PageBar>
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-16 py-12"><ProfileForm phone /></div>
    </div>
  );
}
