/** Keeps one request going at a time: a newer one aborts the last, whose answer is dropped. */
export function latest() {
    let current: AbortController | undefined
    return {
        /** `undefined` when a newer request, or `cancel`, took its place. */
        async run<T>(request: (signal: AbortSignal) => Promise<T>): Promise<T | undefined> {
            current?.abort()
            const mine = (current = new AbortController())
            try {
                const value = await request(mine.signal)
                return mine.signal.aborted ? undefined : value
            } catch (e) {
                if (mine.signal.aborted) return undefined
                throw e
            }
        },
        cancel: () => current?.abort(),
    }
}
