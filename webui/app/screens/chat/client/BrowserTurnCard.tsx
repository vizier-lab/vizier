// The browser of one turn, under its activity trail: live while it is the conversation's latest
// browsing turn and the browser is open, otherwise the pages it visited.

import { AttachmentStrip, BrowserCard, BrowserPages, FileCard, IconButton, Modal } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import type { SessionFileRecord } from '../../../api/frames'
import { transport, type BrowserState } from '../../../api/transport'
import { caption, closedByAgent, lastAsk, pageRecords, site, type PageRecord } from '../../../lib/browser/cards'
import { cardMode, decline, handBack, reportHandedBack, saveHandoff, takeOver, wasReleased, type HandoffContext } from '../../../lib/browser/handoff'
import { browserKey, patchBrowser, useBrowserLive, watchBrowser } from '../../../lib/browser/live'
import type { TrailGroup } from '../../../lib/clientTools'
import { time } from '../../../lib/messages'
import { topicKey } from '../../../stores/connection'
import { useTurns } from '../../../stores/turns'
import { FilePreviewModal, type PreviewFile } from '../../shared/FilePreviewModal'
import { DockedBrowser } from './DockedBrowser'

const NEEDS: Record<string, string> = {
    sign_in: 'Sign in to',
    human_check: 'Prove you are human on',
    file: 'Pick a file for',
}

const NO_FILES: SessionFileRecord[] = []

function Recorded({ records, files }: { records: PageRecord[]; files: SessionFileRecord[] }) {
    const [open, setOpen] = useState<number | null>(null)
    if (records.length === 0) return null
    const byName = new Map(files.map((f) => [f.filename, f]))
    const picture = (record: PageRecord) => (record.picture ? byName.get(record.picture) : undefined)
    const source = (file?: SessionFileRecord) => (file ? transport.assetUrl(`/files/${file.file_id}`) : undefined)
    const previews: PreviewFile[] = records.flatMap((record) => {
        const file = picture(record)
        return file ? [{ key: file.id, name: file.filename, mimeType: file.mime_type, size: file.size, url: `/files/${file.file_id}`, meta: record.url }] : []
    })
    const last = records[records.length - 1]
    const thumbnail = source([...records].reverse().map(picture).find(Boolean))
    return (
        <>
            <BrowserPages count={records.length} meta={`${site(last.url).host}${last.at ? ` · last at ${time(last.at)}` : ''}`} thumbnail={thumbnail}>
                <AttachmentStrip label={records.length === 1 ? '1 page' : `${records.length} pages`}>
                    {records.map((record, i) => {
                        const file = picture(record)
                        const { host, path } = site(record.url)
                        const src = source(file)
                        return (
                            <FileCard
                                key={`${record.url}-${i}`}
                                name={record.title || host}
                                size={`${host}${path}`}
                                untyped
                                preview={src ? { kind: 'image', src } : undefined}
                                action="open"
                                disabled={!file}
                                onOpen={() => setOpen(previews.findIndex((p) => p.key === file?.id))}
                            />
                        )
                    })}
                </AttachmentStrip>
            </BrowserPages>
            {open !== null && previews[open] && <FilePreviewModal files={previews} index={open} onIndex={setOpen} onClose={() => setOpen(null)} />}
        </>
    )
}

export function BrowserTurnCard({ agentId, topicId, group }: { agentId: string; topicId: string; group: TrailGroup }) {
    const { calls, latest, running, contextFor } = group
    const key = { agentId, topicId }
    const files = useTurns((s) => s.topics[topicKey(agentId, topicId)]?.files) ?? NO_FILES
    const live = latest && !!transport.desktop?.browser && !closedByAgent(calls)
    const browser = useBrowserLive((s) => (live ? s.browsers[browserKey(key)] : undefined))
    const [bigger, setBigger] = useState(false)

    useEffect(() => (live ? watchBrowser({ agentId, topicId }) : undefined), [live, agentId, topicId])

    const ask = lastAsk(calls)
    const lastCall = calls[calls.length - 1]
    const speaker = contextFor(ask?.call ?? lastCall)
    const context: HandoffContext = {
        key,
        ask,
        saveState: speaker.saveState,
        sendEvent: speaker.sendEvent,
        stopTurn: () => {
            if (running) useTurns.getState().command(agentId, topicId, 'abort')
        },
    }

    // The watch says "closed" until the first call has made the window.
    const opening = running && lastCall.outcome?.status === 'pending'
    const state: BrowserState | undefined = browser?.state === 'closed' && opening ? 'working' : browser?.state

    const before = useRef(state)
    useEffect(() => {
        const previous = before.current
        before.current = state
        if (!live) return
        if (ask?.handoff === 'driving' && browser?.releasedHere) saveHandoff(context, 'handed_back')
        // The person closed the browser window instead of pressing Hand back.
        else if (!browser?.releasedHere && (wasReleased(previous, state) || (ask?.handoff === 'driving' && state === 'idle')))
            reportHandedBack(context, browser?.page)
        else if (state === 'closed' && (ask?.handoff === 'waiting' || ask?.handoff === 'driving')) saveHandoff(context, 'closed')
    }, [state, live, ask?.handoff])

    const mode = cardMode(state, ask?.handoff, running)
    if (!live || mode === 'closed') return <Recorded records={pageRecords(calls)} files={files} />

    const records = pageRecords(calls)
    const url = browser?.page?.url || records[records.length - 1]?.url || String(lastCall.args.url ?? '')
    const { host, path } = site(url.includes('://') ? url : `https://${url}`)
    const acted = calls.find((c) => c.callId === browser?.action?.callId)

    const card = (large: boolean) => (
        <BrowserCard
            state={mode}
            host={host}
            path={path}
            tabs={browser?.tabs}
            frame={browser?.frame && { src: browser.frame.src, width: browser.frame.w, height: browser.frame.h }}
            target={browser?.action?.target ?? undefined}
            caption={running ? caption(lastCall.outcome?.status === 'pending' ? lastCall : (acted ?? lastCall)) : undefined}
            ask={ask && mode === 'waiting' ? { title: `${NEEDS[String(ask.call.args.need)] ?? 'Help with'} ${host}`, detail: ask.reason } : undefined}
            onExpand={large ? undefined : () => setBigger(true)}
            onTakeOver={() => {
                setBigger(false)
                void takeOver(context)
            }}
            onDecline={ask?.handoff === 'waiting' ? () => void decline(context) : undefined}
            onHandBack={() => void handBack(context)}
            onShow={browser?.docks ? () => patchBrowser(key, { panel: true }) : undefined}
            onClose={large ? undefined : () => void transport.desktop?.browser.close(key)}
        />
    )

    return (
        <>
            {card(false)}
            {browser?.docks && (
                <DockedBrowser
                    browserKey={key}
                    open={mode === 'driving' && !!browser.panel}
                    host={host}
                    path={path}
                    onHandBack={() => void handBack(context)}
                    onHide={() => patchBrowser(key, { panel: false })}
                />
            )}
            <Modal open={bigger} onClose={() => setBigger(false)} label="The agent's browser">
                <div className="flex w-[min(1100px,92vw)] flex-col items-end gap-8">
                    <IconButton icon="close" aria-label="Close the bigger view" onClick={() => setBigger(false)} />
                    <div className="w-full">{bigger && card(true)}</div>
                </div>
            </Modal>
        </>
    )
}
