import { WorkPanel, type ComposerOpened, type ComposerWork } from '@vizier/design'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import type { DetachedScriptSnapshot, SubagentSnapshot } from '../../api/frames'
import { CHANNEL } from '../../api/endpoints/chat'
import { listWork, scriptPending, workerPending, workSummary } from '../../lib/composerStatus'
import { ScriptPanel, WorkerPanel, WorkList, type WorkSource } from './WorkPanels'

type Options = {
    agentId: string
    topicId: string
    /** The topic's detached scripts. */
    scripts: DetachedScriptSnapshot[]
    /** The workers the topic hired: temporary workers and consultations. */
    workers: SubagentSnapshot[]
    /** The agent's name, for "Waiting for <name>". */
    agentName: string
    /** The conversation's channel, for the reads. */
    channel?: string
    /** A worker opened from its row in the chat, and its closing. */
    opened?: string | null
    onOpenedClose?: () => void
    /** A `/btw` aside. `id` changes with each one. */
    aside?: { id: string; content: ReactNode; onClose: () => void } | null
}

/**
 * What the message box says about the work behind the conversation, and what is open inside it: the
 * list, one piece of work, or a side question. Work is opened over the side question, which is
 * still there once the work is closed: it is never saved, so only its own × ends it.
 */
export function useRunningWork({ agentId, topicId, scripts, workers, agentName, channel = CHANNEL, opened: fromChat, onOpenedClose, aside }: Options): {
    work?: ComposerWork
    opened: ComposerOpened | null
} {
    const [now, setNow] = useState(() => Date.now())
    const [open, setOpen] = useState(false)
    // The piece of work of the list being read.
    const [item, setItem] = useState<string | null>(null)
    const source: WorkSource = { agentId, topicId, channel, agentName }

    const leave = () => {
        setOpen(false)
        setItem(null)
    }
    // Leaving the conversation leaves its panel.
    useEffect(leave, [agentId, topicId])
    // What is opened from the chat takes the list's place.
    const taken = !!fromChat
    useEffect(() => {
        if (taken) leave()
    }, [taken])
    // A new side question comes up open.
    useEffect(() => {
        if (!aside) return
        leave()
        onOpenedClose?.()
    }, [aside?.id]) // eslint-disable-line react-hooks/exhaustive-deps

    const ticking =
        !!fromChat || scripts.some((s) => s.state === 'running') || workers.some((w) => w.state === 'running' || w.state === 'asking')
    useEffect(() => {
        if (!ticking) return
        setNow(Date.now())
        const t = setInterval(() => setNow(Date.now()), 1000)
        return () => clearInterval(t)
    }, [ticking])

    // A row never leaves an open list because its work ended: what was listed stays until it closes.
    const listed = useRef(new Set<string>())
    if (!open) listed.current.clear()
    const shown = listWork(scripts, workers).filter(
        (w) => listed.current.has(w.id) || (w.kind === 'script' ? scriptPending(w.script) : workerPending(w.worker))
    )
    if (open) for (const w of shown) listed.current.add(w.id)

    const summary = workSummary(scripts, workers)
    const work: ComposerWork | undefined =
        summary || open
            ? {
                  ...(summary ?? { count: shown.length, word: 'finished', live: false }),
                  open: open && !taken,
                  onToggle: () => {
                      const next = taken || !open
                      onOpenedClose?.()
                      setItem(null)
                      setOpen(next)
                  },
              }
            : undefined

    const panel = (id: string, onBack: (() => void) | undefined, onClose: () => void) => {
        const script = scripts.find((s) => s.id === id)
        return script ? (
            <ScriptPanel source={source} script={script} now={now} onBack={onBack} onClose={onClose} />
        ) : (
            <WorkerPanel key={id} source={source} id={id} snapshot={workers.find((w) => w.id === id)} now={now} onBack={onBack} onClose={onClose} />
        )
    }

    let opened: ComposerOpened | null = null
    if (fromChat) {
        const onClose = () => onOpenedClose?.()
        opened = { onClose, content: panel(fromChat, undefined, onClose) }
    } else if (open && item) {
        const onBack = () => setItem(null)
        opened = { onClose: leave, onBack, content: panel(item, onBack, leave) }
    } else if (open) {
        opened = {
            onClose: leave,
            content: (
                <WorkPanel title="Running in the background" meta={shown.length} onClose={leave}>
                    <WorkList source={source} work={shown} now={now} onOpen={setItem} />
                </WorkPanel>
            ),
        }
    } else if (aside) {
        opened = {
            onClose: aside.onClose,
            // A press beside it must not lose the answer.
            persistent: true,
            content: (
                <WorkPanel title="/btw" meta="never saved" label="Side chat" onClose={aside.onClose}>
                    {aside.content}
                </WorkPanel>
            ),
        }
    }
    return { work, opened }
}
