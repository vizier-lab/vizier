import { Button, HighlightMatch, Icon, Picker, ProviderLogo, type EditorSlot } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { imageProviders, mediaModels, type ModelSummary, type ProviderSummary } from '../../api/endpoints/catalogue'
import type { RealModel } from '../../api/endpoints/collections'
import { IMAGE_GEN_DEFAULT_MODELS } from '../../lib/agentForm'
import { loadModels, loadProviders, logoOf } from '../../lib/catalogue'
import { CATALOGUE_ID, isConnected } from '../../lib/mediaProviders'
import { useMobile } from '../../lib/useMobile'

/** A model of a connected provider, as a collection may hold it. */
export type RealChoice = RealModel & { name: string; from: ProviderSummary; info?: ModelSummary; typed?: boolean }
export type RealModels = { providers: ProviderSummary[]; choices: RealChoice[]; loading: boolean; failed: boolean }

const keyOf = (c: RealModel) => `${c.provider}/${c.model}`

/** The pictures a provider draws with. Only some list them; the rest name their usual one, and take a typed id. */
async function imageModels(p: ProviderSummary): Promise<{ id: string; name: string }[]> {
    if (p.id === 'openrouter') return (await mediaModels('image'))?.models ?? []
    if (p.id.startsWith('amazon-bedrock')) return loadModels(p.id, false, 'image')
    const listed = await loadModels(p.id, false, 'image').catch(() => [])
    if (listed.length > 0) return listed
    const setting = Object.keys(CATALOGUE_ID).find((value) => CATALOGUE_ID[value] === p.id) ?? p.id
    const usual = p.id === 'dummyplug' ? 'dummyplug' : IMAGE_GEN_DEFAULT_MODELS[setting]
    return usual ? [{ id: usual, name: usual }] : []
}

async function load(kind: 'chat' | 'image'): Promise<Pick<RealModels, 'providers' | 'choices'>> {
    const all = (kind === 'image' ? await imageProviders() : await loadProviders()) ?? []
    const providers = all.filter((p) => p.origin !== 'collection' && (p.origin === 'custom' || isConnected(p)) && (kind === 'image' || (p.dialect != null && p.kind !== 'media')))
    // One provider that can't list its models doesn't take the others with it.
    const lists = await Promise.all(
        providers.map(async (from): Promise<RealChoice[]> => {
            if (kind === 'image') return (await imageModels(from).catch(() => [])).map((m) => ({ provider: from.id, model: m.id, name: m.name, from }))
            return (await loadModels(from.id).catch(() => [])).map((info) => ({ provider: from.id, model: info.id, name: info.name, from, info }))
        })
    )
    return { providers, choices: lists.flat() }
}

/** The real models a collection can be made of. */
export function useRealModels(kind: 'chat' | 'image'): RealModels {
    const [state, setState] = useState<RealModels>({ providers: [], choices: [], loading: true, failed: false })
    useEffect(() => {
        let live = true
        load(kind).then(
            (found) => live && setState({ ...found, loading: false, failed: false }),
            () => live && setState({ providers: [], choices: [], loading: false, failed: true })
        )
        return () => {
            live = false
        }
    }, [kind])
    return state
}

const field =
    'flex h-40 w-full min-w-0 items-center gap-8 rounded-md border border-border well shadow-well pr-10 pl-12 text-left type-body text-fg hover:border-border-hover focus-visible:border-live focus-visible:outline-none'

/** Provider and model in one choice: the providers down the side, the models of one beside them. */
export function RealModelPicker({ slot, models }: { slot: EditorSlot; models: RealModels }) {
    const { value, taken = [], label, look } = slot
    const mobile = useMobile()
    const [query, setQuery] = useState('')
    const [picked, setPicked] = useState<string>()
    const { providers, choices, loading, failed } = models
    const chosen = value?.model ? value : undefined
    const current = chosen && choices.find((c) => keyOf(c) === keyOf(chosen))
    const tab = picked ?? (providers.some((p) => p.id === chosen?.provider) ? chosen?.provider : providers[0]?.id)

    const items = useMemo(() => {
        const free = choices.filter((c) => !taken.some((t) => keyOf(t) === keyOf(c)))
        const q = query.trim()
        if (!q) return free.filter((c) => c.provider === tab)
        const words = q.toLowerCase()
        const found = free.filter((c) => `${c.name} ${c.model} ${c.from.name}`.toLowerCase().includes(words))
        const from = providers.find((p) => p.id === tab)
        // Chat models are checked against the list; image models and local servers take any id.
        const open = from && (slot.kind === 'image' || from.kind === 'local' || from.id === 'dummyplug')
        const known = [...choices, ...taken].some((c) => c.provider === tab && c.model === q)
        return open && !known ? [...found, { provider: from.id, model: q, name: q, from, typed: true }] : found
    }, [choices, providers, taken, query, tab, slot.kind])

    const trigger =
        look === 'add' ? (
            <Button size="sm" icon="plus">
                {label}
            </Button>
        ) : (
            <button type="button" aria-label={`${label}: ${chosen ? (current?.name ?? chosen.model) : 'none chosen'}`} className={field}>
                {chosen && <ProviderLogo provider={chosen.provider} name={current?.from.name ?? chosen.provider} size="sm" {...logoOf(current?.from ?? providers.find((p) => p.id === chosen.provider))} />}
                <span className={chosen ? 'min-w-0 flex-1 truncate' : 'min-w-0 flex-1 truncate text-faint'}>{chosen ? (current?.name ?? chosen.model) : 'Choose a model'}</span>
                <Icon name="chevron-down" size={14} tone="muted" />
            </button>
        )

    return (
        <Picker<RealChoice>
            label={label}
            trigger={trigger}
            sheet={mobile ? label : undefined}
            width={400}
            itemHeight={mobile ? 44 : 36}
            onOpenChange={() => {
                setQuery('')
                setPicked(undefined)
            }}
            search={{ placeholder: 'Search models', value: query, onChange: setQuery }}
            rail={
                providers.length > 1
                    ? {
                          label: 'Providers',
                          items: providers.map((p) => ({ id: p.id, label: p.name, icon: <ProviderLogo provider={p.id} name={p.name} size="sm" {...logoOf(p)} /> })),
                          value: query.trim() ? undefined : tab,
                          onChange: (id) => {
                              setQuery('')
                              setPicked(id)
                          },
                      }
                    : undefined
            }
            sections={[{ items }]}
            getKey={keyOf}
            selectedKey={chosen && keyOf(chosen)}
            loading={loading}
            empty={
                failed
                    ? 'The models could not be loaded.'
                    : providers.length === 0
                      ? slot.kind === 'image'
                          ? 'No connected provider draws pictures.'
                          : 'No provider is connected.'
                      : query.trim()
                        ? 'No matching models.'
                        : 'No other models here.'
            }
            renderItem={(c, { query: q }) => (
                <span title={keyOf(c)} className="flex min-w-0 flex-1 items-center gap-10">
                    <span className="min-w-0 truncate type-ui text-fg">{c.typed ? <>Use “{c.model}”</> : <HighlightMatch text={c.name} query={q} />}</span>
                    {q.trim() && <span className="ml-auto shrink-0 type-small text-faint">{c.from.name}</span>}
                    {chosen && keyOf(c) === keyOf(chosen) && <Icon name="check" size={14} className={q.trim() ? 'shrink-0' : 'ml-auto shrink-0'} />}
                </span>
            )}
            onSelect={(c) => slot.onChange({ provider: c.provider, model: c.model })}
            remainder={slot.kind === 'image' && !loading && providers.length > 0 && !query.trim() ? 'Type a model id to use one that isn’t listed.' : undefined}
        />
    )
}
