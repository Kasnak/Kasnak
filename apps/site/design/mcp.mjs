// Talks to a headless kasnak-mcp over stdio. Set KASNAK_MCP to the exe.
import { spawn } from 'node:child_process';import { createInterface } from 'node:readline';
export async function open(exe = process.env.KASNAK_MCP || 'kasnak-mcp') {
  const p = spawn(exe, [], { stdio: ['pipe', 'pipe', 'ignore'] });const waiting = new Map();let last = 0;
  createInterface({ input: p.stdout }).on('line', (l) => {const m = l.trim() ? JSON.parse(l) : {};waiting.get(m.id)?.(m);});
  const send = (o) => p.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...o })}\n`);
  const rpc = (method, params) => new Promise((ok, fail) => {const id = ++last;waiting.set(id, (m) => (m.error ? fail(new Error(JSON.stringify(m.error))) : ok(m.result)));send({ id, method, params });});
  await rpc('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'motifs', version: '1' } });send({ method: 'notifications/initialized' });
  return { rpc, close: () => p.stdin.end(), async call(name, args = {}) {const r = await rpc('tools/call', { name, arguments: args });const text = r.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n');if (r.isError) throw new Error(`${name}: ${text}`);return { text, image: r.content.find((c) => c.type === 'image')?.data };}};
}
