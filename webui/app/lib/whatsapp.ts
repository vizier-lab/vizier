// A WhatsApp connection's settings as the form holds them. Pure: the screen draws them.

export type WhatsAppSettings = {
    phone_number: string
    allowed_numbers: string[]
    groups: boolean
}

export type WhatsAppDraft = { phone: string; allowed: string; groups: boolean }

/** The punctuation people write in a number: "+62 812-3456 (789)". */
const PUNCTUATION = /[\s+()-]/g

export function draftOf(settings?: Record<string, unknown>): WhatsAppDraft {
    const allowed = Array.isArray(settings?.allowed_numbers) ? settings.allowed_numbers.filter((n) => typeof n === 'string') : []
    return {
        phone: typeof settings?.phone_number === 'string' ? settings.phone_number : '',
        allowed: allowed.join('\n'),
        groups: settings?.groups === true,
    }
}

/** What is saved: the account's number as digits, and one allowed entry per line or comma. */
export function settingsOf(draft: WhatsAppDraft): WhatsAppSettings {
    return {
        phone_number: draft.phone.replace(PUNCTUATION, ''),
        allowed_numbers: draft.allowed.split(/[\n,]/).map((entry) => entry.trim()).filter(Boolean),
        groups: draft.groups,
    }
}

/** Only the account's number is needed: no list answers anyone, and groups stay off. */
export function isComplete(draft: WhatsAppDraft): boolean {
    return settingsOf(draft).phone_number !== ''
}

/** Whether the optional settings hold anything, so the form shows them rather than hiding what is set. */
export function hasAdvanced(draft: WhatsAppDraft): boolean {
    return draft.groups || settingsOf(draft).allowed_numbers.length > 0
}

/** "Anyone who writes to this number", or the numbers answered. */
export function answersText(settings: Record<string, unknown>): string {
    const allowed = settingsOf(draftOf(settings)).allowed_numbers
    if (allowed.length === 0 || allowed.includes('*')) return 'Anyone who writes to this number'
    return allowed.map((n) => `+${n.replace(PUNCTUATION, '')}`).join(', ')
}

/** "Expires in 2:41"; "Expired" once past. */
export function expiryText(expiresAt: string, now: number): string {
    const left = Math.round((new Date(expiresAt).getTime() - now) / 1000)
    if (left <= 0) return 'Expired'
    return `Expires in ${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`
}
