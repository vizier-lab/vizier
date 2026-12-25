import type { SecretUse } from '../api/endpoints/secrets'

/** The line under a secret: the connections that refer to it. */
export const usedBy = (uses: SecretUse[]): string => (uses.length === 0 ? 'Not used' : `Used by ${uses.map((u) => u.name).join(', ')}`)

/** What stops when it is deleted, a line each. */
export const usesOf = (uses: SecretUse[]): string[] => uses.map((u) => (u.agents == null ? u.name : `${u.name}, ${u.agents === 1 ? '1 agent' : `${u.agents} agents`}`))
