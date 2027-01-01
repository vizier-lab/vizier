import type { Page } from '@playwright/test'

import { createPlugAgent, expect, login, send, test } from './fixtures'

const AGENT = 'e2e-plug'
const topic = () => `e2e-${Date.now()}-${Math.floor(Math.random() * 1000)}`

const react = (emoji: string, more: object = {}) =>
    JSON.stringify({ tool: 'react_to_message', arguments: { emoji }, ...more })

/** A chat that is still connecting keeps the message in the box, so this sends until it is gone. */
async function sendOnceConnected(page: Page, text: string) {
    await expect(async () => {
        await send(page, text)
        await expect(page.getByRole('textbox').first()).toHaveText('', { timeout: 1000 })
    }).toPass({ timeout: 15_000 })
}

test.describe('An agent reacts to a message', () => {
    test.beforeEach(async ({ page }) => {
        await login(page)
        await createPlugAgent(page, AGENT)
    })

    test('the emoji lands on the bubble in every open view, and is no step', async ({ page, context }) => {
        const url = `/${AGENT}/chat/${topic()}`
        await page.goto(url)
        const other = await context.newPage()
        await other.goto(url)
        await sendOnceConnected(page, react('👀'))
        for (const view of [page, other]) {
            await expect(view.locator('[data-bubble]').getByRole('img', { name: /^👀 from / })).toBeVisible()
        }
        await expect(page.getByText('Tool result', { exact: true })).toBeVisible()
        await expect(page.getByText(/^Worked/)).toHaveCount(0)

        await page.reload()
        await expect(page.getByRole('img', { name: /^👀 from / })).toHaveCount(1)
        await expect(page.getByText(/^Worked/)).toHaveCount(0)
    })

    test('a reaction can be the whole answer', async ({ page }) => {
        await page.goto(`/${AGENT}/chat/${topic()}`)
        await sendOnceConnected(page, react('🎉', { quiet: true }))
        const mark = page.getByRole('img', { name: /^🎉 from / })
        await expect(mark).toBeVisible()
        await expect(page.getByRole('button', { name: 'Send' })).toBeVisible()
        await expect(page.locator('[data-said]')).toHaveCount(0)
        await page.screenshot({ path: test.info().outputPath('reaction.png') })

        await page.reload()
        await expect(mark).toBeVisible()
        await expect(page.locator('[data-said]')).toHaveCount(0)
    })
})
