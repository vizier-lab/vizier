import { Callout, SetupChoice, SetupStepCard, Skeleton } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router'
import { allProviders, type ProviderSummary } from '../../api/endpoints/catalogue'
import { PERMISSIONS, usePermissions } from '../../lib/access'
import { newDraft, type AgentDraft } from '../../lib/agentDraft'
import { invalidateCatalogue, useCatalogueProviders } from '../../lib/catalogue'
import { guidedStart, offeredAbilities } from '../../lib/guidedAbilities'
import { useAgents } from '../../stores/agents'
import { CUSTOM_PATH, useAddonKinds, useCreate } from '../agents/NewAgent'
import { Guided } from '../agents/guided/Guided'
import { useImportPicker } from '../shell/useImportPicker'
import { AddProvider } from '../providers/AddProvider'
import { SetupBanner } from '../shared/SetupBanner'

/** What the first run can offer this person: only the steps they may take. */
export type FirstRunCase = 'setup' | 'ask-admin' | 'guest'

export function firstRunCase(permissions: string[], hasProvider: boolean): FirstRunCase {
    if (!permissions.includes(PERMISSIONS.createAgent)) return 'guest'
    if (!hasProvider && !permissions.includes(PERMISSIONS.providers)) return 'ask-admin'
    return 'setup'
}

/** Whether a chat model can be used now: a connected provider that isn't only for speech or images. */
export const hasChatProvider = (providers: ProviderSummary[] | undefined) =>
    !!providers?.some((p) => p.connection.status === 'connected' && p.kind !== 'media')

type Props = { hello: string }

/**
 * Home with no agent yet: connect a provider, then create the first agent, without leaving Home.
 * The new agent's chat opens as soon as it is ready.
 */
export function FirstRun({ hello }: Props) {
    const navigate = useNavigate()
    const permissions = usePermissions()
    const { providers, reload } = useCatalogueProviders()
    const kinds = useAddonKinds()
    const importing = useImportPicker()
    const offered = offeredAbilities(kinds, permissions)
    const setups = useAgents((s) => s.setups)
    const samples = useAgents((s) => s.samples)
    const creatingList = useAgents((s) => s.creating)

    const [available, setAvailable] = useState<ProviderSummary[]>()
    const [connectedNow, setConnectedNow] = useState<string>()
    const [phase, setPhase] = useState<'choose' | 'guided'>('choose')
    const [draft, setDraft] = useState<AgentDraft>(() => newDraft('guided'))
    const [refused, setRefused] = useState<string>()
    const [making, setMaking] = useState<string>()

    const hasProvider = hasChatProvider(providers) || !!connectedNow
    const which = firstRunCase(permissions, hasProvider)

    // The catalogue to connect from, only while it is needed.
    useEffect(() => {
        if (hasProvider || which !== 'setup') return
        allProviders().then(
            (all) => setAvailable((all ?? []).filter((p) => p.connection.status !== 'connected' && p.origin !== 'custom' && p.fields.length > 0)),
            () => setAvailable([])
        )
    }, [hasProvider, which])

    useEffect(() => {
        if (kinds) setDraft((d) => (d.form.name ? d : guidedStart(newDraft('guided'), offered)))
    }, [kinds]) // eslint-disable-line react-hooks/exhaustive-deps

    const create = useCreate((back, reason) => {
        setMaking(undefined)
        setDraft(back)
        setRefused(reason)
        setPhase('guided')
    })

    const providerName = useMemo(() => providers?.find((p) => p.connection.status === 'connected' && p.kind !== 'media')?.name ?? connectedNow, [providers, connectedNow])
    const setup = making ? setups[making] : undefined
    const stillMaking = making && (creatingList.some((c) => c.agentId === making) || !!setup)

    if (which === 'guest') {
        return (
            <div className="flex flex-col gap-12">
                <h1 className="type-display text-fg">{hello}</h1>
                <p className="max-w-[60ch] type-body text-muted">No agent has been shared with you yet. Ask whoever runs this Vizier to share one, and it will show up here.</p>
            </div>
        )
    }
    if (which === 'ask-admin') {
        return (
            <div className="flex flex-col gap-12">
                <h1 className="type-display text-fg">{hello}</h1>
                <Callout>You can create agents here, but no model provider is connected yet. Ask an admin of this Vizier to connect one.</Callout>
            </div>
        )
    }

    return (
        <div className="flex flex-col gap-20">
            <div className="flex flex-col gap-6">
                <h1 className="type-display text-fg">{hello}</h1>
                <p className="type-body text-muted">{!hasProvider ? 'Two steps before you have someone to talk to.' : stillMaking ? `${draft.form.name}’s chat opens as soon as it is ready.` : 'One step left.'}</p>
            </div>
            <ol className="flex flex-col gap-12">
                {hasProvider ? (
                    <SetupStepCard step={1} state="done" title={providerName ? `${providerName} connected` : 'A provider is connected'} description="Agents think with its models." />
                ) : (
                    <SetupStepCard step={1} state="current" title="Connect a model provider" description="Agents need a model to think with. The key is checked before it is saved.">
                        {available ? (
                            <AddProvider
                                checkFirst
                                providers={available}
                                onCustom={() => navigate('/settings/providers/add')}
                                onConnected={(p) => {
                                    setConnectedNow(p.name)
                                    invalidateCatalogue()
                                    void reload()
                                }}
                            />
                        ) : (
                            <Skeleton variant="lines" lines={4} />
                        )}
                    </SetupStepCard>
                )}
                {!hasProvider ? (
                    <SetupStepCard step={2} state="upcoming" title="Create your first agent" description="Three short steps, or every setting." />
                ) : stillMaking ? (
                    <li className="list-none">{setup ? <SetupBanner agentId={setup.agent_id} agentName={setup.name || draft.form.name} setup={setup} samples={samples[setup.agent_id]} starting /> : <p className="type-small text-muted">{`Getting ${draft.form.name} ready…`}</p>}</li>
                ) : (
                    <SetupStepCard step={2} state="current" title="Create your first agent" description={phase === 'choose' ? 'How do you want to set it up?' : 'Nothing is saved until you create it.'}>
                        {importing.input}
                        {phase === 'choose' ? (
                            <SetupChoice
                                label="How do you want to set it up?"
                                options={[
                                    { key: 'guided', title: 'Guided', description: 'Three short steps.' },
                                    { key: 'custom', title: 'Custom', description: 'Every setting.' },
                                    { key: 'import', title: 'Import', description: 'From a file exported from Vizier.' },
                                ]}
                                onChoose={(k) => {
                                    if (k === 'guided') setPhase('guided')
                                    else if (k === 'import') importing.open?.()
                                    else navigate(CUSTOM_PATH, { state: { draft: { ...newDraft('custom') } } })
                                }}
                            />
                        ) : (
                            <Guided
                                key={refused ? 'refused' : 'new'}
                                draft={draft}
                                onDraft={setDraft}
                                kinds={kinds}
                                offered={offered}
                                start={refused ? 2 : 0}
                                refused={refused}
                                onBack={() => setPhase('choose')}
                                onCustom={() => navigate(CUSTOM_PATH, { state: { draft: { ...draft, origin: 'custom' } } })}
                                onCreate={() => {
                                    setRefused(undefined)
                                    setMaking(draft.form.agentId)
                                    create(draft)
                                }}
                            />
                        )}
                    </SetupStepCard>
                )}
            </ol>
        </div>
    )
}
