import { ActionBar, Button, Notice } from '@vizier/design'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useBlocker, useLocation, useNavigate } from 'react-router'
import { maySelfManage, usePermissions } from '../lib/access'
import { draftProblems, hasAnswers, newDraft, withoutTurnedOff, type AgentDraft } from '../lib/agentDraft'
import { AgentSettings, foldOf, sectionOf } from '../screens/agents/settings/AgentSettings'
import { useAddonKinds, useCreate, withNewAgent } from '../screens/agents/NewAgent'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { PageFrame } from '../screens/shared/PageFrame'
import { useSession } from '../stores/session'

/** Custom needs only a name and a model; the prompt and everything else may stay empty. */
export function customProblems(draft: AgentDraft, kinds: Parameters<typeof draftProblems>[2]): Record<string, string> {
    const all = draftProblems(draft, 'all', kinds)
    delete all.systemPrompt
    return all
}

/** Custom: every setting of an agent that doesn't exist yet, on one page. Nothing is saved until Create. */
export default function AgentNew() {
    const navigate = useNavigate()
    const location = useLocation()
    const permissions = usePermissions()
    const owner = useSession((s) => s.user?.username)
    const kinds = useAddonKinds()
    // A draft from Guided arrives in the router state, with every answer so far.
    const handed = (location.state as { draft?: AgentDraft } | null)?.draft
    const [draft, setDraft] = useState<AgentDraft>(() => handed ?? newDraft('custom'))
    const [tried, setTried] = useState(false)
    const [refused, setRefused] = useState<string>()
    const [reveal, setReveal] = useState<{ fold: string; at: number }>()
    const leaving = useRef(false)

    useEffect(() => {
        if (kinds) setDraft((d) => withoutTurnedOff(d, kinds))
    }, [kinds])

    const problems = useMemo(
        () => customProblems(draft, kinds),
        [draft, kinds]
    )
    const shown = tried ? problems : {}

    const unsaved = () => hasAnswers(draft, kinds) && !leaving.current
    const blocker = useBlocker(unsaved)
    useEffect(() => {
        const warn = (e: BeforeUnloadEvent) => {
            if (unsaved()) e.preventDefault()
        }
        window.addEventListener('beforeunload', warn)
        return () => window.removeEventListener('beforeunload', warn)
    }, [draft, kinds]) // eslint-disable-line react-hooks/exhaustive-deps

    const create = useCreate((back, reason) => {
        setDraft(back)
        setRefused(reason)
        leaving.current = false
    })

    // Scroll to the section a problem is in and focus its first field.
    const reach = (field: string) => {
        const section = sectionOf(field)
        const fold = foldOf(field)
        if (fold) setReveal({ fold, at: Date.now() })
        requestAnimationFrame(() => {
            const el = document.getElementById(section)
            el?.scrollIntoView({ block: 'start', behavior: 'smooth' })
            el?.querySelector<HTMLElement>('[aria-invalid=true], input, button')?.focus({ preventScroll: true })
        })
    }

    const submit = () => {
        const first = Object.keys(problems)[0]
        if (first) {
            setTried(true)
            reach(first)
            return
        }
        setRefused(undefined)
        leaving.current = true
        create(draft)
    }

    return (
        <PageFrame
            title="New agent"
            width="wide"
            actions={
                <Button onClick={() => navigate(`${withNewAgent('/')}&step=who`)}>
                    Use Guided instead
                </Button>
            }
        >
            {refused && (
                <Notice tone="failed" title="The agent wasn’t created">
                    {refused}
                </Notice>
            )}
            <AgentSettings
                mode="create"
                draft={draft}
                onDraft={setDraft}
                errors={shown}
                maySelfManage={maySelfManage(permissions)}
                kinds={kinds}
                permissions={permissions}
                owner={owner}
                reveal={reveal}
            />
            <ActionBar
                className="-mb-20 sm:-mb-24"
                end={
                    <>
                        <Button onClick={() => navigate(-1)}>
                            Cancel
                        </Button>
                        <Button variant="primary" icon="plus" onClick={submit}>
                            Create agent
                        </Button>
                    </>
                }
            />
            <ConfirmDialog
                open={blocker.state === 'blocked'}
                title="Discard this agent?"
                message="What you entered is not saved anywhere."
                confirmLabel="Discard"
                onConfirm={() => blocker.proceed?.()}
                onCancel={() => blocker.reset?.()}
            />
        </PageFrame>
    )
}
