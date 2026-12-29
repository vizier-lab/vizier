import { AbilityList, AbilityRow, AbilitySubChoices, TextField } from '@vizier/design'
import type { Kind } from '../../../api/endpoints/integrations'
import { setSelfManage, type AgentDraft } from '../../../lib/agentDraft'
import { IMAGE_GEN_DEFAULT_MODELS, IMAGE_GEN_PROVIDERS } from '../../../lib/agentForm'
import { ABILITY_LABEL, ABILITY_NOTE, DREAM_WITHOUT_LEARNING, chooseArtist, hasAbility, setAbility, type Ability } from '../../../lib/guidedAbilities'
import { ImageModelField } from '../ImageModelField'
import { MediaProviderSelect } from '../MediaProviderSelect'

type Props = {
    draft: AgentDraft
    onDraft: (d: AgentDraft) => void
    kinds: Kind[] | undefined
    offered: Ability[]
    errors: Record<string, string>
}

/** Guided's last page: a short fixed list of what the agent can do, in plain words. */
export function AbilitiesPage({ draft, onDraft, kinds, offered, errors }: Props) {
    const f = draft.form
    const warning = (kind: string) => kinds?.find((k) => k.id === kind)?.warning ?? undefined
    // Metavizier says what it allows in its own words, the same warning it shows everywhere.
    const note = (a: Ability) => {
        if (a === 'agents') return warning('metavizier')
        if (a === 'dream' && !f.reflectionEnabled) return <span className="text-retrying">{DREAM_WITHOUT_LEARNING}</span>
        return ABILITY_NOTE[a]
    }

    return (
        <AbilityList label="What can it do?">
            {offered.map((a) => {
                const on = hasAbility(draft, a)
                const toggle = (v: boolean) => onDraft(setAbility(draft, a, v, kinds))
                if (a === 'draw') {
                    return (
                        <AbilityRow key={a} label={ABILITY_LABEL[a]} checked={on} onChange={toggle} note="It uses tokens with the provider that draws.">
                            <MediaProviderSelect label="Who draws" values={IMAGE_GEN_PROVIDERS} value={f.imageGenProvider} onChange={(p) => onDraft(chooseArtist(draft, p))}>
                                <ImageModelField provider={f.imageGenProvider} model={f.imageGenModel} onChange={(imageGenModel) => onDraft({ ...draft, form: { ...f, imageGenModel } })}>
                                    <TextField
                                        label="Model"
                                        mono
                                        value={f.imageGenModel}
                                        placeholder={IMAGE_GEN_DEFAULT_MODELS[f.imageGenProvider] ?? 'Name the model'}
                                        helper={f.imageGenModel && f.imageGenModel === IMAGE_GEN_DEFAULT_MODELS[f.imageGenProvider] ? 'The usual one. Type another to change it.' : undefined}
                                        onChange={(e) => onDraft({ ...draft, form: { ...f, imageGenModel: e.target.value } })}
                                    />
                                </ImageModelField>
                            </MediaProviderSelect>
                        </AbilityRow>
                    )
                }
                if (a === 'self') {
                    return (
                        <AbilityRow key={a} label={ABILITY_LABEL[a]} checked={on} onChange={toggle}>
                            <AbilitySubChoices value={draft.selfManage} onChange={(family, v) => onDraft({ ...draft, selfManage: setSelfManage(draft.selfManage, family, v) })} />
                        </AbilityRow>
                    )
                }
                return <AbilityRow key={a} label={ABILITY_LABEL[a]} checked={on} onChange={toggle} note={note(a)} />
            })}
            {Object.entries(errors).map(([key, message]) => (
                <li key={key} role="alert" className="px-8 type-small text-failed-text">
                    {message}
                </li>
            ))}
        </AbilityList>
    )
}
