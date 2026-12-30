import { useEffect, useState } from 'react'
import type { ModelSummary, ProviderSummary } from '../api/endpoints/catalogue'
import type { VizierResponseStats } from '../api/frames'
import { loadModels, loadProviders } from './catalogue'

/** Display names for one provider/model pair. Empty while the catalogue is still reading. */
export type ModelNames = { provider?: string; model?: string; actual?: string; label?: string }

const SEP = '\u0001'
const pairKey = (provider: string, model: string) => `${provider}${SEP}${model}`

async function resolveNames(provider: string, model: string): Promise<ModelNames> {
    const [providers, models] = await Promise.all([
        loadProviders().catch(() => [] as ProviderSummary[]),
        loadModels(provider).catch(() => [] as ModelSummary[]),
    ])
    const providerName = providers.find((p) => p.id === provider)?.name ?? provider
    const modelName = models.find((m) => m.id === model)?.name ?? model
    return { provider: providerName, model: modelName, label: `${providerName}/${modelName}` }
}

export function useModelNames(provider?: string | null, model?: string | null): ModelNames {
    const key = provider && model ? pairKey(provider, model) : ''
    const [found, setFound] = useState<{ key: string; names: ModelNames }>()
    useEffect(() => {
        if (!provider || !model) return
        let live = true
        void resolveNames(provider, model).then((names) => {
            if (live) setFound({ key: pairKey(provider, model), names })
        })
        return () => {
            live = false
        }
    }, [provider, model])
    return found?.key === key ? found.names : {}
}

export const statsNameKey = (stats: Pick<VizierResponseStats, 'route' | 'provider' | 'model'>) =>
    [stats.route?.collection ?? '', stats.route?.model ?? '', stats.provider ?? '', stats.model ?? ''].join(SEP)

/**
 * Resolve reply metadata: a collection reply names the collection and its model; a direct reply
 * names the real provider and model. `actual` is the real model's name.
 */
export function useStatsNames(statsList: VizierResponseStats[]): Record<string, ModelNames> {
    const keys = JSON.stringify([...new Set(statsList.filter((s) => s.model).map(statsNameKey))].sort())
    const [names, setNames] = useState<Record<string, ModelNames>>({})
    useEffect(() => {
        const wanted = JSON.parse(keys) as string[]
        if (wanted.length === 0) return
        let live = true
        const parsed = wanted.map((key) => {
            const [collection, collectionModel, provider, model] = key.split(SEP)
            return { key, collection, collectionModel, provider, model }
        })
        const modelProviders = [
            ...new Set(parsed.flatMap((p) => [p.collection, p.provider].filter(Boolean))),
        ]
        void Promise.all([
            loadProviders().catch(() => [] as ProviderSummary[]),
            ...modelProviders.map((id) => loadModels(id).catch(() => [] as ModelSummary[])),
        ]).then(([providers, ...lists]) => {
            if (!live) return
            const byProvider = new Map(modelProviders.map((id, i) => [id, lists[i] as ModelSummary[]]))
            const out: Record<string, ModelNames> = {}
            for (const { key, collection, collectionModel, provider, model } of parsed) {
                const labelProvider = collection || provider
                const providerName = providers.find((p) => p.id === labelProvider)?.name ?? labelProvider
                const actual = byProvider.get(provider)?.find((m) => m.id === model)?.name ?? model
                const shownModel = collection
                    ? (byProvider.get(collection)?.find((m) => m.id === collectionModel)?.name ?? collectionModel)
                    : actual
                out[key] = { provider: providerName, model: shownModel, actual }
            }
            setNames(out)
        })
        return () => {
            live = false
        }
    }, [keys])
    return names
}
