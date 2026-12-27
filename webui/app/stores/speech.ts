import { create } from 'zustand'
import { transport, type SpeechRefusal, type SpeechStatus } from '../api/transport'
import { bytesLeft, needKey, refusalOf, type AgentVoice, type Need } from '../lib/speech/places'

/** What the person was about to do when a model turned out to be missing. */
export type Want = 'call' | 'record' | 'replies' | 'voice'

/**
 * What a message box shows about an agent's models: the question, how the download goes, and that
 * it is done. `elsewhere`: this window is a browser, which can't hold models.
 */
export type SpeechAsk = {
    want: Want
    stage: 'asking' | 'downloading' | 'ready' | 'failed' | 'elsewhere'
    needs: Need[]
    error?: SpeechRefusal
}

/** A voice for a model that is here already is a few hundred kilobytes: not worth a question. */
const SMALL = 5_000_000

type SpeechStore = {
    /** By `needKey`, of every model an open conversation needs. */
    statuses: Record<string, SpeechStatus>
    /** How each agent met so far is talked with. */
    voices: Record<string, AgentVoice>
    know: (agentId: string, voice: AgentVoice) => void
    /** By agent, so the row is still there when the person comes back to the chat. */
    asks: Record<string, SpeechAsk>
    /** Reads where the models are, and follows them from then on. */
    follow: (needs: Need[]) => Promise<void>
    /**
     * True once the models are here. Otherwise it opens the question; `replies` and `voice` are then
     * answered when it is settled, and a call or a recording waits for the person to start it.
     */
    ask: (agentId: string, want: Want, needs: Need[]) => Promise<boolean>
    download: (agentId: string) => Promise<void>
    cancel: (agentId: string) => void
    dismiss: (agentId: string) => void
}

const speech = () => transport.desktop?.speech

let listening = false
/** Who waits for an answer, by agent. */
const waiting = new Map<string, (ready: boolean) => void>()

export const useSpeech = create<SpeechStore>()((set, get) => {
    const followed = new Map<string, Need>()

    const read = async (need: Need): Promise<SpeechStatus> => {
        const status = await speech()!.status(need.kind, need.name, need.voice)
        set(({ statuses }) => ({ statuses: { ...statuses, [needKey(need)]: status } }))
        return status
    }

    const listen = () => {
        if (listening) return
        listening = true
        void speech()!.onChange((status) => {
            for (const [key, need] of followed) {
                const known = get().statuses[key]
                if (known?.kind !== status.kind || known.name !== status.name) continue
                if (status.state === 'downloading') set(({ statuses }) => ({ statuses: { ...statuses, [key]: status } }))
                // What it says of a model at rest is about the usual voice, and this may be another.
                else void read(need).catch(() => {})
            }
        })
    }

    const follow = async (needs: Need[]) => {
        if (!speech() || needs.length === 0) return
        for (const need of needs) followed.set(needKey(need), need)
        listen()
        await Promise.all(needs.map((need) => read(need).catch(() => {})))
    }

    const put = (agentId: string, ask: SpeechAsk | null) =>
        set(({ asks: { [agentId]: _, ...rest } }) => ({ asks: ask ? { ...rest, [agentId]: ask } : rest }))

    const settle = (agentId: string, ready: boolean) => {
        waiting.get(agentId)?.(ready)
        waiting.delete(agentId)
    }

    const getAll = async (needs: Need[]) => {
        // One after another: each looks at the disk before it starts.
        for (const need of needs) {
            await speech()!.download(need.kind, need.name, need.voice)
            await read(need)
        }
    }

    return {
        statuses: {},
        asks: {},
        voices: {},
        know: (agentId, voice) => set(({ voices }) => ({ voices: { ...voices, [agentId]: voice } })),
        follow,

        async ask(agentId, want, needs) {
            settle(agentId, false)
            if (!speech()) {
                put(agentId, { want, stage: 'elsewhere', needs })
                return false
            }
            let statuses: SpeechStatus[]
            try {
                for (const need of needs) followed.set(needKey(need), need)
                listen()
                statuses = await Promise.all(needs.map(read))
            } catch (e) {
                put(agentId, { want, stage: 'failed', needs, error: refusalOf(e) })
                return false
            }
            const missing = needs.filter((_, i) => statuses[i].state !== 'ready')
            const left = statuses.filter((s) => s.state !== 'ready')
            if (missing.length === 0) {
                put(agentId, null)
                return true
            }
            const running = left.some((s) => s.state === 'downloading')
            if (!running && bytesLeft(left) < SMALL) {
                try {
                    await getAll(missing)
                    put(agentId, null)
                    return true
                } catch (e) {
                    put(agentId, { want, stage: 'failed', needs: missing, error: refusalOf(e) })
                    return false
                }
            }
            put(agentId, { want, stage: 'asking', needs: missing })
            // Somebody said yes to it already, in another chat or window.
            if (running) void get().download(agentId)
            if (want === 'call' || want === 'record') return false
            return new Promise((resolve) => waiting.set(agentId, resolve))
        },

        async download(agentId) {
            const ask = get().asks[agentId]
            if (!ask) return
            const mine: SpeechAsk = { ...ask, stage: 'downloading', error: undefined }
            put(agentId, mine)
            // Another question, or none: this one's end is nobody's news.
            const current = () => get().asks[agentId] === mine
            try {
                await getAll(ask.needs)
                if (!current()) return
                const goesOn = ask.want === 'call' || ask.want === 'record'
                put(agentId, goesOn ? { ...mine, stage: 'ready' } : null)
                settle(agentId, true)
            } catch (e) {
                if (!current()) return
                const error = refusalOf(e)
                put(agentId, error.code === 'cancelled' ? null : { ...mine, stage: 'failed', error })
                if (error.code === 'cancelled') settle(agentId, false)
            }
        },

        cancel(agentId) {
            const ask = get().asks[agentId]
            put(agentId, null)
            settle(agentId, false)
            for (const { kind, name } of ask?.needs ?? []) void speech()?.cancel(kind, name).catch(() => {})
        },

        dismiss(agentId) {
            put(agentId, null)
            settle(agentId, false)
        },
    }
})
