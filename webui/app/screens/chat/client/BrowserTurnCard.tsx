// The browser of one turn, under its activity trail: live while it is the conversation's latest
// browsing turn and the browser is open, otherwise the pages it visited.

import { AttachmentStrip, BrowserCard, BrowserPages, FileCard } from '@vizier/design'
import { useCallback, useContext, useEffect, useId, useMemo, useRef, useState } from 'react'
import type { SessionFileRecord } from '../../../api/frames'
import { transport, type BrowserState } from '../../../api/transport'
import { caption, closedByAgent, lastAsk, pageRecords, site, type PageRecord } from '../../../lib/browser/cards'
import { cardMode, decline, handBack, reportHandedBack, saveHandoff, takeOver, wasReleased, type HandoffContext } from '../../../lib/browser/handoff'
import { inputSender } from '../../../lib/browser/input'
import { browserKey, patchBrowser, useBrowserLive, viewBrowser, watchBrowser } from '../../../lib/browser/live'
import type { TrailGroup } from '../../../lib/clientTools'
import { time } from '../../../lib/messages'
import { topicKey } from '../../../stores/connection'
import { useRemote } from '../../../stores/remote'
import { useProjects } from '../../../stores/projects'
import { useTurns } from '../../../stores/turns'
import { WorkspaceContext } from '../../projects/workspace'
import { FilePreviewModal, type PreviewFile } from '../../shared/FilePreviewModal'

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
    const open = latest && !closedByAgent(calls)
    const host = useRemote((s) => s.seen[topicKey(agentId, topicId)])
    const hostedElsewhere = useRemote((s) => !!host && host.host_id !== s.me?.host_id)
    const browser = useBrowserLive((s) => (open ? s.browsers[browserKey(key)] : undefined))
    // The browser is on another device: a phone has none, and a computer that only follows a
    // conversation hosted by another has none open.
    const elsewhere = !transport.desktop?.browser || (hostedElsewhere && (browser?.state ?? 'closed') === 'closed')
    const live = open && !elsewhere
    const watched = open && !!transport.desktop?.browser

    useEffect(() => (watched ? watchBrowser({ agentId, topicId }) : undefined), [watched, agentId, topicId])
    const card = useId()
    const onViewSize = useCallback(
        (size: { width: number; height: number }) => viewBrowser({ agentId, topicId }, card, size),
        [agentId, topicId, card],
    )
    useEffect(() => () => viewBrowser({ agentId, topicId }, card, undefined), [agentId, topicId, card])
    const sendInput = useMemo(
        () => inputSender((input) => transport.desktop?.browser.input({ agentId, topicId }, input) ?? Promise.resolve()),
        [agentId, topicId],
    )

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
        // Skipped on another device: the browser here still waits for the person.
        if (ask?.handoff === 'declined' && state === 'waiting') {
            patchBrowser(key, { state: 'idle', releasedHere: true })
            void transport.desktop?.browser.handBack(key)
        } else if (ask?.handoff === 'driving' && browser?.releasedHere) saveHandoff(context, 'handed_back')
        // The person closed the browser window instead of pressing Hand back.
        else if (!browser?.releasedHere && (wasReleased(previous, state) || (ask?.handoff === 'driving' && state === 'idle')))
            reportHandedBack(context, browser?.page)
        else if (state === 'closed' && (ask?.handoff === 'waiting' || ask?.handoff === 'driving')) saveHandoff(context, 'closed')
    }, [state, live, ask?.handoff])

    // In a project the person has this browser as their own, in its Browser tab.
    const project = useContext(WorkspaceContext)

    const mode = cardMode(state, ask?.handoff, running)
    const records = pageRecords(calls)
    const need = ask && ((h: string) => `${NEEDS[String(ask.call.args.need)] ?? 'Help with'} ${h}`)
    if (open && elsewhere && need && ask.handoff === 'waiting') {
        const at = site(records[records.length - 1]?.url ?? '')
        return (
            <BrowserCard
                state="waiting"
                host={at.host}
                path={at.path}
                ask={{ title: at.host ? need(at.host) : 'The agent needs you' }}
                elsewhere={(hostedElsewhere && host?.name) || 'the computer the browser runs on'}
                // Without a saved request there is nothing yet to answer.
                onDecline={ask.call.state ? () => void decline(context, true) : undefined}
            />
        )
    }
    if (!live || mode === 'closed') return <Recorded records={records} files={files} />

    const url = browser?.page?.url || records[records.length - 1]?.url || String(lastCall.args.url ?? '')
    const { host: pageHost, path } = site(url.includes('://') ? url : `https://${url}`)
    const acted = calls.find((c) => c.callId === browser?.action?.callId)

    return (
        <BrowserCard
            state={mode}
            host={pageHost}
            path={path}
            tabs={browser?.tabs}
            muted={browser?.muted}
            onToggleSound={() => {
                const muted = !browser?.muted
                patchBrowser(key, { muted })
                void transport.desktop?.browser.mute(key, muted)
            }}
            frame={browser?.frame && { src: browser.frame.src, width: browser.frame.w, height: browser.frame.h }}
            target={browser?.action?.target ?? undefined}
            caption={running ? caption(lastCall.outcome?.status === 'pending' ? lastCall : (acted ?? lastCall)) : undefined}
            ask={ask && mode === 'waiting' ? { title: need!(pageHost), detail: ask.reason } : undefined}
            onTakeOver={() => void takeOver(context)}
            onOpen={project ? () => useProjects.getState().view(project.scope, { main: 'browser' }) : undefined}
            onDecline={ask?.handoff === 'waiting' ? () => void decline(context) : undefined}
            onHandBack={() => void handBack(context)}
            onPageInput={sendInput}
            onNavigate={(to) => sendInput({ kind: 'nav', to })}
            onClose={() => void transport.desktop?.browser.close(key)}
            onViewSize={onViewSize}
        />
    )
}
