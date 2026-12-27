import type { z } from 'zod'

/** Arguments the agent sent, checked; the message says what to fix. */
export function parseArgs<T>(schema: z.ZodType<T>, args: Record<string, unknown>): T {
    const result = schema.safeParse(args)
    if (result.success) return result.data
    const issue = result.error.issues[0]
    throw new Error(`${issue.path.join('.') || 'arguments'}: ${issue.message}`)
}
