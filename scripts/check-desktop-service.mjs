import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtemp, rm } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { setTimeout as delay } from 'node:timers/promises'

async function bind(server) {
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  return 'http://127.0.0.1:' + server.address().port
}

test('桌面服务默认走火山，中文结果经过本地转发后保持一致', { timeout: 90000 }, async () => {
  // 不访问真实服务、不读取个人设置、不使用录音。
  const dir = await mkdtemp(join(tmpdir(), 'voiceslate-check-'))
  const result = '我没有改主意，计划仍是 12 月 24 日。'
  const mock = createServer((req, res) => {
    req.resume()
    res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' })
    res.end(JSON.stringify({ text: result }))
  })
  const reserve = createServer()
  const endpoint = await bind(mock)
  const url = await bind(reserve)
  await new Promise((done) => reserve.close(done))
  const server = spawn(process.execPath, [process.argv[2] || 'resources/backend/server.mjs'], {
    windowsHide: true,
    stdio: ['ignore', 'inherit', 'inherit'],
    env: {
      SystemRoot: process.env.SystemRoot,
      PATH: process.env.PATH,
      APPDATA: dir,
      USERPROFILE: dir,
      HOME: dir,
      TEMP: dir,
      TMP: dir,
      VOICE_SLATE_BACKEND_DATA_DIR: dir,
      VOICE_SLATE_BACKEND_HOST: '127.0.0.1',
      VOICE_SLATE_BACKEND_PORT: new URL(url).port,
      STT_PROVIDER_REGISTRY: JSON.stringify({
        'local-whisper': { type: 'whisper', model: 'base', endpoint, auth: 'none' },
      }),
    },
  })
  try {
    for (let i = 0; i < 450; i++) {
      assert.equal(server.exitCode, null, '本机服务提前退出')
      if ((await fetch(url + '/health').catch(() => null))?.ok) break
      await delay(150)
    }
    const info = await (await fetch(url + '/api/stt/providers?provider=cloud-opus')).json()
    assert.equal(info.provider, 'cloud-opus')
    assert.equal(info.upstream_provider, 'volcengine-flash')
    const body = new FormData()
    body.set('file', new Blob(['test-only']), 'test.wav')
    const reply = await fetch(url + '/api/proxy/stt?provider=local-whisper', {
      method: 'POST',
      body,
    })
    assert.equal(reply.status, 200)
    assert.equal((await reply.json()).text, result)
  } finally {
    if (server.exitCode === null) {
      const closed = once(server, 'exit')
      server.kill()
      await closed
    }
    mock.closeAllConnections()
    mock.close()
    await rm(dir, { recursive: true, force: true, maxRetries: 3 })
  }
})
