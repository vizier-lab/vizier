// The avatar editor: a drawn face changed part by part, or a photo.
import { useEffect, useRef, useState } from "react";
import { Button, DropZone, FilterTabs, IconButton, ImageCropper } from "../../src/index";
import { draw, GROUNDS, HAIRS, lookOf, OPTIONAL, PARTS, SKINS, type Look, type Part } from "./face";
import { Face, go, person, save, type Profile } from "./people";

type Tab = "hair" | "eyes" | "mouth" | "face" | "extras" | "colors";
const TABS: { value: Tab; label: string }[] = [
  { value: "hair", label: "Hair" }, { value: "eyes", label: "Eyes" }, { value: "mouth", label: "Mouth" }, { value: "face", label: "Face" }, { value: "extras", label: "Extras" }, { value: "colors", label: "Colors" },
];
const SHOWN: Record<Exclude<Tab, "colors">, [Part, string][]> = {
  hair: [["hair", "Hair"]],
  eyes: [["eyes", "Eyes"], ["eyebrows", "Eyebrows"]],
  mouth: [["mouth", "Mouth"]],
  face: [["head", "Shape"], ["nose", "Nose"]],
  extras: [["glasses", "Glasses"], ["beard", "Beard"], ["earrings", "Earrings"], ["freckles", "Freckles"], ["hairAccessories", "Flowers"]],
};
const ring = (on: boolean) => (on ? "outline-2 outline-offset-2 outline-ink" : "hover:outline-2 hover:outline-offset-2 hover:outline-border-hover focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-live");

function Options({ part, label, look, set, alone }: { part: Part; label: string; look: Look; set: (l: Look) => void; alone?: boolean }) {
  const values = [...(OPTIONAL.includes(part) ? [null] : []), ...PARTS[part]];
  return (
    <div role="group" aria-label={label} className="flex flex-col gap-10">
      {!alone && <span className="type-mono-xs text-faint">{label}</span>}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(60px,1fr))] gap-12">
        {values.map((v, i) => (
          <button key={v ?? "none"} type="button" aria-pressed={look[part] === v} aria-label={v ? `${label} ${OPTIONAL.includes(part) ? i : i + 1}` : `No ${label.toLowerCase()}`} onClick={() => set({ ...look, [part]: v })} className={`aspect-square overflow-hidden rounded-lg ${ring(look[part] === v)}`}>
            <img src={draw({ ...look, [part]: v })} alt="" loading="lazy" className="size-full" />
          </button>
        ))}
      </div>
    </div>
  );
}

function Swatches({ label, colors, value, onPick }: { label: string; colors: Record<string, string>; value: string; onPick: (c: string) => void }) {
  return (
    <div role="group" aria-label={label} className="flex flex-col gap-10">
      <span className="type-mono-xs text-faint">{label}</span>
      <div className="flex flex-wrap gap-12">
        {Object.entries(colors).map(([name, c]) => (
          <button key={c} type="button" title={name} aria-label={name} aria-pressed={c === value} onClick={() => onPick(c)} className={`size-32 rounded-md border border-border-strong ${ring(c === value)}`} style={{ backgroundColor: c }} />
        ))}
      </div>
    </div>
  );
}

/** A made-up picture to crop, for the screen that shows cropping. */
export async function sample(): Promise<File> {
  const c = document.createElement("canvas");
  c.width = 900; c.height = 600;
  const x = c.getContext("2d")!;
  const sky = x.createLinearGradient(0, 0, 0, 600);
  sky.addColorStop(0, "#f6c38b"); sky.addColorStop(0.6, "#e58a6f"); sky.addColorStop(1, "#4b3f63");
  x.fillStyle = sky; x.fillRect(0, 0, 900, 600);
  x.fillStyle = "#fff1d0"; x.beginPath(); x.arc(620, 210, 60, 0, 7); x.fill();
  x.fillStyle = "#3a3350"; x.beginPath(); x.moveTo(0, 470); x.lineTo(220, 300); x.lineTo(400, 440); x.lineTo(640, 330); x.lineTo(900, 480); x.lineTo(900, 600); x.lineTo(0, 600); x.fill();
  x.fillStyle = "#17141f"; x.beginPath(); x.arc(450, 320, 78, 0, 7); x.fill(); x.beginPath(); x.ellipse(450, 560, 170, 165, 0, 0, 7); x.fill();
  return new File([await new Promise<Blob>((r) => c.toBlob((b) => r(b!), "image/png"))], "sunset.png", { type: "image/png" });
}

/** Another face, and the one before it for Undo. The colors chosen stay. */
export const shuffled = (look: Look): Look => ({ ...lookOf(String(Math.random()), true), ground: look.ground, hairColor: look.hairColor, skin: look.skin });

export type Chosen = Pick<Profile, "look" | "photo">;
export function Editor({ cropping, phone, from, onDone }: { cropping?: boolean; phone?: boolean; /** A face not saved yet, from the first sign-in. */ from?: Chosen; /** Gets the face, or nothing when cancelled. */ onDone?: (c?: Chosen) => void }) {
  const me = from ?? person("danu")!;
  const [look, setLook] = useState(me.look);
  const [before, setBefore] = useState<Look>();
  const [photo, setPhoto] = useState(me.photo);
  const [mode, setMode] = useState<"drawn" | "photo">(me.photo || cropping ? "photo" : "drawn");
  const [tab, setTab] = useState<Tab>("hair");
  const [file, setFile] = useState<File>();
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => { if (cropping) void sample().then(setFile); }, [cropping]);
  useEffect(() => { const on = list.current?.querySelector<HTMLElement>("[aria-pressed=true]"); list.current?.scrollTo(0, tab === "hair" && on ? on.offsetTop - 84 : 0); }, [tab, mode]);
  const close = () => (onDone ? onDone() : go(phone ? "ph" : "u1"));
  const set = (l: Look) => { setBefore(undefined); setLook(l); };
  const src = mode === "photo" && photo ? photo : draw(look);
  const pick = (f?: File) => { if (f) setFile(f); };
  return (
    <div role="dialog" aria-label="Your avatar" className={`flex max-w-full flex-col gap-16 border-border-strong surface-float shadow-dialog ${phone ? "min-h-full w-full px-16 py-16" : "w-760 rounded-xl border px-24 py-20"}`}>
      <div className="-mr-8 flex items-center justify-between gap-12">
        <h2 className="type-heading text-fg">Your avatar</h2>
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" onClick={close} />
      </div>
      <div className={`flex min-h-0 gap-24 ${phone ? "flex-col items-stretch" : ""}`}>
        <div className={`flex shrink-0 gap-14 ${phone ? "items-center" : "w-200 flex-col"}`}>
          <Face src={src} size={phone ? 112 : 200} />
          <div className="flex min-w-0 flex-1 flex-col gap-14">
            <FilterTabs aria-label="Kind of avatar" fill options={[{ value: "drawn", label: "Drawn" }, { value: "photo", label: "Photo" }]} value={mode} onChange={setMode} />
            {mode === "drawn" ? (
              <div className="flex gap-8">
                <Button icon="dice" className="flex-1" onClick={() => { setBefore(look); setLook(shuffled(look)); }}>Shuffle</Button>
                <IconButton icon="undo" aria-label="Undo shuffle" disabled={!before} onClick={() => { setLook(before!); setBefore(undefined); }} />
              </div>
            ) : photo ? (
              <label className="contents"><Button icon="image" onClick={(e) => (e.currentTarget.nextElementSibling as HTMLInputElement).click()}>Choose another</Button><input type="file" accept="image/*" hidden onChange={(e) => pick(e.target.files?.[0])} /></label>
            ) : null}
            {!phone && (
              <div className="flex items-center gap-8 pt-4" aria-label="In a chat">
                <span className="type-mono-xs text-faint">10:46</span><span className="type-body-strong text-fg">You</span><Face src={src} size={22} />
              </div>
            )}
          </div>
        </div>
        {mode === "drawn" ? (
          <div className="flex min-w-0 flex-1 flex-col gap-16">
            <div className="-mx-4 overflow-x-auto px-4"><FilterTabs aria-label="Part of the face" options={TABS} value={tab} onChange={setTab} /></div>
            <div ref={list} className={`relative -mx-4 flex flex-col gap-20 overflow-y-auto p-4 ${phone ? "h-[calc(100dvh-340px)] min-h-240" : "h-340"}`}>
              {tab === "colors" ? (
                <>
                  <Swatches label="Background" colors={GROUNDS} value={look.ground} onPick={(ground) => set({ ...look, ground })} />
                  <Swatches label="Hair" colors={HAIRS} value={look.hairColor} onPick={(hairColor) => set({ ...look, hairColor })} />
                  <Swatches label="Skin" colors={SKINS} value={look.skin} onPick={(skin) => set({ ...look, skin })} />
                </>
              ) : SHOWN[tab].map(([part, label], _, all) => <Options key={part} part={part} label={label} look={look} set={set} alone={all.length === 1} />)}
            </div>
          </div>
        ) : (
          <div className={`flex min-w-0 flex-1 flex-col gap-12 ${phone ? "" : "min-h-387"}`}>
            {photo ? <p className="type-ui-para text-muted">Your photo is shown everywhere your face is. The drawn face is kept, in case you want it back.</p> : (
              <DropZone accept="image/*" multiple={false} onFiles={(f) => pick(f[0])} hint="A picture from this device. You crop it next." />
            )}
          </div>
        )}
      </div>
      <div className="mt-auto flex justify-end gap-10 pt-4">
        <Button onClick={close}>Cancel</Button>
        <Button variant="primary" disabled={mode === "photo" && !photo} onClick={() => { const c = { look, photo: mode === "photo" ? photo : undefined }; if (onDone) onDone(c); else { save(c); close(); } }}>{onDone ? "Use this avatar" : "Save avatar"}</Button>
      </div>
      {file && <ImageCropper file={file} onCancel={() => setFile(undefined)} onCrop={(b) => { const r = new FileReader(); r.onload = () => { setPhoto(String(r.result)); setMode("photo"); setFile(undefined); }; r.readAsDataURL(b); }} />}
    </div>
  );
}
