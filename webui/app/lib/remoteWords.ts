// What the pages say of a computer lent to a conversation.

/** "web browser", "web browser and files", "web browser, files and terminal". */
export function toolWords(labels: string[]): string {
    const words = labels.map((label) => label.charAt(0).toLowerCase() + label.slice(1))
    if (words.length < 2) return words[0] ?? 'tools'
    return `${words.slice(0, -1).join(', ')} and ${words[words.length - 1]}`
}

/** The line over the message box on every device but the computer itself. */
export function hostWords(host: { name: string; connected: boolean }): string {
    return `Remote session of ${host.name}${host.connected ? '' : ' (offline)'}`
}
