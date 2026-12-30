import { randomBytes, timingSafeEqual } from 'node:crypto'
import http from 'node:http'
import type { AddressInfo } from 'node:net'
import type { Ask } from './providers'

/** Tool calls in one message: the CLI runs its own loop, so the end of it is kept here. */
export const MAX_CALLS = 24

/**
 * Pip's tools (actions.ts) for a CLI, as an MCP server over HTTP: only on this PC, on a port and with a key made for
 * this one message, and gone when its answer ends. Agents never see it (theirs is `pebble-native mcp`).
 */
export async function serveTools(a: Pick<Ask, 'tools' | 'use'>): Promise<{ url: string; key: string; close(): void }> {
  const key = randomBytes(24).toString('hex'), expected = Buffer.from(`Bearer ${key}`)
  let calls = 0

  async function answer(m: { method?: unknown; params?: Record<string, unknown> }, gone: AbortSignal): Promise<{ result: unknown } | { error: unknown }> {
    switch (m.method) {
      case 'initialize': return { result: { protocolVersion: m.params?.protocolVersion ?? '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'pebble', version: '1' } } }
      case 'ping': return { result: {} }
      case 'tools/list': return { result: { tools: a.tools!.map(t => ({ name: t.name, description: t.description, inputSchema: t.schema })) } }
      case 'tools/call': {
        const r = ++calls > MAX_CALLS ? { text: 'That is enough for one message: tell the user what is done and what is left.', error: true }
          : await a.use!(String(m.params?.name), m.params?.arguments ?? {}, gone)
        return { result: { content: [{ type: 'text', text: r.text }], isError: !!r.error } }
      }
      default: return { error: { code: -32601, message: `method not found: ${String(m.method)}` } }
    }
  }

  const server = http.createServer((req, res) => {
    const given = Buffer.from(req.headers.authorization ?? '')
    if (given.length !== expected.length || !timingSafeEqual(given, expected)) { res.writeHead(403).end(); return }
    if (req.method !== 'POST') { res.writeHead(405).end(); return }
    let body = ''
    req.setEncoding('utf8')
    req.on('data', c => { body += c; if (body.length > 1e6) req.destroy() })
    req.on('end', async () => {
      let m: { id?: unknown; method?: unknown; params?: Record<string, unknown> }
      try { m = JSON.parse(body) } catch { res.writeHead(400).end(); return }
      if (!m || typeof m !== 'object' || Array.isArray(m)) { res.writeHead(400).end(); return }
      if (m.id === undefined) { res.writeHead(202).end(); return } // a notification
      // the CLI stopped waiting: its card goes too, or your yes would do something nobody hears of
      const gone = new AbortController()
      res.on('close', () => { if (!res.writableEnded) gone.abort() })
      const r = await answer(m, gone.signal).catch((err: Error) => ({ error: { code: -32603, message: err.message } }))
      if (!gone.signal.aborted) res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' }).end(JSON.stringify({ jsonrpc: '2.0', id: m.id, ...r }))
    })
  })
  await new Promise<void>((resolve, reject) => { server.once('error', reject); server.listen(0, '127.0.0.1', resolve) })
  return { url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/`, key, close: () => { server.close(); server.closeAllConnections() } }
}
