import type { UpdateProgress } from '../api/transport'

/** An update install in flight, or the one that failed. */
export type UpdateInstall = { version?: string; progress: UpdateProgress | { stage: 'starting' } | { stage: 'failed'; error: string } }

export type InstallView = {
    label: string
    /** 0–100, or undefined while the size or stage gives no measure. */
    value?: number
    state: 'running' | 'failed'
    detail?: string
}

const megabytes = (bytes: number) => `${(bytes / 1_000_000).toFixed(1)} MB`

/** What the progress bar says for an install at this stage. */
export function installView({ version, progress }: UpdateInstall): InstallView {
    const name = version ? `Vizier ${version}` : 'the update'
    switch (progress.stage) {
        case 'starting':
            return { label: `Getting ${name}`, state: 'running' }
        case 'downloading': {
            const { downloaded, total } = progress
            if (!total) return { label: `Downloading ${name}`, state: 'running', detail: `${megabytes(downloaded)} so far` }
            return {
                label: `Downloading ${name}`,
                state: 'running',
                value: Math.min(100, (downloaded / total) * 100),
                detail: `${megabytes(downloaded)} of ${megabytes(total)}`,
            }
        }
        case 'installing':
            return { label: `Installing ${name}…`, state: 'running' }
        case 'restarting':
            return { label: 'Restarting…', state: 'running' }
        case 'failed':
            return { label: `${version ? `Vizier ${version}` : 'The update'} could not be installed`, state: 'failed', detail: progress.error }
    }
}
