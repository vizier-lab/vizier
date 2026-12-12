import { Button, Notice } from '@vizier/design'
import { useRef, useState } from 'react'
import type { Kind } from '../../../api/endpoints/integrations'
import { draftProblems, type AgentDraft, type DraftPage } from '../../../lib/agentDraft'
import type { Ability } from '../../../lib/guidedAbilities'
import { AbilitiesPage } from './AbilitiesPage'
import { ModelPage } from './ModelPage'
import { WhoPage } from './WhoPage'

const PAGES: { key: Exclude<DraftPage, 'all'>; title: string }[] = [
    { key: 'who', title: 'Who is it?' },
    { key: 'model', title: 'Which model?' },
    { key: 'abilities', title: 'What can it do?' },
]

/** `?step=` links from the old five-step form land on the matching page. */
export function pageForStep(step: string | null): number {
    if (step === 'models') return 1
    if (step === 'addons' || step === 'review') return 2
    return 0
}

type Props = {
    draft: AgentDraft
    onDraft: (draft: AgentDraft) => void
    /** The addon kinds this install has, for names, settings and warnings. */
    kinds: Kind[] | undefined
    offered: Ability[]
    /** The page to open on. */
    start?: number
    /** Back from the first page. */
    onBack: () => void
    onCustom: () => void
    onCreate: () => void
    /** The server refused the agent: shown on the last page, with every answer kept. */
    refused?: string
    creating?: boolean
}

/** Three short pages that create an agent: who it is, which model, what it can do. */
export function Guided({ draft, onDraft, kinds, offered, start = 0, onBack, onCustom, onCreate, refused, creating }: Props) {
    const [index, setIndex] = useState(start)
    const [tried, setTried] = useState<Set<number>>(new Set())
    const body = useRef<HTMLDivElement>(null)
    const page = PAGES[index]
    const last = index === PAGES.length - 1
    const problems = draftProblems(draft, page.key, kinds)
    const shown = tried.has(index) ? problems : {}

    const go = () => {
        if (Object.keys(problems).length) {
            setTried((t) => new Set(t).add(index))
            // The first field with a problem takes focus and says what is missing.
            requestAnimationFrame(() => body.current?.querySelector<HTMLElement>('[aria-invalid=true], [data-invalid=true]')?.focus())
            return
        }
        if (last) return onCreate()
        setIndex(index + 1)
    }

    return (
        <div className="flex min-w-0 flex-col gap-20">
            <div className="flex flex-col gap-6">
                <h2 className="type-title text-fg">{page.title}</h2>
                <p className="type-mono-xs text-faint">
                    {`${index + 1} of ${PAGES.length}`}
                </p>
            </div>
            <div ref={body} className="flex flex-col gap-16">
                {page.key === 'who' && <WhoPage draft={draft} onDraft={onDraft} errors={shown} />}
                {page.key === 'model' && <ModelPage draft={draft} onDraft={onDraft} errors={shown} />}
                {page.key === 'abilities' && <AbilitiesPage draft={draft} onDraft={onDraft} kinds={kinds} offered={offered} errors={shown} />}
            </div>
            {last && refused && (
                <Notice tone="failed" title="The agent wasn’t created">
                    {refused}
                </Notice>
            )}
            <div className="flex flex-wrap items-center gap-12 border-t border-border pt-16">
                <Button onClick={index === 0 ? onBack : () => setIndex(index - 1)}>Back</Button>
                <Button variant="ghost" className="mr-auto" onClick={onCustom}>
                    Switch to Custom
                </Button>
                <Button variant="primary" icon={last ? 'plus' : 'chevron-right'} loading={creating} onClick={go}>
                    {last ? 'Create agent' : 'Continue'}
                </Button>
            </div>
        </div>
    )
}
