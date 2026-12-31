import { BackdropPosition, BackdropTile, Button, canReadFrames, DropZone, FilterTabs, SCENES, Slider, SwitchRow } from '@vizier/design'
import { useRef, useState } from 'react'
import { MIN_STRENGTH, PICTURE_KINDS, PICTURE_TYPES } from '../../lib/background'
import { fileSize } from '../../lib/upload'
import { backdropOf, useBackground } from '../../stores/background'
import { Section } from '../shared/Entries'

const WHERE = [
    { value: 'all', label: 'Home and chats' },
    { value: 'home', label: 'Home only' },
] as const
const LOOKS = [
    { value: 'photo', label: 'As it is' },
    { value: 'dots', label: 'Dots' },
] as const

const ACCEPT = PICTURE_TYPES.join(',')

/** A setting under the tiles: its name, its control and a line on what it does. */
function Field({ label, help, children }: { label: string; help: string; children: React.ReactNode }) {
    return (
        <div className="flex flex-col items-start gap-6">
            <span className="type-ui-medium text-soft">{label}</span>
            {children}
            <p className="type-small-para text-faint">{help}</p>
        </div>
    )
}

/** What is behind Home and chats: one of Vizier's own, or the person's picture. */
export function BackgroundSection() {
    const background = useBackground()
    const { shown, picture, where, dots, strength, play, src, lost, set, use, remove } = background
    const picker = useRef<HTMLInputElement>(null)
    const [problem, setProblem] = useState<string>()

    const take = async (file: File | undefined) => {
        if (!file) return
        setProblem(undefined)
        try {
            await use(file)
        } catch (e) {
            setProblem(e instanceof Error ? e.message : String(e))
        }
    }
    const browse = () => picker.current?.click()

    const own = shown === 'picture'
    const spec = own ? backdropOf(background) : null
    const moving = own ? !!picture?.moving && (!dots || canReadFrames()) : shown !== 'none'

    return (
        <Section title="Background" description="On this device only.">
            <div role="group" aria-label="Background" className="grid gap-8" style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(112px, 1fr))' }}>
                <BackdropTile name="None" selected={shown === 'none'} onClick={() => set({ shown: 'none' })} />
                {SCENES.map(({ id, name }) => (
                    <BackdropTile key={id} name={name} scene={id} selected={shown === id} play={play} onClick={() => set({ shown: id })} />
                ))}
                {picture && src && (
                    <BackdropTile
                        name="Your picture"
                        picture={{ src, width: picture.width, height: picture.height, moving: picture.moving }}
                        selected={own}
                        play={play}
                        onClick={() => set({ shown: 'picture' })}
                    />
                )}
            </div>

            <input
                ref={picker}
                type="file"
                accept={ACCEPT}
                hidden
                onChange={(e) => {
                    const file = e.target.files?.[0]
                    e.target.value = ''
                    void take(file)
                }}
            />
            {own && lost ? (
                <div className="flex flex-col items-start gap-10">
                    <p className="type-small-para text-muted">Your picture was cleared with this browser’s data, so the plain theme is showing.</p>
                    <Button onClick={browse}>Choose a picture</Button>
                </div>
            ) : own && picture && spec && 'picture' in spec ? (
                <div className="flex flex-wrap items-center gap-16">
                    <BackdropPosition spec={spec} onChange={set} />
                    <div className="flex min-w-0 flex-1 flex-col items-start gap-10">
                        <div className="flex max-w-full min-w-0 flex-col gap-2">
                            <span className="truncate type-ui-medium text-fg">{picture.name}</span>
                            <span className="type-small-para text-faint">
                                {picture.type.split('/')[1].toUpperCase()}, {picture.width} × {picture.height}, {fileSize(picture.size)}
                                <br />
                                Drag to choose what stays in view.
                            </span>
                        </div>
                        <div className="flex gap-8">
                            <Button onClick={browse}>Replace</Button>
                            <Button onClick={remove}>Remove</Button>
                        </div>
                    </div>
                </div>
            ) : (
                <DropZone accept={ACCEPT} multiple={false} hint={`${PICTURE_KINDS}, up to 20 MB`} onFiles={(files) => void take(files[0])}>
                    Or drop your own picture or GIF here, or
                </DropZone>
            )}
            {problem && (
                <p role="alert" className="type-small-para text-failed-text">
                    {problem}
                </p>
            )}

            {shown !== 'none' && !(own && lost) && (
                <>
                    <Field
                        label="Show it"
                        help={where === 'home' ? 'Chats stay plain.' : own ? 'Its brightness follows the theme, so words stay easy to read.' : 'Drawn in your theme’s colors, so it changes when the theme does.'}
                    >
                        <FilterTabs aria-label="Show it" options={[...WHERE]} value={where} onChange={(next) => set({ where: next })} />
                    </Field>
                    {own && (
                        <Field label="Look" help={dots ? 'Drawn in dots, in the greys of your theme.' : 'In its own colors.'}>
                            <FilterTabs aria-label="Look" options={[...LOOKS]} value={dots ? 'dots' : 'photo'} onChange={(look) => set({ dots: look === 'dots' })} />
                        </Field>
                    )}
                    <Slider label="Strength" className="max-w-320" min={MIN_STRENGTH} value={strength} display={strength === 100 ? 'Full' : `${strength}%`} onChange={(next) => set({ strength: next })} />
                    {moving && (
                        <SwitchRow
                            label="Play animation"
                            helper="Stops while Vizier is out of sight, and when your device asks for less motion."
                            checked={play}
                            onCheckedChange={(next) => set({ play: next })}
                        />
                    )}
                </>
            )}
        </Section>
    )
}
