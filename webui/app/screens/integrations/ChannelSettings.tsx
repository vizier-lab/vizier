import { Button, KeyValueList } from '@vizier/design'
import { useState, type ReactNode } from 'react'
import type { IntegrationItem } from '../../api/endpoints/integrations'
import { cardState } from '../../lib/integrations'
import { findRefs, holdsRef } from '../../lib/secretRefs'
import { draftOf, isComplete, settingsOf, type WhatsAppDraft } from '../../lib/whatsapp'
import { SecretInput } from '../secrets/SecretInput'
import { useSecretSource } from '../secrets/SecretsProvider'
import { DeleteButton } from '../shared/Entries'
import { InlineForm } from './InlineForm'
import { TurnedOffNote } from './TurnedOff'
import { WhatsAppDetails, WhatsAppFields } from './WhatsApp'

export const PLATFORMS = [
    { value: 'discord', label: 'Discord' },
    { value: 'telegram', label: 'Telegram' },
    { value: 'whatsapp', label: 'WhatsApp' },
] as const

export const platformLabel = (kind: string) => PLATFORMS.find((p) => p.value === kind)?.label ?? kind

const failureOf = (item: IntegrationItem): string | undefined => {
    const s = item.status
    if (s.state === 'failed' || s.state === 'reconnecting' || s.state === 'unreachable') return s.last_error
    if (s.state === 'incomplete') return item.kind === 'whatsapp' ? 'Its phone number or allowed numbers are not set.' : 'No bot token is set.'
    return undefined
}

/** Where a connection stands, in a word or two. */
export function standing(item?: IntegrationItem): { fact: string; tone?: 'failed' | 'waiting' } {
    if (!item) return { fact: 'Not connected' }
    switch (cardState(item.status, item.enabled)) {
        case 'turned-off':
            return { fact: 'Turned off by an admin' }
        case 'disabled':
            return { fact: 'Off' }
        case 'failed':
            return { fact: 'Not working', tone: 'failed' }
        case 'reading':
            return { fact: 'Connected' }
        case 'pairing':
            return { fact: 'Waiting to be paired', tone: 'waiting' }
        case 'installed':
            return { fact: 'Connecting', tone: 'waiting' }
    }
}

export function Connect({ kind, onConnect }: { kind: string; onConnect: (settings: Record<string, unknown>) => Promise<void> }) {
    return kind === 'whatsapp' ? (
        <WhatsAppForm submit="Connect" onSave={onConnect} />
    ) : (
        <TokenForm label="Bot token" submit="Connect" onSave={(token) => onConnect({ token })} />
    )
}

/** A connection that exists: how it is set up, or what is wrong with it. */
export function Connection({ item, onSave, onDelete }: { item: IntegrationItem; onSave: (settings: Record<string, unknown>) => Promise<void>; onDelete: () => void }) {
    const [changing, setChanging] = useState(false)
    const off = item.status.state === 'turned_off'
    const failure = item.enabled ? failureOf(item) : undefined
    const broken = item.enabled && cardState(item.status, item.enabled) === 'failed'
    const remove = item.can_edit && <DeleteButton className="ml-auto" onClick={onDelete}>{item.legacy_linked ? 'Unlink connection' : 'Delete connection'}</DeleteButton>
    const done = async (settings: Record<string, unknown>) => {
        await onSave(settings)
        setChanging(false)
    }
    const whatsapp = item.kind === 'whatsapp'
    const source = useSecretSource()
    const token = String(item.settings.token ?? '')
    const missing = !!source?.names && findRefs(token).some((ref) => !source.names?.includes(ref.name))
    const editing = item.can_edit && !off && (changing || broken)
    const cancel = broken ? undefined : () => setChanging(false)
    return (
        <>
            {off && <TurnedOffNote page="channels" />}
            {failure && (
                <p className="type-ui text-failed-text">
                    {failure}
                    {missing && ' Add it to the agent’s secrets, or replace the token.'}
                </p>
            )}
            {!editing &&
                (whatsapp ? (
                    <WhatsAppDetails item={item} />
                ) : (
                    <KeyValueList
                        items={[
                            { label: 'Token', value: <span className="type-mono-sm">{token}</span> },
                            { label: 'Added by', value: item.creator_name ?? 'unknown' },
                            ...(item.legacy_linked ? [{ label: 'Also used by', value: item.legacy_linked.agents.map((a) => a.name).join(', ') || `${item.legacy_linked.others} other agents` }] : []),
                        ]}
                    />
                ))}
            {editing ? (
                whatsapp ? (
                    <WhatsAppForm submit="Save" initial={item.settings} onCancel={cancel} onSave={done} end={remove} />
                ) : (
                    <TokenForm
                        label="New bot token"
                        helper="The old token stops working for this agent as soon as this is saved."
                        submit="Replace token"
                        initial={holdsRef(token) && source?.canUse ? token : undefined}
                        onCancel={cancel}
                        onSave={(token) => done({ ...item.settings, token })}
                        end={remove}
                    />
                )
            ) : (
                item.can_edit && (
                    <div className="flex flex-wrap items-center gap-12">
                        {!off && (
                            <Button size="sm" onClick={() => setChanging(true)}>
                                {whatsapp ? 'Edit' : 'Replace token'}
                            </Button>
                        )}
                        {remove}
                    </div>
                )
            )}
        </>
    )
}

type FormProps = { submit: string; onCancel?: () => void; end?: ReactNode }

function TokenForm({ label, helper, initial = '', onSave, ...form }: FormProps & { label: string; helper?: string; initial?: string; onSave: (token: string) => Promise<void> }) {
    const [token, setToken] = useState(initial)
    return (
        <InlineForm {...form} ready={token.trim() !== ''} onSave={() => onSave(token.trim())}>
            {(problem) => <SecretInput label={label} value={token} invalid={!!problem} helper={problem ?? helper} onChange={setToken} autoFocus />}
        </InlineForm>
    )
}

function WhatsAppForm({ initial, onSave, ...form }: FormProps & { initial?: Record<string, unknown>; onSave: (settings: Record<string, unknown>) => Promise<void> }) {
    const [draft, setDraft] = useState<WhatsAppDraft>(() => draftOf(initial))
    return (
        <InlineForm {...form} ready={isComplete(draft)} onSave={() => onSave(settingsOf(draft))}>
            {(problem) => <WhatsAppFields draft={draft} onChange={setDraft} problem={problem} />}
        </InlineForm>
    )
}
