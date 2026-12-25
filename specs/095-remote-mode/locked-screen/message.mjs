// Prints the message that makes a dummyplug agent run script.py.
import { readFileSync } from 'node:fs'
const code = readFileSync(new URL('script.py', import.meta.url), 'utf8')
console.log(JSON.stringify({ tool: 'execute_python', arguments: { code } }))
