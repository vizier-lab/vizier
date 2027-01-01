// What stands for an app: an icon, its name's first letter, or the person's own picture.

import { Button, Icon, IconPicker, ImageCropper } from '@vizier/design'
import { useRef, useState } from 'react'
import { drawn, type Look } from '../../lib/apps/details'

const TYPES = ['image/png', 'image/jpeg', 'image/webp']
/** The side of a saved picture, in pixels. */
const SIDE = 256

export function AppLook({ look, letter, onChange }: { look: Look; letter: string; onChange: (look: Look) => void }) {
    const [file, setFile] = useState<File>()
    const [problem, setProblem] = useState<string>()
    const input = useRef<HTMLInputElement>(null)
    const icon = drawn(look.icon)

    return (
        <div className="flex flex-col gap-10">
            <span className="type-small-medium text-muted">Icon</span>
            <div className="flex items-center gap-12">
                <span aria-hidden className="grid size-42 shrink-0 place-items-center rounded-lg border border-border-strong key text-fg shadow-key">
                    {look.picture ? (
                        <img src={look.picture} alt="" className="size-full rounded-lg object-cover" />
                    ) : icon ? (
                        <Icon name={icon} size={18} />
                    ) : (
                        <span className="type-ui-medium uppercase">{letter}</span>
                    )}
                </span>
                <div className="flex min-w-0 flex-1 flex-col gap-2">
                    <span className="type-ui-medium text-fg">{look.picture ? 'Your picture' : 'On the rail'}</span>
                    <span role={problem ? 'alert' : undefined} className={problem ? 'type-small text-failed-text' : 'type-small text-faint'}>
                        {problem ?? (look.picture ? 'Pick an icon below to drop it.' : 'Or use a PNG, JPG or WebP.')}
                    </span>
                </div>
                <Button icon="image" onClick={() => input.current?.click()}>
                    {look.picture ? 'Replace' : 'Upload picture'}
                </Button>
                <input
                    ref={input}
                    type="file"
                    accept={TYPES.join()}
                    hidden
                    aria-label="Picture for the app"
                    onChange={(e) => {
                        const chosen = e.target.files?.[0]
                        e.target.value = ''
                        if (!chosen) return
                        if (!TYPES.includes(chosen.type)) return setProblem('Use a PNG, JPG or WebP picture.')
                        setProblem(undefined)
                        setFile(chosen)
                    }}
                />
            </div>
            <IconPicker aria-label="Icon" value={look.picture ? undefined : icon} onChange={(next) => onChange({ icon: next, picture: null })} letter={letter} />
            {file && (
                <ImageCropper
                    file={file}
                    outputSize={SIDE}
                    title="Crop picture"
                    onCancel={() => setFile(undefined)}
                    onCrop={(blob) => {
                        const reader = new FileReader()
                        reader.onload = () => {
                            onChange({ icon: null, picture: String(reader.result) })
                            setFile(undefined)
                        }
                        reader.readAsDataURL(blob)
                    }}
                />
            )}
        </div>
    )
}
