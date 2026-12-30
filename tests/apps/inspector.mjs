// Safari's web inspector, spoken to directly: how ios.mjs reads the app's page in a simulator. Messages are property
// lists (sent as XML, answered as binary) with the inspector's JSON inside.
import { connect } from 'node:net';
import { randomUUID } from 'node:crypto';
import { until } from './page.mjs';

const xml = (v) =>
  Buffer.isBuffer(v) ? `<data>${v.toString('base64')}</data>`
  : typeof v === 'boolean' ? (v ? '<true/>' : '<false/>')
  : typeof v === 'number' ? `<integer>${v}</integer>`
  : typeof v === 'string' ? `<string>${v.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</string>`
  : `<dict>${Object.entries(v).map(([k, x]) => `<key>${k}</key>${xml(x)}`).join('')}</dict>`;

/** Reads a binary property list. */
function plist(b) {
  const end = b.length - 32;
  const [offBytes, refBytes] = [b[end + 6], b[end + 7]];
  const [count, top, table] = [8, 16, 24].map((o) => Number(b.readBigUInt64BE(end + o)));
  const offsets = Array.from({ length: count }, (_, i) => b.readUIntBE(table + i * offBytes, offBytes));
  const read = (n) => {
    let p = offsets[n];
    const [kind, low] = [b[p] >> 4, b[p] & 15];
    p++;
    if (kind === 0) return low === 9 ? true : low === 8 ? false : null;
    if (kind === 1) return low === 3 ? Number(b.readBigInt64BE(p)) : low > 3 ? 0 : b.readUIntBE(p, 1 << low);
    if (kind === 2) return low === 3 ? b.readDoubleBE(p) : b.readFloatBE(p);
    let size = low;
    if (low === 15) { const bytes = 1 << (b[p] & 15); size = b.readUIntBE(p + 1, bytes); p += 1 + bytes; }
    if (kind === 4) return b.subarray(p, p + size);
    if (kind === 5) return b.toString('latin1', p, p + size);
    if (kind === 6) return Buffer.from(b.subarray(p, p + size * 2)).swap16().toString('utf16le');
    const ref = (i) => read(b.readUIntBE(p + i * refBytes, refBytes));
    if (kind === 10) return Array.from({ length: size }, (_, i) => ref(i));
    if (kind === 13) return Object.fromEntries(Array.from({ length: size }, (_, i) => [ref(i), ref(i + size)]));
    return null;
  };
  return read(top);
}

export class Inspector {
  #me = randomUUID().toUpperCase();
  #sender = randomUUID().toUpperCase();
  #id = 0;
  #waiting = new Map();
  #apps = new Map();
  #pages = new Map();
  #target = null;
  onError = () => {};

  /** `path` = the simulator's RWI_LISTEN_SOCKET. */
  async open(path, bundle) {
    this.socket = connect(path);
    let rest = Buffer.alloc(0);
    this.socket.on('error', () => {});
    this.socket.on('data', (d) => {
      rest = Buffer.concat([rest, d]);
      while (rest.length >= 4 && rest.length >= 4 + rest.readUInt32BE()) {
        const size = rest.readUInt32BE();
        this.#message(plist(rest.subarray(4, 4 + size)));
        rest = rest.subarray(4 + size);
      }
    });
    this.#send('_rpc_reportIdentifier:', {});
    const app = await until(`${bundle} in the web inspector`, () => [...this.#apps].find(([, a]) => a.WIRApplicationBundleIdentifierKey === bundle)?.[0], 30000);
    const page = await until('its page', () => {
      this.#send('_rpc_forwardGetListing:', { WIRApplicationIdentifierKey: app });
      return Object.values(this.#pages.get(app) ?? {}).find((p) => /^tauri|^https?:/.test(p.WIRURLKey ?? ''))?.WIRPageIdentifierKey;
    }, 60000);
    this.#to = { WIRApplicationIdentifierKey: app, WIRPageIdentifierKey: page, WIRSenderKey: this.#sender };
    this.#send('_rpc_forwardSocketSetup:', { ...this.#to, WIRAutomaticallyPause: false });
    await until('the page to answer', () => this.#target, 20000);
    await this.send('Runtime.enable');
    await this.send('Console.enable').catch(() => {});
  }
  #to = {};

  #send(selector, argument) {
    const b = Buffer.from(`<?xml version="1.0" encoding="UTF-8"?><plist version="1.0">${xml({ __selector: selector, __argument: { WIRConnectionIdentifierKey: this.#me, ...argument } })}</plist>`);
    const size = Buffer.alloc(4);
    size.writeUInt32BE(b.length);
    this.socket.write(Buffer.concat([size, b]));
  }

  #message({ __selector: selector, __argument: a }) {
    if (selector === '_rpc_reportConnectedApplicationList:') for (const [id, app] of Object.entries(a.WIRApplicationDictionaryKey)) this.#apps.set(id, app);
    else if (selector === '_rpc_applicationConnected:' || selector === '_rpc_applicationUpdated:') this.#apps.set(a.WIRApplicationIdentifierKey, a);
    else if (selector === '_rpc_applicationDisconnected:') this.#apps.delete(a.WIRApplicationIdentifierKey);
    else if (selector === '_rpc_applicationSentListing:') this.#pages.set(a.WIRApplicationIdentifierKey, a.WIRListingKey);
    else if (selector === '_rpc_applicationSentData:') this.#json(JSON.parse(a.WIRMessageDataKey.toString()));
  }
  #json(d) {
    if (d.method === 'Target.targetCreated' && d.params.targetInfo.type === 'page') this.#target = d.params.targetInfo.targetId;
    else if (d.method === 'Target.didCommitProvisionalTarget') this.#target = d.params.newTargetId;
    else if (d.method === 'Target.dispatchMessageFromTarget') this.#json(JSON.parse(d.params.message));
    else if (d.method === 'Console.messageAdded' && d.params.message.level === 'error' && d.params.message.source === 'javascript') this.onError(d.params.message.text);
    else if (this.#waiting.has(d.id)) { this.#waiting.get(d.id)(d); this.#waiting.delete(d.id); }
  }

  send(method, params = {}) {
    return new Promise((resolve, reject) => {
      const id = ++this.#id;
      const t = setTimeout(() => { this.#waiting.delete(id); reject(new Error(`${method} timed out`)); }, 30000);
      this.#waiting.set(id, (d) => { clearTimeout(t); d.error ? reject(new Error(d.error.message)) : resolve(d.result); });
      const data = JSON.stringify({ id: ++this.#id, method: 'Target.sendMessageToTarget', params: { targetId: this.#target, message: JSON.stringify({ id, method, params }) } });
      this.#send('_rpc_forwardSocketData:', { ...this.#to, WIRSocketDataKey: Buffer.from(data) });
    });
  }

  async ev(expression) {
    let r = await this.send('Runtime.evaluate', { expression: `Promise.resolve((0, eval)(${JSON.stringify(expression)})).then((v) => JSON.stringify({ v }))` });
    if (r.wasThrown) throw new Error(r.result.description);
    r = await this.send('Runtime.awaitPromise', { promiseObjectId: r.result.objectId, returnByValue: true });
    if (r.wasThrown) throw new Error(r.result.description ?? String(r.result.value));
    return JSON.parse(r.result.value).v;
  }

  close() { this.socket?.destroy(); }
}
