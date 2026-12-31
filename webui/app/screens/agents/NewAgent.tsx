import { AgentPortrait, Eyebrow, IconButton, Modal, SetupChoice, SigilProfilesProvider } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { useLocation, useNavigate, useSearchParams } from 'react-router'
import { integrationKinds, type Kind } from '../../api/endpoints/integrations'
import { usePermissions } from '../../lib/access'
import { draftFacts } from '../../lib/agentFacts'
import { hasAnswers, newDraft, type AgentDraft } from '../../lib/agentDraft'
import { createFromDraft, type Created } from '../../lib/createAgent'
import { assetSrc } from '../../lib/fileUrls'
import { useModelNames } from '../../lib/modelNames'
import { guidedStart, offeredAbilities } from '../../lib/guidedAbilities'
import { hasCapability, useCapabilities } from '../../stores/capabilities'
import { toast } from '../../stores/toasts'
import { ConfirmDialog } from '../shared/ConfirmDialog'
import { Guided, pageForStep } from './guided/Guided'

/** The `new=1` query flag that opens creation, on any page. */
export const NEW_AGENT_PARAM = 'new'

/** Add the flag to a path without dropping the page's own query. */
export function withNewAgent(href: string): string {
    const url = new URL(href, 'http://vizier.local')
    url.searchParams.set(NEW_AGENT_PARAM, '1')
    return `${url.pathname}?${url.searchParams.toString()}`
}

/** True when the URL asks for the creation dialog. */
export const newAgentOpen = (params: URLSearchParams) => params.get(NEW_AGENT_PARAM) === '1'

/** Where Custom lives; a draft from Guided travels in the router state. */
export const CUSTOM_PATH = '/agents/new'

/** The addon kinds, read once per page load: Guided needs their names and warnings. */
export function useAddonKinds(enabled = true): Kind[] | undefined {
    const [kinds, setKinds] = useState<Kind[]>()
    useEffect(() => {
        if (!enabled || kinds) return
        integrationKinds('addon').then(setKinds, () => setKinds([]))
    }, [enabled, kinds])
    return kinds
}

/**
 * Create a draft as Guided: the agent, then its chat opens once it is ready. The dialog (or the
 * first run) is let go of at once, since a model download can take minutes; a refusal hands the
 * draft back with the server's reason. `run` is how it is made: a create, or an import.
 */
export function useCreate(onRefused: (draft: AgentDraft, reason: string, field?: string) => void) {
    const navigate = useNavigate()
    const location = useLocation()
    const where = useRef(location.pathname)
    where.current = location.pathname
    // A page that was left no longer says where the person is, so it must not claim they are still on it.
    useEffect(() => {
        where.current = location.pathname
        return () => {
            where.current = ''
        }
    }, [location.pathname])
    return (draft: AgentDraft, run: (draft: AgentDraft) => Promise<Created> = createFromDraft) => {
        const from = where.current
        void run(draft).then(
            ({ agentId, failures }) => {
                for (const f of failures) toast.error(`Couldn’t set up ${f.step}`, `${f.message} You can set it on the agent’s Addons page.`)
                toast.success(`${draft.form.name} is ready`)
                // Only when the person is still where they pressed Create: never pull them off other work.
                if (where.current === from) navigate(`/${agentId}/chat`)
            },
            (e) => {
                const reason = e instanceof Error ? e.message : 'The agent could not be created.'
                // Someone who has moved on hears of it here; the page they left can't show it.
                if (where.current !== from) toast.error(`${draft.form.name} wasn’t created`, reason)
                onRefused(draft, reason, (e as { field?: string } | null)?.field)
            }
        )
    }
}

type Phase = 'choose' | 'guided'

/** New agent: Guided or Custom, then Guided's three pages. Nothing is saved until Create. */
export function NewAgent() {
    const [params, setParams] = useSearchParams()
    const navigate = useNavigate()
    const open = newAgentOpen(params)
    const permissions = usePermissions()
    const kinds = useAddonKinds(open)
    const features = useCapabilities((s) => s.features)
    const offered = offeredAbilities(kinds, permissions, (c) => hasCapability(features, c))

    const [phase, setPhase] = useState<Phase>('choose')
    const [draft, setDraft] = useState<AgentDraft>(() => newDraft('guided'))
    const [start, setStart] = useState(0)
    const [refused, setRefused] = useState<string>()
    const [asking, setAsking] = useState(false)
    // A refused creation reopens the dialog where it was: the draft is kept rather than reset.
    const kept = useRef(false)
    const facts = draftFacts(draft, draft.addons.map((a) => a.kind))
    const previewId = draft.form.agentId || 'new-agent'
    const previewNames = useModelNames(draft.form.provider, draft.form.model)
    const previewModel = previewNames.label

    useEffect(() => {
        if (!open) return
        if (kept.current) {
            kept.current = false
            return
        }
        const step = params.get('step')
        setDraft(newDraft('guided'))
        setRefused(undefined)
        setStart(pageForStep(step))
        setPhase(step ? 'guided' : 'choose')
    }, [open]) // eslint-disable-line react-hooks/exhaustive-deps

    // The starting abilities depend on what the person may add, known once the kinds are read.
    useEffect(() => {
        if (kinds) setDraft((d) => (hasAnswers(d, kinds) ? d : guidedStart(newDraft('guided'), offered)))
    }, [kinds]) // eslint-disable-line react-hooks/exhaustive-deps

    const close = () => {
        setAsking(false)
        const next = new URLSearchParams(params)
        next.delete(NEW_AGENT_PARAM)
        next.delete('step')
        setParams(next, { replace: true })
    }
    // Closing asks first once something was entered.
    const leave = () => (phase === 'guided' && hasAnswers(draft, kinds) ? setAsking(true) : close())

    const create = useCreate((back, reason) => {
        kept.current = true
        setDraft(back)
        setRefused(reason)
        setStart(2)
        setPhase('guided')
        const reopened = new URLSearchParams(params)
        reopened.set(NEW_AGENT_PARAM, '1')
        setParams(reopened, { replace: true })
    })

    const toCustom = (d: AgentDraft) => {
        close()
        navigate(CUSTOM_PATH, { state: { draft: { ...d, origin: 'custom' } } })
    }

    return (
        <>
            <Modal open={open} onClose={leave} label="New agent">
                <div className={`flex max-h-[88vh] max-w-full flex-col overflow-hidden rounded-xl border border-border-strong surface-float shadow-dialog ${phase === 'guided' ? 'w-860' : 'w-560'}`}>
                    <header className="flex items-center justify-between gap-12 px-20 pt-16 pb-8">
                        <b className="type-ui-strong text-fg">New agent</b>
                        <IconButton variant="ghost" icon="close" aria-label="Close" onClick={leave} />
                    </header>
                    <div className="min-h-0 overflow-y-auto px-20 pb-20">
                        {phase === 'choose' ? (
                            <div className="flex flex-col gap-8">
                                <p className="type-small text-muted">How do you want to set it up?</p>
                                <SetupChoice
                                    label="How do you want to set it up?"
                                    options={[
                                        { key: 'guided', title: 'Guided', description: 'Three short steps.' },
                                        { key: 'custom', title: 'Custom', description: 'Every setting.' },
                                    ]}
                                    onChoose={(k) => (k === 'guided' ? setPhase('guided') : toCustom(newDraft('custom')))}
                                />
                            </div>
                        ) : (
                            <div className="flex flex-col gap-20 md:flex-row md:items-start md:gap-24">
                                <div className="min-w-0 flex-1">
                                    <Guided
                                        key={start}
                                        draft={draft}
                                        onDraft={setDraft}
                                        kinds={kinds}
                                        offered={offered}
                                        start={start}
                                        refused={refused}
                                        onBack={() => setPhase('choose')}
                                        onCustom={() => toCustom(draft)}
                                        onCreate={() => {
                                            setRefused(undefined)
                                            close()
                                            create(draft)
                                        }}
                                    />
                                </div>
                                <aside
                                    aria-label="Preview"
                                    className="order-first flex shrink-0 flex-col items-center self-center md:order-none md:w-240 md:self-start md:items-start"
                                >
                                    <Eyebrow className="mb-8 self-start">Preview</Eyebrow>
                                    <div className="max-md:h-252 max-md:w-180">
                                        <div className="origin-top-left max-md:scale-75">
                                            <SigilProfilesProvider profiles={{ [previewId]: draft.form.profile }}>
                                                <AgentPortrait
                                                    agentId={previewId}
                                                    name={draft.form.name.trim() || 'New agent'}
                                                    imageSrc={assetSrc(draft.form.avatarUrl)}
                                                    description={draft.form.description.trim() || undefined}
                                                    model={previewModel}
                                                    capabilities={facts.capabilities}
                                                    managesAgents={facts.managesAgents}
                                                />
                                            </SigilProfilesProvider>
                                        </div>
                                    </div>
                                </aside>
                            </div>
                        )}
                    </div>
                </div>
            </Modal>
            <ConfirmDialog
                open={asking}
                title="Discard this agent?"
                message="What you entered is not saved anywhere."
                confirmLabel="Discard"
                onConfirm={close}
                onCancel={() => setAsking(false)}
            />
        </>
    )
}
