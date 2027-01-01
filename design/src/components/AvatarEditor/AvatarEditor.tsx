import { useEffect, useRef, useState, type ChangeEvent } from "react";
import { cx } from "../../lib/cx";
import { drawFace, FACE_GROUNDS, FACE_HAIRS, FACE_PARTS, FACE_SKINS, isOptional, lookOf, shuffledLook, type FacePart, type Look } from "../../lib/face";
import { useObjectUrl } from "../../lib/useObjectUrl";
import { Avatar } from "../Avatar/Avatar";
import { Button } from "../Button/Button";
import { Modal } from "../Dialog/Dialog";
import { DropZone } from "../DropZone/DropZone";
import { FilterTabs } from "../FilterTabs/FilterTabs";
import { IconButton } from "../IconButton/IconButton";
import { ImageCropper } from "../ImageCropper/ImageCropper";
import { Notice } from "../Notice/Notice";

/** What was chosen: the drawn face is kept beside a photo, and `photo` is there only when it is new. */
export type AvatarChoice = { kind: "drawn" | "photo"; look: Look; photo?: Blob };

export type AvatarEditorProps = {
  open: boolean;
  userId: string;
  name: string;
  /** The face saved now; without one, the account's own. */
  look?: Look | null;
  /** The photo in use now. */
  photoSrc?: string;
  /** A photo chosen before but not saved yet. */
  photo?: Blob;
  onSave: (choice: AvatarChoice) => void;
  /** Cancel, Escape, the corner and a press outside. Nothing has changed then. */
  onClose: () => void;
  saving?: boolean;
  /** Why it could not be saved. */
  problem?: string;
  /** "Use this avatar" where saving comes later. */
  saveLabel?: string;
};

type Tab = "hair" | "eyes" | "mouth" | "face" | "extras" | "colors";
const TABS: { value: Tab; label: string }[] = [
  { value: "hair", label: "Hair" },
  { value: "eyes", label: "Eyes" },
  { value: "mouth", label: "Mouth" },
  { value: "face", label: "Face" },
  { value: "extras", label: "Extras" },
  { value: "colors", label: "Colors" },
];
const SHOWN: Record<Exclude<Tab, "colors">, [FacePart, string][]> = {
  hair: [["hair", "Hair"]],
  eyes: [
    ["eyes", "Eyes"],
    ["eyebrows", "Eyebrows"],
  ],
  mouth: [["mouth", "Mouth"]],
  face: [
    ["head", "Shape"],
    ["nose", "Nose"],
  ],
  extras: [
    ["glasses", "Glasses"],
    ["beard", "Beard"],
    ["earrings", "Earrings"],
    ["freckles", "Freckles"],
    ["hair_accessories", "Flowers"],
  ],
};

const ring = (on: boolean) =>
  on
    ? "outline-2 outline-offset-2 outline-ink"
    : "hover:outline-2 hover:outline-offset-2 hover:outline-border-hover focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-live";

function Options({ part, label, look, onPick, alone }: { part: FacePart; label: string; look: Look; onPick: (look: Look) => void; alone: boolean }) {
  const optional = isOptional(part);
  const values: (string | null)[] = [...(optional ? [null] : []), ...FACE_PARTS[part]];
  return (
    <div role="group" aria-label={label} className="flex flex-col gap-10">
      {!alone && <span className="type-mono-xs text-faint">{label}</span>}
      <div className="grid grid-cols-[repeat(auto-fill,minmax(60px,1fr))] gap-12">
        {values.map((value, i) => {
          const on = (look[part] ?? null) === value;
          const next = { ...look, [part]: value };
          return (
            <button
              key={value ?? "none"}
              type="button"
              aria-pressed={on}
              aria-label={value ? `${label} ${optional ? i : i + 1}` : `No ${label.toLowerCase()}`}
              onClick={() => onPick(next)}
              className={cx("aspect-square overflow-hidden rounded-lg", ring(on))}
            >
              <img src={drawFace(next)} alt="" loading="lazy" className="size-full" />
            </button>
          );
        })}
      </div>
    </div>
  );
}

function Swatches({ label, colors, value, onPick }: { label: string; colors: Record<string, string>; value: string; onPick: (color: string) => void }) {
  return (
    <div role="group" aria-label={label} className="flex flex-col gap-10">
      <span className="type-mono-xs text-faint">{label}</span>
      <div className="flex flex-wrap gap-12">
        {Object.entries(colors).map(([name, color]) => (
          <button
            key={color}
            type="button"
            title={name}
            aria-label={name}
            aria-pressed={color === value}
            onClick={() => onPick(color)}
            className={cx("size-32 rounded-md border border-border-strong", ring(color === value))}
            style={{ backgroundColor: color }}
          />
        ))}
      </div>
    </div>
  );
}

/** A person's avatar: a drawn face changed part by part, or a photo. Nothing is kept until it is saved. */
export function AvatarEditor({ open, onClose, ...panel }: AvatarEditorProps) {
  return (
    <Modal open={open} onClose={onClose} label="Your avatar" sheet>
      <Panel {...panel} onClose={onClose} />
    </Modal>
  );
}

function Panel({ userId, name, look: saved, photoSrc, photo: chosenBefore, onSave, onClose, saving, problem, saveLabel = "Save avatar" }: Omit<AvatarEditorProps, "open">) {
  const [look, setLook] = useState(() => lookOf(userId, saved));
  const [before, setBefore] = useState<Look>();
  const [kind, setKind] = useState<AvatarChoice["kind"]>(photoSrc || chosenBefore ? "photo" : "drawn");
  const [tab, setTab] = useState<Tab>("hair");
  const [photo, setPhoto] = useState(chosenBefore);
  const [cropping, setCropping] = useState<File>();
  const list = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const taken = useObjectUrl(photo);
  const src = taken ?? photoSrc;
  const hasPhoto = !!(photo || photoSrc);
  const face = { userId, name, look, src: kind === "photo" ? src : undefined, square: true };

  // Hair is a long list: it opens at the one worn now.
  useEffect(() => {
    const on = list.current?.querySelector<HTMLElement>("[aria-pressed=true]");
    list.current?.scrollTo(0, tab === "hair" && on ? on.offsetTop - 84 : 0);
  }, [tab, kind]);

  const pick = (next: Look) => {
    setBefore(undefined);
    setLook(next);
  };
  const chosen = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (file) setCropping(file);
    // The same file can be chosen again after a cancelled crop.
    e.target.value = "";
  };

  return (
    <div
      data-no-portrait
      className="flex max-h-[92dvh] w-760 max-w-full flex-col gap-16 rounded-xl border border-border-strong surface-float px-24 py-20 shadow-dialog max-[619px]:h-[92dvh] max-[619px]:w-full max-[619px]:rounded-b-none max-[619px]:px-16"
    >
      <div className="-mr-8 flex items-center justify-between gap-12">
        <h2 className="type-heading text-fg">Your avatar</h2>
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" onClick={onClose} />
      </div>
      <div className="flex min-h-0 flex-1 gap-24 max-[619px]:flex-col">
        <div className="flex w-200 shrink-0 flex-col gap-14 max-[619px]:w-full max-[619px]:flex-row max-[619px]:items-center">
          <Avatar {...face} size="4xl" className="max-[619px]:hidden" />
          <Avatar {...face} size="2xl" className="hidden! max-[619px]:inline-flex!" />
          <div className="flex min-w-0 flex-col gap-14 max-[619px]:flex-1">
            <FilterTabs
              aria-label="Kind of avatar"
              fill
              options={[
                { value: "drawn", label: "Drawn" },
                { value: "photo", label: "Photo" },
              ]}
              value={kind}
              onChange={setKind}
            />
            {kind === "drawn" ? (
              <div className="flex gap-8">
                <Button
                  icon="dice"
                  className="flex-1"
                  onClick={() => {
                    setBefore(look);
                    setLook(shuffledLook(look));
                  }}
                >
                  Shuffle
                </Button>
                <IconButton icon="undo" aria-label="Undo shuffle" disabled={!before} onClick={() => before && pick(before)} />
              </div>
            ) : (
              hasPhoto && (
                <Button icon="image" onClick={() => input.current?.click()}>
                  Choose another
                </Button>
              )
            )}
            <div role="group" aria-label="In a chat" className="flex items-center gap-8 pt-4 max-[619px]:hidden">
              <span className="type-body-strong text-fg">You</span>
              <Avatar {...face} size="xs" />
            </div>
          </div>
        </div>
        {kind === "drawn" ? (
          <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-16">
            <div className="-mx-4 shrink-0 overflow-x-auto px-4">
              <FilterTabs aria-label="Part of the face" options={TABS} value={tab} onChange={setTab} />
            </div>
            <div ref={list} className="relative -mx-4 flex min-h-0 flex-col gap-20 overflow-y-auto p-4 max-[619px]:flex-1 min-[620px]:h-340">
              {tab === "colors" ? (
                <>
                  <Swatches label="Background" colors={FACE_GROUNDS} value={look.ground} onPick={(ground) => pick({ ...look, ground })} />
                  <Swatches label="Hair" colors={FACE_HAIRS} value={look.hair_color} onPick={(hair_color) => pick({ ...look, hair_color })} />
                  <Swatches label="Skin" colors={FACE_SKINS} value={look.skin} onPick={(skin) => pick({ ...look, skin })} />
                </>
              ) : (
                SHOWN[tab].map(([part, label], _, all) => <Options key={part} part={part} label={label} look={look} onPick={pick} alone={all.length === 1} />)
              )}
            </div>
          </div>
        ) : (
          <div className="flex min-w-0 flex-1 flex-col gap-12 min-[620px]:min-h-387">
            {hasPhoto ? (
              <p className="type-ui-para text-muted">Your photo is shown everywhere your face is. The drawn face is kept, in case you want it back.</p>
            ) : (
              <DropZone accept="image/png,image/jpeg,image/webp" multiple={false} onFiles={(files) => setCropping(files[0])} hint="A picture from this device. You crop it next." />
            )}
          </div>
        )}
      </div>
      <input ref={input} type="file" accept="image/png,image/jpeg,image/webp" aria-label="Choose a photo" hidden onChange={chosen} />
      {problem && <Notice tone="failed">{problem}</Notice>}
      <div className="flex justify-end gap-10 pt-4">
        <Button onClick={onClose}>Cancel</Button>
        <Button variant="primary" loading={saving} disabled={kind === "photo" && !hasPhoto} onClick={() => onSave({ kind, look, photo: kind === "photo" ? photo : undefined })}>
          {saveLabel}
        </Button>
      </div>
      {cropping && (
        <ImageCropper
          file={cropping}
          onCancel={() => setCropping(undefined)}
          onCrop={(blob) => {
            setPhoto(blob);
            setKind("photo");
            setCropping(undefined);
          }}
        />
      )}
    </div>
  );
}
