import { AbilityRow, Select, TextField } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { listCollections, type Collection } from '../../../api/endpoints/collections'
import {
    IMAGE_GEN_DEFAULT_MODELS,
    IMAGE_GEN_PROVIDERS,
    KOKORO_MODELS,
    KOKORO_VOICES,
    STT_DEFAULT_MODELS,
    STT_PROVIDERS,
    TTS_DEFAULT_MODELS,
    TTS_DEFAULT_VOICES,
    TTS_PROVIDERS,
    WHISPER_MODELS,
    type AgentForm,
} from '../../../lib/agentForm'
import { useCatalogueProviders } from '../../../lib/catalogue'
import { dreamSummary, readDreamSchedule, writeDreamSchedule, type DreamWhen } from '../../../lib/dreamSchedule'
import { ABILITY_LABEL, ABILITY_NOTE, DREAM_WITHOUT_LEARNING } from '../../../lib/guidedAbilities'
import { LOCAL_NAMES } from '../../../lib/mediaProviders'
import { useCapabilities, useCapability } from '../../../stores/capabilities'
import { MediaModelSelect } from '../MediaModelSelect'
import { MediaProviderSelect } from '../MediaProviderSelect'
import { MediaVoiceSelect } from '../MediaVoiceSelect'
import { useMediaModels } from '../useMediaModels'

type Props = {
    form: AgentForm
    errors: Record<string, string>
    set: (patch: Partial<AgentForm>) => void
    /** Which rows have their settings shown. */
    open: Record<string, boolean>
    onOpen: (key: string, open: boolean) => void
}

/** The list, plus the saved value when it is not in it (an older name stays visible). */
const withCurrent = (list: { value: string; label: string }[], current: string) =>
    current && !list.some((o) => o.value === current) ? [{ value: current, label: current }, ...list] : list

const pair = 'grid grid-cols-1 gap-14 sm:grid-cols-2'

/** The speech engines that run on this machine, compiled in only with `provider/media`. */
const LOCAL_SPEECH = ['kokoro', 'whisper']

/** The provider's name as the catalogue gives it, for a row's summary. */
function useProviderName() {
    const { providers } = useCatalogueProviders()
    return (value: string) => LOCAL_NAMES[value] ?? providers?.find((p) => p.id === value)?.name ?? value
}

/** Listen and speak, draw pictures and learn from the day: what belongs to the agent itself. */
export function Abilities({ form, errors, set, open, onOpen }: Props) {
    const name = useProviderName()
    const ttsMedia = useMediaModels('speech')
    const sttMedia = useMediaModels('transcription')
    const imageMedia = useMediaModels('image')
    const localSpeech = useCapability('provider/media')
    const built = (values: string[]) => (localSpeech ? values : values.filter((v) => !LOCAL_SPEECH.includes(v)))
    // A local engine the build lacks reads as none chosen, so the person picks one it has.
    const shown = (value: string) => (localSpeech || !LOCAL_SPEECH.includes(value) ? value : '')
    const stt = shown(form.sttProvider)
    const tts = shown(form.ttsProvider)
    const onDevice = useCapabilities((s) => s.localSpeech) === 'device'
    const deviceModels = [form.stt && stt === 'whisper' && 'Whisper', form.tts && tts === 'kokoro' && 'Kokoro'].filter(Boolean)
    const times = readDreamSchedule(form.dreamSchedule)
    const setTimes = (patch: Partial<typeof times>) => set({ dreamSchedule: writeDreamSchedule({ ...times, ...patch }) })

    const voice = form.stt || form.tts
    const voiceSummary = [form.stt && stt && name(stt), form.tts && tts && name(tts)].filter(Boolean).join(', ')
    const [collections, setCollections] = useState<Collection[]>([])
    useEffect(() => {
        let live = true
        listCollections().then((all) => live && setCollections(all ?? []), () => live && setCollections([]))
        return () => { live = false }
    }, [])
    const imageCollections = useMemo(
        () => collections.filter((c) => (c.models ?? []).some((m) => m.kind === 'image')),
        [collections]
    )
    const collectionName = (id: string) => imageCollections.find((c) => c.id === id)?.name ?? id
    const imageGenValues = useMemo(
        () => [...IMAGE_GEN_PROVIDERS, ...imageCollections.map((c) => c.id)],
        [imageCollections]
    )

    return (
        <>
            <AbilityRow
                label="Listen and speak"
                checked={voice}
                onChange={(on) => set({ stt: on, tts: on })}
                summary={voiceSummary}
                expanded={!!open.voice}
                onExpandedChange={(o) => onOpen('voice', o)}
            >
                <div className="flex flex-col gap-14">
                    {form.stt !== form.tts && (
                        <p className="max-w-[60ch] type-small text-muted">
                            {form.stt ? 'It listens but doesn’t speak.' : 'It speaks but doesn’t listen.'}{' '}
                            <button type="button" className="text-fg underline underline-offset-2 hover:text-live" onClick={() => set({ stt: true, tts: true })}>
                                Do both
                            </button>
                        </p>
                    )}
                    {onDevice && deviceModels.length > 0 && (
                        <p className="max-w-[60ch] type-small-para text-muted">
                            {deviceModels.join(' and ')} {deviceModels.length > 1 ? 'run on each person’s computer, so they work' : 'runs on each person’s computer, so it works'} only in the desktop app. For browsers, channels and scheduled tasks, choose a hosted provider.
                        </p>
                    )}
                    {form.stt && (
                        <MediaProviderSelect label="Listens with" grid={pair} values={built(STT_PROVIDERS)} value={stt} onChange={(sttProvider) => set({ sttProvider, sttModel: '' })}>
                            {stt === 'openrouter' ? (
                                <MediaModelSelect capability="transcription" model={form.sttModel} fallbackDefault={STT_DEFAULT_MODELS.openrouter} media={sttMedia} onChange={(sttModel) => set({ sttModel })} />
                            ) : stt === 'whisper' ? (
                                <Select label="Model" mono options={withCurrent(WHISPER_MODELS, form.sttModel)} value={form.sttModel || STT_DEFAULT_MODELS.whisper} onChange={(sttModel) => set({ sttModel })} />
                            ) : (
                                <ModelName value={form.sttModel} usual={STT_DEFAULT_MODELS[stt]} onChange={(sttModel) => set({ sttModel })} />
                            )}
                            <TextField label="Language" mono value={form.sttLanguage} placeholder="Detected" onChange={(e) => set({ sttLanguage: e.target.value })} />
                        </MediaProviderSelect>
                    )}
                    {form.tts && (
                        <MediaProviderSelect label="Speaks with" grid={pair} values={built(TTS_PROVIDERS)} value={tts} onChange={(ttsProvider) => set({ ttsProvider, ttsModel: '', ttsVoice: '' })}>
                            {tts === 'openrouter' ? (
                                <MediaModelSelect capability="speech" model={form.ttsModel} fallbackDefault={TTS_DEFAULT_MODELS.openrouter} media={ttsMedia} onChange={(ttsModel) => set({ ttsModel })} />
                            ) : tts === 'kokoro' ? (
                                <Select label="Model" mono options={withCurrent(KOKORO_MODELS, form.ttsModel)} value={form.ttsModel || TTS_DEFAULT_MODELS.kokoro} onChange={(ttsModel) => set({ ttsModel })} />
                            ) : (
                                <ModelName value={form.ttsModel} usual={TTS_DEFAULT_MODELS[tts]} onChange={(ttsModel) => set({ ttsModel })} />
                            )}
                            {tts === 'openrouter' ? (
                                <MediaVoiceSelect model={form.ttsModel} voice={form.ttsVoice} fallbackDefault={TTS_DEFAULT_VOICES.openrouter} media={ttsMedia} onChange={(ttsVoice) => set({ ttsVoice })} />
                            ) : tts === 'kokoro' ? (
                                <Select
                                    label="Voice"
                                    mono
                                    options={withCurrent(KOKORO_VOICES, form.ttsVoice)}
                                    value={form.ttsVoice && form.ttsVoice !== 'af' ? form.ttsVoice : 'af_heart'}
                                    onChange={(ttsVoice) => set({ ttsVoice })}
                                />
                            ) : (
                                <TextField label="Voice" mono value={form.ttsVoice} placeholder={TTS_DEFAULT_VOICES[tts] ?? 'Provider default'} onChange={(e) => set({ ttsVoice: e.target.value })} />
                            )}
                            <TextField label="Speed" inputMode="decimal" value={form.ttsSpeed} placeholder="1.0" invalid={!!errors.ttsSpeed} helper={errors.ttsSpeed} onChange={(e) => set({ ttsSpeed: e.target.value })} />
                        </MediaProviderSelect>
                    )}
                </div>
            </AbilityRow>

            <AbilityRow
                label="Draw pictures"
                checked={form.imageGen}
                onChange={(imageGen) => set({ imageGen })}
                summary={form.imageGenCollection ? collectionName(form.imageGenCollection) : form.imageGenProvider ? name(form.imageGenProvider) : 'Choose who draws'}
                expanded={!!open.draw}
                onExpandedChange={(o) => onOpen('draw', o)}
            >
                <div className="flex flex-col gap-14">
                    <MediaProviderSelect
                        label="Drawn by"
                        grid={pair}
                        values={imageGenValues}
                        value={form.imageGenCollection || form.imageGenProvider}
                        onChange={(picked) =>
                            picked.startsWith('collection.')
                                ? set({ imageGenCollection: picked, imageGenProvider: '', imageGenModel: '' })
                                : set({ imageGenCollection: '', imageGenProvider: picked, imageGenModel: '' })
                        }
                    >
                        {form.imageGenCollection ? (
                            <MediaModelSelect
                                capability="image"
                                collection={form.imageGenCollection}
                                model={form.imageGenModel}
                                fallbackDefault=""
                                media={imageMedia}
                                onChange={(imageGenModel) => set({ imageGenModel })}
                            />
                        ) : form.imageGenProvider === 'openrouter' ? (
                            <MediaModelSelect capability="image" model={form.imageGenModel} fallbackDefault={IMAGE_GEN_DEFAULT_MODELS.openrouter} media={imageMedia} onChange={(imageGenModel) => set({ imageGenModel })} />
                        ) : (
                            <ModelName value={form.imageGenModel} usual={IMAGE_GEN_DEFAULT_MODELS[form.imageGenProvider]} onChange={(imageGenModel) => set({ imageGenModel })} />
                        )}
                        <TextField label="Size" mono value={form.imageGenSize} placeholder="Provider default" onChange={(e) => set({ imageGenSize: e.target.value })} />
                    </MediaProviderSelect>
                    {errors.imageGen && <p className="type-small text-failed-text">{errors.imageGen}</p>}
                </div>
            </AbilityRow>

            <AbilityRow
                label={ABILITY_LABEL.learn}
                checked={form.reflectionEnabled}
                onChange={(reflectionEnabled) => set({ reflectionEnabled })}
                note={ABILITY_NOTE.learn}
            />

            <AbilityRow
                label={ABILITY_LABEL.dream}
                checked={form.dreamEnabled}
                onChange={(dreamEnabled) => set({ dreamEnabled })}
                note={
                    form.reflectionEnabled ? (
                        'It reviews what it learned, merges what overlaps and corrects what is out of date. It uses tokens. Its model is set under Model, Learning.'
                    ) : (
                        <span className="text-retrying">{DREAM_WITHOUT_LEARNING}</span>
                    )
                }
                summary={dreamSummary(form.dreamSchedule)}
                expanded={!!open.dream}
                onExpandedChange={(o) => onOpen('dream', o)}
            >
                <div className="flex flex-col gap-14">
                    <div className={pair}>
                        <Select
                            label="When"
                            options={[
                                { value: 'night', label: 'Every night' },
                                { value: 'week', label: 'Once a week' },
                                { value: 'own', label: 'Own schedule' },
                            ]}
                            value={times.when}
                            onChange={(when) => setTimes({ when: when as DreamWhen })}
                        />
                        {times.when === 'own' ? (
                            <TextField
                                label="Cron expression"
                                mono
                                value={form.dreamSchedule}
                                invalid={!!errors.dreamSchedule}
                                helper={errors.dreamSchedule ?? 'Such as 0 3 * * *.'}
                                onChange={(e) => set({ dreamSchedule: e.target.value })}
                            />
                        ) : (
                            <TextField label="At" type="time" value={times.at} onChange={(e) => setTimes({ at: e.target.value })} />
                        )}
                    </div>
                </div>
            </AbilityRow>
        </>
    )
}

/** A model typed by name, the provider's usual one filled in when there is one. */
export function ModelName({ value, usual, onChange, label = 'Model' }: { value: string; usual?: string; onChange: (v: string) => void; label?: string }) {
    return (
        <TextField
            label={label}
            mono
            value={value}
            placeholder={usual ?? 'Model name'}
            helper={usual && !value ? 'The usual one. Type another to change it.' : undefined}
            onChange={(e) => onChange(e.target.value)}
        />
    )
}
