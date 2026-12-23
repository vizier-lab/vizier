// How the version history describes one version of an app.

import type { AppVersionSummary } from '../../api/endpoints/apps'
import { relativeTime } from '../format'

export const describeVersion = (version: Pick<AppVersionSummary, 'created_at'>, now: number = Date.now()) =>
    relativeTime(version.created_at, now)
