import test from 'node:test'
import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, mkdirSync, writeFileSync, existsSync, rmSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

const client = fileURLToPath(new URL('../', import.meta.url))
const app = resolve(client, '../blood/threadlane')

// Capture the actual child environment without connecting to a relay.
function launched(env) {
  const probe = join(env.HOME, 'probe')
  writeFileSync(probe, '#!/bin/sh\nexec node -p "JSON.stringify(process.env)"\n', { mode: 0o700 })
  const cli = readFileSync(join(client, 'cli.mjs'), 'utf8')
  const input = cli.slice(0, cli.lastIndexOf('try { process.exitCode')) +
    "startWorker('box').source.pipe(process.stdout)\n"
  return JSON.parse(execFileSync(process.execPath, ['--input-type=module'], {
    cwd: client, input, env: { ...env, THREADLANE_WORKER_PROGRAM: probe }
  }))
}

function account(t, workers = []) {
  const HOME = mkdtempSync(join(tmpdir(), 'admission-'))
  t.after(async () => {
    try {
      await Promise.all(workers.map(async ({ marker }) => {
        writeFileSync(marker + '.release', '')
      }))
    } finally {
      await Promise.allSettled(workers.map(worker => worker.done))
      rmSync(HOME, { recursive: true, force: true })
    }
  })
  return { HOME, PATH: join(HOME, 'bin') + ':/usr/bin:/bin:' + dirname(process.execPath) }
}

test('only explicit relay homes isolate admission', t => {
  const env = account(t)
  assert.equal(launched(env).THREADLANE_RELAY_HOME, undefined)
  assert.equal(launched({ ...env, THREADLANE_RELAY_HOME: '' }).THREADLANE_RELAY_HOME, undefined)
  const isolated = join(env.HOME, 'station')
  assert.equal(launched({ ...env, THREADLANE_RELAY_HOME: isolated }).THREADLANE_RELAY_HOME, isolated)
})

async function until(ready) {
  for (let i = 0; i < 400; i++) {
    if (ready()) return
    await delay(25)
  }
  assert.fail('Timed out waiting for fixture')
}

for (const cloudFirst of [true, false]) {
  for (const benchmark of [false, true]) {
    test(`${cloudFirst ? 'cloud' : 'local'} first, competing with ${benchmark ? 'benchmark' : 'job'}`, {
      skip: !existsSync(app) && !process.env.CI
    }, async t => {
      const workers = []
      const local = account(t, workers)
      const cloud = launched(local)
      const cwd = local.HOME
      const pool = join(cwd, '.threadlane-blood/jobs')
      // Both launch paths consult the shared board for local permission receipts.
      execFileSync(app, ['project'], { cwd, env: local })
      assert.ok(existsSync(join(cwd, '.threadlane-blood/threadlane.db')))
      mkdirSync(join(cwd, 'bin'))
      writeFileSync(join(cwd, 'bin/codex'), `#!/bin/sh
touch "$MARK"
while [ -d "$HOME" ] && [ ! -f "$MARK.release" ]; do sleep .05; done
echo '{"type":"item.completed","item":{"type":"agent_message","text":"done"}}'
`, { mode: 0o700 })
      function run(env, name, measure) {
        const marker = join(cwd, name)
        const dir = join(pool, '.job-' + name)
        mkdirSync(dir, { recursive: true })
        writeFileSync(join(dir, 'ticket'), JSON.stringify({ node: 'Local', agent: 0, prompt: 'fixture', review: false }))
        const args = measure ? ['benchmark', '15', '--', join(cwd, 'bin/codex')] : ['--threadlane-worker', dir]
        const child = spawn(app, args, { cwd, env: { ...env, MARK: marker }, stdio: 'inherit' })
        const done = once(child, 'exit').catch(error => [null, error])
        workers.push({ marker, done })
        return { marker, done }
      }
      const first = run(cloudFirst ? cloud : local, 'first', benchmark && !cloudFirst)
      await until(() => existsSync(first.marker))
      const second = run(cloudFirst ? local : cloud, 'second', benchmark && cloudFirst)
      const state = join(pool, 'measurement-state')
      await until(() => existsSync(second.marker) || (benchmark && cloudFirst
        ? existsSync(state) && readFileSync(state, 'utf8') === 'draining'
        : existsSync(join(pool, '.job-second/holding'))))
      assert.ok(!existsSync(second.marker))
      writeFileSync(first.marker + '.release', '')
      await until(() => existsSync(second.marker))
      writeFileSync(second.marker + '.release', '')
      for (const job of [first, second]) assert.equal((await job.done)[0], 0)
    })
  }
}
