// A message that begins with `/name` is the engine's to answer, and it knows only the agent's own
// skills. One the page brings along (a project's) is asked for in words instead, and is drawn as typed.

const TYPED = /^\/(\S+)(?:\s+([\s\S]*))?$/
const ASKED = /^Follow the project skill `\/([^`\s]+)`(?:: ([\s\S]*)|\.)$/

/** What is sent for a message, where `names` are the skills the page brings along. */
export function askForHostSkill(text: string, names: readonly string[]): string {
    const [, typed = '', input = ''] = TYPED.exec(text.trim()) ?? []
    const name = names.find((n) => n.toLowerCase() === typed.toLowerCase())
    if (!name) return text
    return `Follow the project skill \`/${name}\`${input ? `: ${input}` : '.'}`
}

/** A sent message as the person typed it. */
export const asTyped = (text: string) => text.replace(ASKED, (_, name: string, input?: string) => (input ? `/${name} ${input}` : `/${name}`))
