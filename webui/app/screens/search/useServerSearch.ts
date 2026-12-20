import { useCallback, useEffect, useRef, useState } from 'react'
import { search, type SearchKind, type SearchResponse } from '../../api/endpoints/search'
import { latest } from './latest'
import { byKind, SERVER_KINDS, type Answers, type Filter } from './results'

/** How long after typing stops a request goes. */
const SETTLE_MS = 120

type Answer = { key: string; scope: string; answers?: Answers; indexing: boolean; failed: boolean }

/**
 * One debounced request for `q`. The last answer stays while the next is on its way, so the list
 * doesn't blink on each letter; `key` tells which words it is for.
 */
function useRequest(on: boolean, q: string, scope: string, kinds: SearchKind[], attempt: number) {
    const [answer, setAnswer] = useState<Answer>()
    const [requests] = useState(latest)
    const key = `${scope}\n${kinds.join()}\n${q}\n${attempt}`
    useEffect(() => {
        if (!on) {
            setAnswer(undefined)
            return
        }
        const timer = window.setTimeout(() => {
            requests
                .run((signal) => search(q, { agent: scope || undefined, kinds }, signal))
                .then((response?: SearchResponse) => {
                    if (response) setAnswer({ key, scope, answers: byKind(response), indexing: response.indexing, failed: false })
                })
                .catch(() => setAnswer({ key, scope, indexing: false, failed: true }))
        }, SETTLE_MS)
        return () => {
            window.clearTimeout(timer)
            requests.cancel()
        }
        // `key` holds everything the request is made of.
    }, [on, key]) // eslint-disable-line react-hooks/exhaustive-deps
    const current = answer?.key === key
    return {
        // Another scope's answer would show agents the person has narrowed away.
        answers: on && answer?.scope === scope ? answer.answers : undefined,
        current,
        pending: on && !current,
        failed: on && current && answer.failed,
        indexing: on && !!answer?.indexing,
        setAnswer,
        key,
    }
}

/**
 * The server's side of the search: every kind cut short, for the groups and the chips' counts,
 * and the filtered kind in pages.
 */
export function useServerSearch(options: { open: boolean; q: string; agent?: string; filter: Filter }) {
    const { open, filter } = options
    const q = options.q.trim()
    const scope = options.agent ?? ''
    const on = open && Array.from(q).length >= 2
    const [attempt, setAttempt] = useState(0)
    const kinds = SERVER_KINDS[filter]
    const grouped = useRequest(on, q, scope, [], attempt)
    const filtered = useRequest(on && kinds.length > 0, q, scope, kinds, attempt)

    const loading = useRef(false)
    const [loadingMore, setLoadingMore] = useState(false)
    const { answers, current, key, setAnswer } = filtered
    const loadMore = useCallback(() => {
        const kind = kinds.find((k) => answers?.[k]?.next)
        const cursor = kind && answers?.[kind]?.next
        if (!current || !kind || !cursor || loading.current) return
        loading.current = true
        setLoadingMore(true)
        search(q, { agent: scope || undefined, kinds: [kind], cursor })
            .then((response) => {
                const page = byKind(response)[kind]
                setAnswer((held) => {
                    const before = held?.answers?.[kind]
                    if (held?.key !== key || !before) return held
                    const results = [...before.results, ...(page?.results ?? [])]
                    return { ...held, answers: { ...held.answers, [kind]: { ...before, results, next: page?.next } } }
                })
            })
            // The rows held stay; scrolling to the end asks again.
            .catch(() => {})
            .finally(() => {
                loading.current = false
                setLoadingMore(false)
            })
    }, [answers, current, key, kinds, q, scope, setAnswer])

    return {
        /** Every kind, cut short. */
        grouped: grouped.answers,
        filtered: filtered.answers,
        /** An answer for these words is on its way. */
        pending: grouped.pending || filtered.pending,
        answered: on && grouped.current && !grouped.failed,
        failed: grouped.failed || filtered.failed,
        indexing: grouped.indexing,
        retry: () => setAttempt((n) => n + 1),
        loadMore,
        loadingMore,
    }
}
