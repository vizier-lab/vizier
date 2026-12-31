import { useCallback, useEffect, useRef, useState } from 'react'
import { BuildOutput, PluginFact, PluginFacts, TextLink } from '@vizier/design'
import type { OutputPart, ProgramCheck } from '../../api/endpoints/plugins'
import { programFact, type Fact } from '../../lib/plugins'

export const PLUGINS = { href: '/settings/plugins', label: 'Plugins' }
export const NO_ACCESS = 'Your role doesn’t include installing plugins. An administrator can add it under Roles.'

const EVERY_MS = 1500

/** Something asked for again while `again` says it may still change. A failed try keeps what is shown. */
export function usePolled<T>(ask: () => Promise<T>, again: (value: T) => boolean, on = true): { value?: T; failed: boolean; set: (value: T) => void; reload: () => Promise<void> } {
    const [value, setValue] = useState<T>()
    const [failed, setFailed] = useState(false)
    const latest = useRef({ ask, again })
    latest.current = { ask, again }
    const reload = useCallback(async () => {
        try {
            setValue(await latest.current.ask())
            setFailed(false)
        } catch {
            setFailed(true)
        }
    }, [])
    useEffect(() => {
        if (on) void reload()
    }, [on, reload])
    useEffect(() => {
        if (!on || value === undefined || !latest.current.again(value)) return
        const timer = setTimeout(() => void reload(), EVERY_MS)
        return () => clearTimeout(timer)
    }, [on, value, failed, reload])
    return { value, failed, set: setValue, reload }
}

/** What a program printed, added to as more comes. What was cut from the start is said. */
export function Output({ ask, live, label, className }: { ask: (after: number) => Promise<OutputPart>; live: boolean; label: string; className?: string }) {
    const [text, setText] = useState('')
    const [cut, setCut] = useState(false)
    const next = useRef(0)
    const latest = useRef(ask)
    latest.current = ask
    useEffect(() => {
        let on = true
        let timer: ReturnType<typeof setTimeout>
        const look = async () => {
            const part = await latest.current(next.current).catch(() => null)
            if (!on) return
            if (part && part.next < next.current) {
                // A new run begins a new output.
                next.current = 0
                setText('')
            } else if (part) {
                if (part.cut) setCut(true)
                if (part.text) setText((t) => (part.cut ? part.text : t + part.text))
                next.current = part.next
            }
            if (live) timer = setTimeout(() => void look(), EVERY_MS)
        }
        void look()
        return () => {
            on = false
            clearTimeout(timer)
        }
    }, [live])
    return <BuildOutput label={label} live={live} text={cut ? `(the beginning was left out)\n${text}` : text} className={className} />
}

export function Facts({ facts, label }: { facts: Fact[]; label: string }) {
    return (
        <PluginFacts aria-label={label}>
            {facts.map((f) => (
                <PluginFact key={`${f.icon}${f.name}`} icon={f.icon} name={f.name} detail={f.detail} />
            ))}
        </PluginFacts>
    )
}

export function Programs({ programs, approved }: { programs: ProgramCheck[]; approved?: boolean }) {
    return (
        <PluginFacts aria-label="What it needs on the server">
            {programs.map((p) => {
                const { state, name, detail, fact, tone, command } = programFact(p, approved)
                return <PluginFact key={p.name} state={state} name={name} detail={detail} fact={fact} tone={tone} command={command} action={state !== 'met' && p.help && isLink(p.help) ? <TextLink href={p.help} target="_blank" rel="noreferrer">How to</TextLink> : undefined} />
            })}
        </PluginFacts>
    )
}

/** Only addresses a browser may open: these come from a package nobody has approved yet. */
export const isLink = (text?: string | null): text is string => !!text && /^https?:\/\//i.test(text)

export const aboutOf = (p: { author?: string | null; license?: string | null; homepage?: string | null }) => [
    p.author,
    p.license,
    isLink(p.homepage) && (
        <TextLink key="home" href={p.homepage} target="_blank" rel="noreferrer">
            Home page
        </TextLink>
    ),
]
