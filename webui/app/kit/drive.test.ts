// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { makeDriver } from './drive'

const page = `
  <h1>Habits</h1>
  <label for="name">Name</label><input id="name">
  <button id="add">Add</button>
  <button disabled>Locked</button>
  <ul id="list"><li>Walk</li></ul>
  <div hidden><button>Secret</button></div>`

beforeEach(() => {
    document.body.innerHTML = page
})

const refOf = (driver: ReturnType<typeof makeDriver>, name: string) => driver.outline().nodes.find((n) => n.ref && n.name === name)!.ref!

describe('driving a page from inside it', () => {
    it('outlines text and controls, and leaves hidden ones out', () => {
        const names = makeDriver().outline().nodes.map((n) => n.name)
        expect(names).toEqual(expect.arrayContaining(['Habits', 'Name', 'Add', 'Locked', 'Walk']))
        expect(names).not.toContain('Secret')
    })

    it('keeps a ref across reads', () => {
        const driver = makeDriver()
        expect(refOf(driver, 'Add')).toBe(refOf(driver, 'Add'))
    })

    it('types and clicks so the page listeners run', () => {
        const driver = makeDriver()
        const input = document.getElementById('name') as HTMLInputElement
        let typed = ''
        input.addEventListener('input', () => (typed = input.value))
        document.getElementById('add')!.addEventListener('click', () => {
            document.getElementById('list')!.insertAdjacentHTML('beforeend', `<li>${input.value}</li>`)
        })
        driver.type(refOf(driver, 'Name'), 'Read')
        driver.click(refOf(driver, 'Add'))
        expect(typed).toBe('Read')
        expect(driver.outline().nodes.map((n) => n.name)).toContain('Read')
    })

    it('refuses a disabled control and a ref that is gone', () => {
        const driver = makeDriver()
        expect(() => driver.click(refOf(driver, 'Locked'))).toThrow('disabled')
        const add = refOf(driver, 'Add')
        document.getElementById('add')!.remove()
        expect(() => driver.click(add)).toThrow('read the page again')
    })
})

describe('what the host asks', () => {
    it('reads, presses and waits for the page', async () => {
        document.body.innerHTML = '<button>Add</button>'
        document.querySelector('button')!.addEventListener('click', () => document.body.append('added'))
        const driver = makeDriver()
        const read = (await driver.perform('read', {})) as { nodes: { ref: string }[] }
        await driver.perform('act', { action: 'click', ref: read.nodes[0].ref })
        expect(await driver.perform('wait', { for: 'text', value: 'added' })).toEqual({ found: true })
        await expect(driver.perform('act', { action: 'click' })).rejects.toThrow('needs a ref')
    })
})
