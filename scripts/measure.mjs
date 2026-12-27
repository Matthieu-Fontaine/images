// Measures the application on a library, to compare one version with the next:
//
//   node scripts/measure.mjs <photo-app executable> <library> <new data folder>
//
// It starts its own copy of the application, on its own port and with its own
// data, so it never disturbs the one in use. The library is only read.

import { execFileSync, spawn } from 'node:child_process'
import { existsSync, readFileSync, statSync } from 'node:fs'
import path from 'node:path'

const PORT = '8431'
const BASE = `http://127.0.0.1:${PORT}`
const [executable, library, dataFolder] = process.argv.slice(2)
if (!dataFolder) fail('usage: node scripts/measure.mjs <executable> <library> <new data folder>')
if (existsSync(dataFolder)) fail(`${dataFolder} already exists: the first scan would not be one`)
if (await answers()) fail(`port ${PORT} is already in use`)

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const seconds = (since) => ((performance.now() - since) / 1000).toFixed(1)
const report = (label, value) => console.log(`${label.padEnd(44)} ${value}`)

let application
process.on('exit', () => application?.kill())

function fail(message) {
  console.error(message)
  process.exit(1)
}

async function answers() {
  return fetch(`${BASE}/api/status`).then(() => true, () => false)
}

async function get(address) {
  const start = performance.now()
  const response = await fetch(BASE + address)
  const body = await response.arrayBuffer()
  if (!response.ok) fail(`${address}: ${response.status} ${new TextDecoder().decode(body)}`)
  return { ms: performance.now() - start, body }
}

const json = async (address) => JSON.parse(new TextDecoder().decode((await get(address)).body))

async function start() {
  application = spawn(executable, {
    env: { ...process.env, PHOTO_PORT: PORT, PHOTO_DATA_DIR: dataFolder },
    stdio: 'ignore',
  })
  for (let attempt = 0; attempt < 200; attempt++) {
    if (await answers()) return
    await sleep(25)
  }
  fail('the application does not start')
}

async function stop() {
  const ended = new Promise((resolve) => application.once('exit', resolve))
  application.kill()
  await ended
}

/** Memory held by the application, in MB: now, and the most it ever used. */
function memory() {
  if (process.platform === 'win32') {
    const script = `$p = Get-Process -Id ${application.pid}; "$($p.WorkingSet64) $($p.PeakWorkingSet64)"`
    const output = execFileSync('powershell.exe', ['-NoProfile', '-Command', script], {
      encoding: 'utf8',
    })
    return output.trim().split(' ').map((bytes) => Math.round(bytes / 1024 / 1024))
  }
  const status = readFileSync(`/proc/${application.pid}/status`, 'utf8')
  return ['VmRSS', 'VmHWM'].map((name) =>
    Math.round(status.match(new RegExp(`${name}:\\s+(\\d+)`))[1] / 1024),
  )
}

/** Waits for the end of the scan, using the interface's requests meanwhile. */
async function scan() {
  const delays = []
  let inventory = 0
  const since = performance.now()
  for (;;) {
    const { scan } = await json('/api/status')
    if (!scan.progress) {
      if (scan.last?.outcome !== 'completed') fail(`scan: ${JSON.stringify(scan.last)}`)
      return { duration: seconds(since), inventory, delays: delays.sort((a, b) => a - b) }
    }
    if (scan.progress.phase === 'inventory') inventory = seconds(since)
    delays.push((await get('/api/weeks')).ms)
    await sleep(200)
  }
}

async function median(address) {
  const delays = []
  for (let count = 0; count < 20; count++) delays.push((await get(address)).ms)
  return `${delays.sort((a, b) => a - b)[10].toFixed(0)} ms`
}

await start()
const chosen = await fetch(`${BASE}/api/library`, {
  method: 'PUT',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ path: path.resolve(library) }),
})
if (!chosen.ok) fail(await chosen.text())

const first = await scan()
const { library: counts } = await json('/api/status')
report('Photos', `${counts.photos} (${counts.problems} problems)`)
report('First scan', `${first.duration} s, including ${first.inventory} s of inventory`)
const slowest = first.delays.at(-1).toFixed(0)
const usual = first.delays[Math.floor(first.delays.length / 2)].toFixed(0)
report('Weeks requested during the scan', `usually ${usual} ms, at worst ${slowest} ms`)
report('Memory during the scan, at most', `${memory()[1]} MB`)
await stop()

await start()
const again = await scan()
const { scan: ended } = await json('/api/status')
if (ended.last.added + ended.last.modified + ended.last.moved > 0) fail('unexpected changes')
report('New scan without change', `${again.duration} s`)
await sleep(2000)
report('Memory at rest', `${memory()[0]} MB`)

const largest = (groups) => groups.reduce((a, b) => (b.count > a.count ? b : a)).key
const week = `/api/photos?week=${largest(await json('/api/weeks'))}`
const folder = `/api/photos?folder=${encodeURIComponent(largest(await json('/api/folders')))}`
report('Weeks', await median('/api/weeks'))
report('Folders', await median('/api/folders'))
report('Photos of the largest week', await median(week))
report('Photos of the largest folder', await median(folder))
const { groups } = await json('/api/duplicates')
report('Duplicates', `${await median('/api/duplicates')} for ${groups.length} groups`)
if (groups.length > 0) report('Copies of one group', await median(`/api/duplicates/${groups[0].hash}`))
report('Status', await median('/api/status'))
await stop()
report('Index', `${(statSync(path.join(dataFolder, 'index.sqlite')).size / 1024 / 1024).toFixed(0)} MB`)
