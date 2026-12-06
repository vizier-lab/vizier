import { Button, KeyValueList, Notice, PairingCode, SwitchRow, Textarea, TextField } from '@vizier/design'
import { useEffect, useState } from 'react'
import type { IntegrationItem } from '../../api/endpoints/integrations'
import { answersText, expiryText, hasAdvanced, type WhatsAppDraft } from '../../lib/whatsapp'

export const WHATSAPP_WARNING =
    'Unofficial: vizier links as a device, like WhatsApp Web. WhatsApp can suspend a number that uses it, so use a spare one.'

/** A WhatsApp connection's card body: the pairing code while unlinked, then who it answers. */
export function WhatsAppDetails({ item }: { item: IntegrationItem }) {
    const status = item.status
    return (
        <>
            {status.state === 'pairing' &&
                (item.can_edit ? (
                    <Code code={status.code ?? undefined} expiresAt={status.expires_at ?? undefined} />
                ) : (
                    <Notice title="Waiting to be paired">Someone who manages this connection has to enter its code on the phone.</Notice>
                ))}
            <KeyValueList
                items={[
                    { label: 'Answers', value: answersText(item.settings) },
                    { label: 'Group chats', value: item.settings.groups === true ? 'Read; replies when mentioned' : 'Ignored' },
                    { label: 'Added by', value: item.creator_name ?? 'unknown' },
                ]}
            />
            <p className="type-small-para text-muted">{WHATSAPP_WARNING}</p>
        </>
    )
}

function Code({ code, expiresAt }: { code?: string; expiresAt?: string }) {
    const [now, setNow] = useState(() => Date.now())
    useEffect(() => {
        const id = setInterval(() => setNow(Date.now()), 1000)
        return () => clearInterval(id)
    }, [])
    // The eight characters are typed as two groups of four.
    const shown = code && code.length === 8 ? `${code.slice(0, 4)}-${code.slice(4)}` : code
    return (
        <PairingCode
            code={shown}
            instruction="Enter this code on the phone with this number"
            steps="WhatsApp › Linked devices › Link a device › Link with phone number instead"
            expiry={expiresAt ? expiryText(expiresAt, now) : undefined}
        />
    )
}

export function WhatsAppFields({ draft, onChange, problem }: { draft: WhatsAppDraft; onChange: (draft: WhatsAppDraft) => void; problem?: string }) {
    // Collapsed for a number that is the agent's alone; open when editing one that already uses them.
    const [advanced, setAdvanced] = useState(() => hasAdvanced(draft))
    return (
        <>
            <Notice tone="retrying" icon="alert">
                {WHATSAPP_WARNING}
            </Notice>
            <TextField
                label="Phone number"
                mono
                inputMode="tel"
                autoComplete="off"
                value={draft.phone}
                invalid={!!problem}
                helper={problem ?? 'The account to link, with its country code.'}
                onChange={(e) => onChange({ ...draft, phone: e.target.value })}
                autoFocus
            />
            <div>
                <Button variant="secondary" size="sm" aria-expanded={advanced} icon={advanced ? 'chevron-down' : 'chevron-right'} onClick={() => setAdvanced(!advanced)}>
                    {advanced ? 'Hide advanced' : 'Show advanced'}
                </Button>
            </div>
            {advanced && (
                <>
                    <p className="type-small-para text-muted">
                        Useful when this number is also your own WhatsApp: without a list, the agent answers everyone who messages it, including your contacts.
                    </p>
                    <Textarea
                        label="Only answer these numbers"
                        mono
                        rows={3}
                        value={draft.allowed}
                        helper="One per line, with the country code. Leave empty to answer anyone who writes."
                        onChange={(e) => onChange({ ...draft, allowed: e.target.value })}
                    />
                    <SwitchRow
                        label="Read group chats"
                        helper="Off by default, so the agent stays out of groups this number is in. When on, it reads them and replies only when mentioned."
                        checked={draft.groups}
                        onCheckedChange={(groups) => onChange({ ...draft, groups })}
                    />
                </>
            )}
        </>
    )
}
