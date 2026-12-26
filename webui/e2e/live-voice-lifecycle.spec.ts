// Needs a server with a `dummyplug` provider: run it with VIZIER_URL set.
//
// The call's own cycle: leaving and coming back, a tab that loses the window without losing the call,
// and the two switches of the row.

import { createPlugAgent, expect, login, PLUG_VOICE, test } from './fixtures'

const AGENT = 'e2e-live-cycle'
const topic = () => `e2e-lc-${Date.now()}-${Math.floor(Math.random() * 1000)}`

test.use({
    permissions: ['microphone'],
    launchOptions: { args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'] },
})

const offered = (page: import('@playwright/test').Page) => page.getByRole('button', { name: 'Start live voice' })
const row = (page: import('@playwright/test').Page) => page.getByRole('group', { name: 'Live voice' })
const end = (page: import('@playwright/test').Page) => page.getByRole('button', { name: 'End live voice' })
const stateWord = (page: import('@playwright/test').Page) => page.locator('[role="status"][data-state]')

test.beforeEach(async ({ page }) => {
    await login(page)
    await createPlugAgent(page, AGENT, PLUG_VOICE)
})

test('T064 — leaving the conversation ends the call, and coming back starts clean', async ({ page }) => {
    const first = topic()
    const second = topic()
    await page.goto(`/${AGENT}/chat/${first}`)
    await expect(offered(page), 'the agent must offer live voice').toBeVisible({ timeout: 10_000 })
    await offered(page).click()
    await expect(end(page)).toBeVisible({ timeout: 10_000 })

    // Walking away from the conversation is one of the means of hiding the row (T090), and the
    // microphone goes with it.
    await page.goto(`/${AGENT}/chat/${second}`)
    await expect(offered(page)).toBeVisible({ timeout: 10_000 })
    await expect(row(page), 'no live row on the conversation we came back to').toBeHidden()

    // Nothing from the first visit is remembered here: no reason, no clock, no session.
    await offered(page).click()
    await expect(end(page)).toBeVisible({ timeout: 10_000 })
    await expect(stateWord(page)).not.toHaveAttribute('data-state', /ended|failed/)
    await end(page).click()
})

test('T064 — an ending keeps its reason on screen and the clock stops', async ({ page }) => {
    await page.goto(`/${AGENT}/chat/${topic()}`)
    await expect(offered(page), 'the agent must offer live voice').toBeVisible({ timeout: 10_000 })
    await offered(page).click()
    await expect(end(page)).toBeVisible({ timeout: 10_000 })

    const before = await stateWord(page).evaluate((el) => el.closest('[role="group"]')?.textContent ?? '')
    await end(page).click()
    await expect(stateWord(page)).toHaveAttribute('data-state', 'ended', { timeout: 10_000 })

    const word = await stateWord(page).textContent()
    expect(word, 'a word, not a code').toContain('Call ended')
    const after = await stateWord(page).evaluate((el) => el.closest('[role="group"]')?.textContent ?? '')
    // The reason is readable, and the time no longer moves.
    await page.waitForTimeout(1200)
    const still = await stateWord(page).evaluate((el) => el.closest('[role="group"]')?.textContent ?? '')
    expect(still.replace(/\d{1,2}:\d{2}/, ''), 'the clock does not keep ticking').toBe(
        after.replace(/\d{1,2}:\d{2}/, '')
    )
    expect(before, 'the row was live before the ending').not.toBe(after)
})

test('T064 — a hidden window does not end the call (FR-038)', async ({ page }) => {
    await page.goto(`/${AGENT}/chat/${topic()}`)
    await expect(offered(page), 'the agent must offer live voice').toBeVisible({ timeout: 10_000 })
    await offered(page).click()
    await expect(end(page)).toBeVisible({ timeout: 10_000 })

    // Background the tab the way a person does, then come back: the call is still running (its
    // live dot and stop control are the microphone indicator) and there is no ending.
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')))
    await page.waitForTimeout(500)
    await expect(end(page)).toBeVisible()
    await expect(stateWord(page)).not.toHaveAttribute('data-state', /ended|failed/)
    await end(page).click()
})

const mute = (page: import('@playwright/test').Page) => page.getByRole('button', { name: 'Mute microphone' })
const silence = (page: import('@playwright/test').Page) => page.getByRole('button', { name: 'Turn off spoken replies' })

test('muting is of this call, and nothing is sent while it lasts', async ({ page }) => {
    const sent: string[] = []
    page.on('websocket', (ws) => ws.on('framesent', (frame) => sent.push(String(frame.payload))))
    await page.goto(`/${AGENT}/chat/${topic()}`)
    await offered(page).click()
    await expect(stateWord(page)).toHaveAttribute('data-state', /listening|speaking/, { timeout: 10_000 })

    await mute(page).click()
    await expect(mute(page)).toHaveAttribute('aria-pressed', 'true')
    sent.length = 0
    // The browser's made-up microphone beeps every second.
    await page.waitForTimeout(3000)
    expect(sent.filter((frame) => /live_voice_(audio|speech_start)/.test(frame))).toEqual([])

    await end(page).click()
    await page.getByRole('button', { name: 'Start again' }).click()
    await expect(mute(page)).toHaveAttribute('aria-pressed', 'false', { timeout: 10_000 })
    await end(page).click()
})

test('turning spoken replies off is remembered on this device', async ({ page }) => {
    await page.goto(`/${AGENT}/chat/${topic()}`)
    await offered(page).click()
    await silence(page).click({ timeout: 10_000 })
    await expect(silence(page)).toHaveAttribute('aria-pressed', 'true')
    await end(page).click()

    await page.reload()
    await offered(page).click({ timeout: 10_000 })
    await expect(silence(page)).toHaveAttribute('aria-pressed', 'true', { timeout: 10_000 })
    await silence(page).click()
    await expect(silence(page)).toHaveAttribute('aria-pressed', 'false')
    await end(page).click()
})

test('an agent without a voice takes calls, with no speaker button', async ({ page }) => {
    const textOnly = `${AGENT}-text`
    await createPlugAgent(page, textOnly, { stt: true, stt_settings: { provider: 'dummyplug' } })
    await page.goto(`/${textOnly}/chat/${topic()}`)
    await offered(page).click({ timeout: 10_000 })
    await expect(mute(page)).toBeVisible({ timeout: 10_000 })
    await expect(silence(page)).toBeHidden()
    await end(page).click()
})
