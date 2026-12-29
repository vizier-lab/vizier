import { DotBoard, Wordmark, brands } from '@vizier/design'
import { createContext, useContext, useEffect, useState, type ReactNode } from 'react'

export type AuthStatus = { tone: 'live' | 'failed' | 'off'; text: ReactNode } | null

const DOT = { live: 'bg-live', failed: 'bg-failed', off: 'bg-border-strong' } as const

const REPO = 'https://github.com/vizier-lab/vizier'

const Busy = createContext<(busy: boolean) => void>(() => {})

/** Runs the board's rings while a form on it waits for an answer. Elsewhere, as in a dialog, nothing. */
export function useAuthBusy(busy: boolean) {
    const setBusy = useContext(Busy)
    useEffect(() => {
        if (!busy) return
        setBusy(true)
        return () => setBusy(false)
    }, [busy, setBusy])
}

/** What a sign-in screen asks, with one line on it. */
export function AuthHeading({ title, children }: { title: ReactNode; children?: ReactNode }) {
    return (
        <div className="flex flex-col gap-6 text-center text-balance">
            <h1 className="type-display text-fg">{title}</h1>
            {children && <p className="type-ui-para text-muted">{children}</p>}
        </div>
    )
}

/**
 * The sign-in frame: one inset filled by the dot board, with the form under the mark and one status
 * line at its foot. The mark and the wordmark light up with the server, the same fact the status line words.
 */
export function AuthFrame({ live, status, arriving, children }: { live: boolean; status: AuthStatus; /** A first visit: the mark grows out of the board. */ arriving?: boolean; children: ReactNode }) {
    const [busy, setBusy] = useState(false)
    return (
        <div className="flex h-dvh bg-shell p-12 text-fg max-lg:bg-panel max-lg:p-0">
            <div className="relative flex min-w-0 flex-1 overflow-hidden rounded-2xl surface-sheet pt-safe pb-safe max-lg:rounded-none max-lg:shadow-none forced-colors:border">
                <DotBoard
                    live={live}
                    busy={busy}
                    arriving={arriving}
                    header={<Wordmark size={28} state={live ? 'live' : 'idle'} />}
                    footer={
                        <div className="flex min-w-0 flex-1 items-center gap-16">
                            <p className="flex min-w-0 flex-1 items-center gap-8 type-mono-xs text-faint" role="status">
                                {status && (
                                    <>
                                        <span aria-hidden className={`size-6 shrink-0 rounded-pill ${DOT[status.tone]}`} />
                                        <span className="truncate">{status.text}</span>
                                    </>
                                )}
                            </p>
                            <p className="type-small text-faint max-sm:hidden">Your own inner circle.</p>
                        </div>
                    }
                >
                    <Busy.Provider value={setBusy}>{children}</Busy.Provider>
                </DotBoard>
                {/* After the form, so the keyboard reaches the form first. */}
                <div className="absolute top-0 right-0 pt-safe">
                    <div className="flex h-56 items-center pr-16 max-lg:pr-12">
                        <a
                            href={REPO}
                            target="_blank"
                            rel="noreferrer"
                            aria-label="Vizier on GitHub"
                            title="Vizier on GitHub"
                            className="grid size-34 place-items-center rounded-md text-muted transition-colors hover:bg-raised hover:text-fg max-lg:size-44"
                        >
                            <svg viewBox="0 0 24 24" aria-hidden className="size-18 fill-current">
                                <path d={brands.github.path} />
                            </svg>
                        </a>
                    </div>
                </div>
                <span aria-hidden className="pointer-events-none absolute inset-0 rounded-2xl sheet-edge max-lg:hidden" />
            </div>
        </div>
    )
}
