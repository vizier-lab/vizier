import { useEffect, useMemo, useState, type ReactNode } from 'react'
import type { ModelSummary } from '../../api/endpoints/catalogue'
import { IMAGE_GEN_DEFAULT_MODELS, IMAGE_GEN_MODELS } from '../../lib/agentForm'
import { loadModels } from '../../lib/catalogue'
import { CATALOGUE_ID } from '../../lib/mediaProviders'
import { fixedModels } from '../../lib/mediaModels'
import { MediaModelSelect } from './MediaModelSelect'
import { useMediaModels } from './useMediaModels'

type Props = {
    provider: string
    model: string
    onChange: (model: string) => void
    /** The typed field for a provider with no model list. */
    children: ReactNode
}

/** The model that draws: a list to pick from where the provider has one, else a typed name. */
export function ImageModelField({ provider, model, onChange, children }: Props) {
    const openrouter = useMediaModels('image')
    const fallbackDefault = IMAGE_GEN_DEFAULT_MODELS[provider] ?? ''
    const listed = IMAGE_GEN_MODELS[provider]
    const fixed = useMemo(() => (listed ? fixedModels('image', listed, fallbackDefault) : undefined), [listed, fallbackDefault])
    const [catalogue, setCatalogue] = useState<ModelSummary[]>()

    useEffect(() => {
        if (!provider || provider === 'openrouter' || fixed) {
            setCatalogue(undefined)
            return
        }
        const catalogueId = CATALOGUE_ID[provider] ?? provider
        let live = true
        loadModels(catalogueId, false, 'image').then(
            (models) => live && setCatalogue(models ?? []),
            () => live && setCatalogue([])
        )
        return () => {
            live = false
        }
    }, [provider, fixed])

    const fromCatalogue = useMemo(
        () =>
            catalogue && catalogue.length > 0
                ? fixedModels('image', catalogue.map((m) => ({ id: m.id, name: m.name })), fallbackDefault)
                : undefined,
        [catalogue, fallbackDefault]
    )

    if (provider === 'openrouter') return <MediaModelSelect capability="image" model={model} fallbackDefault={fallbackDefault} media={openrouter} onChange={onChange} />
    if (fixed) return <MediaModelSelect capability="image" model={model} fallbackDefault={fallbackDefault} media={fixed} onChange={onChange} />
    if (fromCatalogue) return <MediaModelSelect capability="image" model={model} fallbackDefault={fallbackDefault} media={fromCatalogue} onChange={onChange} />
    return children
}
