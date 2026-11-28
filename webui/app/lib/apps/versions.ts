// How the version history describes one version of an app (spec 071 FR-017, frame M).

import type { AppVersionSummary } from '../../api/endpoints/apps'
import { relativeTime } from '../format'

export type VersionLine = {
    /** "2m ago · Archivist · verified". */
    text: string
    /** The check found problems: the line carries an amber dot. */
    problems: boolean
}

type Verification = { state?: string; problems?: unknown[] }

export function describeVersion(
    version: Pick<AppVersionSummary, 'created_at' | 'origin' | 'verification'>,
    agentName: (agentId: string) => string,
    now: number = Date.now()
): VersionLine {
    const [kind, id = ''] = version.origin.split(/:(.*)/s)
    // Add to rail copies a page of a chat; every other version is a driver's.
    const who = kind === 'driver' ? agentName(id) : 'from a chat page'
    const verification = (version.verification ?? {}) as Verification
    const count = verification.state === 'problems' ? (verification.problems?.length ?? 0) : 0
    const check =
        count > 0
            ? `${count} problem${count === 1 ? '' : 's'}`
            : verification.state === 'clean'
              ? 'verified'
              : verification.state === 'unverified'
                ? 'unchecked'
                : ''
    return {
        text: [relativeTime(version.created_at, now), who, check].filter(Boolean).join(' · '),
        problems: count > 0,
    }
}
