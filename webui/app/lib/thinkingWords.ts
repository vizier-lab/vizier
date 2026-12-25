import { useEffect, useState } from 'react'

// Shown for every agent, so they suit any name or persona.
const WORDS = [
    'thinking',
    'pondering',
    'reasoning',
    'considering',
    'analyzing',
    'contemplating',
    'reflecting',
    'musing',
    'figuring it out',
    'working on it',
    'brewing ideas',
    'cooking up a response',
    'doing some brain yoga',
    'gathering thoughts',
    'having a think',
    'mapping it out',
    'putting pieces together',
    'reading between the lines',
    'stirring the pot',
    'tracing the logic',
    'unpacking this',
    'warming up the brain',
    'weighing options',
    'wrestling with ideas',
    'unraveling the mystery',
    'connecting the dots',
    'untangling the yarn',
    'chasing a hunch',
    'following the breadcrumbs',
    'shaking the idea tree',
    'herding stray thoughts',
    'turning it over',
    'looking under the rug',
    'sharpening the pencil',
    'checking the back of the napkin',
    'letting it simmer',
    'lining up the ducks',
    'consulting the rubber duck',
    'polishing the details',
]

/** One of the idle words a turn shows while it works; never `not`, so a rotation always changes. */
export const thinkingWord = (not?: string) => {
    const pool = WORDS.filter((w) => w !== not)
    return pool[Math.floor(Math.random() * pool.length)]
}

/** How long each thinking line stays before the next. */
export const THINKING_WORD_MS = 10_000

/**
 * The word on a line that says what the agent is doing, while it does it: one at once, and a
 * different one every `ms` for as long as `live`. The activity trail and the `/btw` side chat
 * share it, so both read the same way.
 */
export function useThinkingWord(live: boolean, ms = THINKING_WORD_MS): string {
    const [word, setWord] = useState(() => thinkingWord())
    useEffect(() => {
        if (!live) return
        const timer = setInterval(() => setWord((w) => thinkingWord(w)), ms)
        return () => clearInterval(timer)
    }, [live, ms])
    return word
}
