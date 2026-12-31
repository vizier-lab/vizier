// Progress of an agent's setup, from the downloads its build reports.
import type { SetupState } from '../api/endpoints/agents'
import { bytes } from './format'

export type SetupSample = { at: number; progress: number }

/** Recent samples kept per starting agent, enough for a steady rate. */
export const SAMPLES = 5

/** 0..1 from a setup's downloads, or null when it reports none. */
export function setupProgress(s: SetupState): number | null {
    const ds = s.downloads.filter(
        (d) =>
            (typeof d.progress === 'number' && d.progress >= 0) ||
            (typeof d.completed === 'number' && typeof d.total === 'number' && d.total > 0)
    )
    if (!ds.length) return null
    return (
        ds.reduce((a, d) => {
            if (typeof d.progress === 'number') return a + Math.min(1, Math.max(0, d.progress))
            return a + (d.completed ?? 0) / (d.total ?? 1)
        }, 0) / ds.length
    )
}

/** Seconds left, extrapolated from the recent samples; null until there are two that moved. */
export function eta(samples: SetupSample[] | undefined): number | null {
    if (!samples || samples.length < 2) return null
    const a = samples[0]
    const b = samples[samples.length - 1]
    const rate = (b.progress - a.progress) / ((b.at - a.at) / 1000)
    if (!(rate > 0)) return null
    return Math.ceil((1 - b.progress) / rate)
}

export type SetupLine = {
    /** What it is doing: "Downloading speech model 'small'". */
    step: string
    /** "412 MB of 1.2 GB", when one download reports its size. */
    size?: string
    /** 0 to 100; undefined while the size is unknown. */
    percent?: number
    /** "2 min left · 34%". */
    figures?: string
    /** A model is on its way, so there is progress to draw. */
    downloading: boolean
}

function left(seconds: number | null): string | undefined {
    if (seconds == null) return undefined
    return seconds < 60 ? `${seconds} s left` : `${Math.ceil(seconds / 60)} min left`
}

/** An agent's setup in words and figures, for the banner over its conversation. */
export function setupLine(setup: SetupState | undefined, samples: SetupSample[] | undefined): SetupLine {
    const step = setup?.message || 'Building tools'
    const running = setup?.phase === 'downloading' ? setup.downloads.filter((d) => !d.error) : []
    if (!setup || running.length === 0) return { step, downloading: false }
    const progress = setupProgress({ ...setup, downloads: running })
    const percent = progress == null ? undefined : Math.round(progress * 100)
    // The size of one of several would not match the share, which is of them all.
    const only = running.length === 1 ? running[0] : undefined
    const size = only?.total ? `${bytes(only.completed ?? 0)} of ${bytes(only.total)}` : undefined
    const figures = percent == null ? undefined : [left(eta(samples)), `${percent}%`].filter(Boolean).join(' · ')
    return { step, size, percent, figures, downloading: true }
}
