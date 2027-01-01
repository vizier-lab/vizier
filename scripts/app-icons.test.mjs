// The agent's list of app icons must be the one the picker draws: a name it lacks is never used,
// and one it invents shows the app's first letter.
//
//   node --test scripts/app-icons.test.mjs
//   UPDATE=1 node --test scripts/app-icons.test.mjs   writes the list again

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const listPath = join(root, 'app/src-tauri/assets/app-icons.txt')

test('the agent’s icon list matches the picker’s', async () => {
    const { appIcons } = await import(pathToFileURL(join(root, 'design/src/icons/apps.ts')).href)
    const list = appIcons.map(({ group, icons }) => `${group}: ${icons.map((i) => i.name).join(', ')}\n`).join('')
    if (process.env.UPDATE) writeFileSync(listPath, list)
    assert.equal(readFileSync(listPath, 'utf8'), list)
})
