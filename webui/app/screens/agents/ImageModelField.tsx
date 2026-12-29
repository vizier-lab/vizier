import { useMemo, type ReactNode } from 'react'
import { IMAGE_GEN_DEFAULT_MODELS, IMAGE_GEN_MODELS } from '../../lib/agentForm'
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

    if (provider === 'openrouter') return <MediaModelSelect capability="image" model={model} fallbackDefault={fallbackDefault} media={openrouter} onChange={onChange} />
    if (fixed) return <MediaModelSelect capability="image" model={model} fallbackDefault={fallbackDefault} media={fixed} onChange={onChange} />
    return children
}
