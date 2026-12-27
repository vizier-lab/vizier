import { Button, Dialog, EntryList, EntryRow, ProgressBar } from '@vizier/design'
import { useCallback, useEffect, useState } from 'react'
import { transport, type SpeechStatus } from '../../api/transport'
import { modelSize, refusalOf, refusalWords } from '../../lib/speech/places'
import { toast } from '../../stores/toasts'
import { Section } from '../shared/Entries'

const USE = { stt: 'Listening', tts: 'Speaking' }

/** The speech models on this computer: how large each is, and deleting it. */
export function OnDeviceSpeech() {
    const speech = transport.desktop?.speech
    const [models, setModels] = useState<SpeechStatus[]>()
    const [deleting, setDeleting] = useState<SpeechStatus | null>(null)

    const read = useCallback(() => void speech?.list().then(setModels, () => setModels([])), [speech])
    useEffect(() => {
        if (!speech) return
        read()
        let off: (() => void) | undefined
        let gone = false
        void speech
            .onChange((status) => {
                // Progress is drawn as it comes; anything else may change what the model takes on the disk.
                if (status.state !== 'downloading') read()
                else setModels((all) => all?.map((m) => (m.kind === status.kind && m.name === status.name ? status : m)))
            })
            .then((fn) => (gone ? fn() : (off = fn)))
        return () => {
            gone = true
            off?.()
        }
    }, [speech, read])
    if (!speech || !models) return null

    const failed = (e: unknown) => toast.error(refusalWords(refusalOf(e)))
    // A model half there, such as a voice without its model, still takes room.
    const here = models.filter((m) => m.state !== 'missing' || m.done > 0)

    return (
        <Section title="On-device speech" description="Models that agents use to listen and speak on this computer.">
            {here.length === 0 ? (
                <p className="py-4 type-small text-muted">No models yet. Vizier asks before it downloads one.</p>
            ) : (
                <EntryList aria-label="On-device speech">
                    {here.map((m) => {
                        const row = { mono: true, name: m.name, detail: USE[m.kind] }
                        const key = `${m.kind}/${m.name}`
                        if (m.state === 'downloading') {
                            const percent = m.bytes ? (m.done / m.bytes) * 100 : 0
                            return (
                                <EntryRow
                                    key={key}
                                    {...row}
                                    fact={
                                        <span className="flex items-center gap-12">
                                            <ProgressBar compact label={`Downloading ${m.name}`} value={percent} className="w-120" />
                                            <span className="type-mono-sm tabular-nums">{Math.round(percent)}%</span>
                                        </span>
                                    }
                                    action={<Button size="sm" onClick={() => void speech.cancel(m.kind, m.name).catch(failed)}>Cancel</Button>}
                                />
                            )
                        }
                        if (m.state === 'failed')
                            return (
                                <EntryRow
                                    key={key}
                                    {...row}
                                    tone="failed"
                                    fact="Download failed"
                                    // Why it failed again is in the row, which the change redraws.
                                    action={<Button size="sm" onClick={() => void speech.download(m.kind, m.name).catch(() => {})}>Try again</Button>}
                                />
                            )
                        if (m.in_use) return <EntryRow key={key} {...row} fact="In use on a call" />
                        return (
                            <EntryRow
                                key={key}
                                {...row}
                                fact={modelSize(m.done)}
                                action={<Button size="sm" aria-label={`Delete ${m.name}`} onClick={() => setDeleting(m)}>Delete</Button>}
                            />
                        )
                    })}
                </EntryList>
            )}
            <Dialog
                open={!!deleting}
                tone="danger"
                title={`Delete ${deleting?.name}?`}
                message={`This frees ${modelSize(deleting?.done ?? 0)}. To talk to an agent that uses it, you’ll need to download it again.`}
                confirmLabel="Delete model"
                onConfirm={() => {
                    if (deleting) void speech.remove(deleting.kind, deleting.name).then(read, failed)
                    setDeleting(null)
                }}
                onCancel={() => setDeleting(null)}
            />
        </Section>
    )
}
