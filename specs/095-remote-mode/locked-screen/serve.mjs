// Times the agent's browser on a test page. The page reports each click here, so the clock is
// this process's and not the page's, which the locked screen may slow down.
//   node serve.mjs [port] [seconds before you lock the screen]
import { createServer } from 'node:http'

const port = Number(process.argv[2] ?? 4791)
const before = Number(process.argv[3] ?? 40) * 1000

const PAGE = `<!doctype html><meta charset="utf-8"><title>Locked screen test</title>
<style>body{margin:24px;font:20px system-ui}canvas{display:block;margin-top:16px}</style>
<button id="b">Step</button> <span id="n">0 clicks</span><canvas id="c" width="900" height="480"></canvas>
<script>
// Noise, so a picture that was really drawn is a large file and a blank one is a small file.
const g = c.getContext('2d'), d = g.createImageData(900, 480)
for (let i = 0; i < d.data.length; i++) d.data[i] = i % 4 === 3 ? 255 : Math.random() * 256
g.putImageData(d, 0, 0)
let clicks = 0, frames = 0
const tick = () => { frames++; requestAnimationFrame(tick) }
tick()
b.onclick = () => {
    n.textContent = ++clicks + ' clicks'
    fetch('/click', { method: 'POST', body: JSON.stringify({ clicks, frames, visibility: document.visibilityState }) })
}
</script>`

const start = Date.now()
const rounds = []
let opened = 0
let marks = []

const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]

function finish() {
    if (marks.length < 4) {
        if (opened) console.log(`round ${rounds.length + 1}: only ${marks.length} of 4 clicks arrived`)
        if (opened) rounds.push({ at: opened, bad: true })
        return
    }
    const at = marks.map((mark) => mark.at)
    const click = at[3] - at[2]
    const round = {
        at: opened,
        open: at[0] - opened,
        read: at[1] - at[0],
        picture: at[2] - at[1],
        click,
        frames: marks[3].frames,
        visibility: marks[3].visibility,
    }
    rounds.push(round)
    const locked = opened - start > before ? 'locked  ' : 'unlocked'
    const ms = (name) => `${name} ${String(round[name]).padStart(5)} ms`
    console.log(
        `${String(rounds.length).padStart(3)}  ${locked}  ${['open', 'read', 'picture', 'click'].map(ms).join('  ')}  frames ${round.frames}  ${round.visibility}`
    )
}

function summary() {
    finish()
    opened = 0
    const good = rounds.filter((round) => !round.bad)
    const early = good.filter((round) => round.at - start <= before)
    const late = good.filter((round) => round.at - start > before)
    console.log(`\n${good.length} good rounds, ${rounds.length - good.length} incomplete`)
    if (!early.length || !late.length) return console.log('Rounds from before and after the lock are both needed.')
    for (const name of ['open', 'read', 'picture', 'click']) {
        const [a, b] = [early, late].map((part) => median(part.map((round) => round[name])))
        const worst = Math.max(...late.map((round) => round[name]))
        console.log(`${name.padEnd(8)} unlocked ${a} ms, locked ${b} ms (worst ${worst} ms)  ${b <= 2 * a ? 'ok' : 'SLOW'}`)
    }
}

createServer((req, res) => {
    if (req.method === 'POST' && req.url === '/click') {
        const at = Date.now()
        let body = ''
        req.on('data', (part) => (body += part))
        req.on('end', () => {
            try {
                marks.push({ at, ...JSON.parse(body) })
            } catch {
                console.log('a click report could not be read')
            }
            res.end()
        })
    } else if (req.url === '/') {
        if (opened) finish()
        opened = Date.now()
        marks = []
        res.setHeader('content-type', 'text/html')
        res.end(PAGE)
    } else {
        res.statusCode = 404
        res.end()
    }
}).listen(port, '127.0.0.1', () => {
    console.log(`http://127.0.0.1:${port}/  Lock the screen ${before / 1000} s from now. Ctrl+C ends the test and prints the summary.\n`)
})

process.on('SIGINT', () => {
    summary()
    process.exit(0)
})
