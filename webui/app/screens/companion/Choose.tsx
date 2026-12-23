import { Button, ShareChoice, ShareChoices, ShareScreenChoice, SystemPermission, IslandAsk, Skeleton } from '@vizier/design'
import { useEffect, useState } from 'react'
import type { CompanionAbilities, CompanionChoice, DesktopCompanion } from '../../api/transport'
import { errorText } from '../../lib/desktop'
import { missingPermissions, shareWords } from '../../lib/companion'

const SCREEN = 0

/** The system's own permissions, asked for the first time something is to be shared. */
const PERMISSION = {
    accessibility: { name: 'Accessibility', detail: 'Read windows, point, click and type' },
    screen_recording: { name: 'Screen recording', detail: 'See pictures of windows' },
}

/** How often the system's permissions are looked at again while the person gives them. */
const PERMISSION_MS = 1000

type Props = {
    companion: DesktopCompanion
    abilities: CompanionAbilities | null
    /** The permissions may have changed. */
    onAbilities: (can: CompanionAbilities) => void
    /** Called with the names of everything that is shared now. */
    onShared: (names: string[]) => void
    /** Absent while nothing is shared: something has to be chosen first. */
    onCancel?: () => void
    /** The server that keeps the conversation, when it is not this computer. */
    serverName?: string
}

/** What the agent may see: single windows, or everything on the screen. */
export function Choose({ companion, abilities, onAbilities, onShared, onCancel, serverName }: Props) {
    const missing = abilities && missingPermissions(abilities)
    useEffect(() => {
        if (!missing) return
        const timer = setInterval(() => void companion.abilities().then(onAbilities, () => {}), PERMISSION_MS)
        return () => clearInterval(timer)
    }, [!missing]) // eslint-disable-line react-hooks/exhaustive-deps

    if (!abilities) return <Skeleton className="h-96" />
    // Pictures may stay missing: the text of a window is enough to work with.
    if (missing && abilities.read.state !== 'yes')
        return (
            <>
                <IslandAsk title="Vizier needs permission from macOS">
                    Turn on Vizier in each place, then come back. macOS may ask you to reopen Vizier.
                </IslandAsk>
                {missing.map(({ which, allowed }) => (
                    <SystemPermission key={which} {...PERMISSION[which]} allowed={allowed} onOpen={() => void companion.askPermission(which)} />
                ))}
            </>
        )
    if (abilities.read.state === 'no')
        return (
            <IslandAsk title="Windows can’t be read here" no={onCancel && { label: 'Back', onClick: onCancel }}>
                {abilities.read.reason}
            </IslandAsk>
        )
    return <Windows companion={companion} previews={abilities.previews} onShared={onShared} onCancel={onCancel} serverName={serverName} />
}

function Windows({ companion, previews, onShared, onCancel, serverName }: Pick<Props, 'companion' | 'onShared' | 'onCancel' | 'serverName'> & { previews: boolean }) {
    const [choices, setChoices] = useState<CompanionChoice[] | null>(null)
    const [pictures, setPictures] = useState<Record<number, string | null>>({})
    const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set())
    const [problem, setProblem] = useState<string>()

    useEffect(() => {
        let alive = true
        const failed = (e: unknown) => alive && setProblem(errorText(e, 'The windows could not be listed.'))
        void companion.choices().then(async (list) => {
            if (!alive) return
            setChoices(list)
            setChosen(new Set(list.filter((c) => c.shared).map((c) => c.id)))
            // One after another: each is a real picture of a window, and the list is usable meanwhile.
            for (const { id, screen } of list) {
                if (!alive) return
                if (screen) continue
                const picture = previews ? await companion.thumbnail(id).catch(() => null) : null
                if (alive) setPictures((all) => ({ ...all, [id]: picture }))
            }
        }, failed)
        return () => {
            alive = false
        }
    }, [companion, previews])

    const toggle = (id: number) => (on: boolean) =>
        setChosen((before) => {
            if (id === SCREEN) return new Set(on ? [SCREEN] : [])
            const next = new Set(before)
            next.delete(SCREEN)
            if (on) next.add(id)
            else next.delete(id)
            return next
        })

    const share = async () => {
        try {
            await companion.share([...chosen])
            onShared(picked.map((c) => (c.screen ? 'the entire screen' : c.title)))
        } catch (e) {
            setProblem(errorText(e, 'It could not be shared.'))
        }
    }

    const windows = choices?.filter((c) => !c.screen)
    const picked = (choices ?? []).filter((c) => chosen.has(c.id))
    return (
        <>
            {windows ? (
                windows.length > 0 && (
                    <ShareChoices>
                        {windows.map((w) => (
                            <ShareChoice key={w.id} name={w.title || w.app} detail={w.app} picture={pictures[w.id]} chosen={chosen.has(w.id)} onChosenChange={toggle(w.id)} />
                        ))}
                    </ShareChoices>
                )
            ) : (
                !problem && <Skeleton className="h-96" />
            )}
            {choices?.some((c) => c.screen) && <ShareScreenChoice chosen={chosen.has(SCREEN)} onChosenChange={toggle(SCREEN)} />}
            {problem && (
                <p role="alert" className="type-small text-failed-text">
                    {problem}
                </p>
            )}
            <div className="flex items-center gap-8">
                <Button variant="primary" disabled={!picked.length} onClick={() => void share()}>
                    <span className="max-w-240 truncate">{shareWords(picked.map((c) => (c.screen ? null : c.title || c.app)))}</span>
                </Button>
                {onCancel && <Button onClick={onCancel}>Cancel</Button>}
                <span className="ml-auto min-w-0 truncate type-small text-faint">{serverName ? `What it reads is kept on ${serverName}` : 'Open windows only. Vizier isn’t listed.'}</span>
            </div>
        </>
    )
}
