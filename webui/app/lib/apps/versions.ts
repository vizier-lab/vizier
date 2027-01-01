// How the version history describes one version of an app.

import type { AppVersionSummary } from '../../api/endpoints/apps'
import { relativeTime } from '../format'

/** What changed as the title, with the number and time under it; else the number and the time. */
export function describeVersion(version: Pick<AppVersionSummary, 'version' | 'summary' | 'created_at'>, now: number = Date.now()) {
    const when = relativeTime(version.created_at, now)
    return version.summary ? { title: version.summary, detail: `v${version.version} · ${when}` } : { title: `Version ${version.version}`, detail: when }
}
