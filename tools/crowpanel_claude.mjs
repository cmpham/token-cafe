// Attach to an existing streaming Agent SDK Query. The caller serializes writes with turn starts.
import net from 'node:net';
import {mkdtemp, chmod, rmdir, unlink} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

export async function attachClaudeDial({query, sessionId, betweenTurns, readUsage = () => ({})}) {
  if (!sessionId || typeof betweenTurns !== 'function') throw Error('Supply the session ID and an idle-turn lock');
  const directory = await mkdtemp(path.join(os.tmpdir(), 'tc-dial-'));
  const socketPath = path.join(directory, 'sdk.sock');

  async function read() {
    const {applied} = await query.getSettings();
    const available = await query.supportedModels();
    const matches = m => m.value === applied.model || m.resolvedModel === applied.model;
    const current = available.find(matches);
    const models = available.filter(m => (matches(m) || m.supportsAutoMode === true)
      && (m.supportsEffort === false || (m.supportsEffort && m.supportedEffortLevels?.length)));
    return {model:current?.value || applied.model, effort:applied.effort ?? null,
      models:applied.ultracodeRequested ? [] : models.map(m => ({name:m.value, efforts:m.supportsEffort ? m.supportedEffortLevels : []}))};
  }

  async function handle(req) {
    if (req.session !== sessionId) throw Error('Session mismatch');
    if (req.action === 'read') {
      const {used, capacity, state} = await readUsage();
      return {...await read(), used, capacity, state};
    }
    if (req.action !== 'apply') throw Error('Unknown request');
    return await betweenTurns(async () => {
      const before = await read();
      const model = before.models.find(m => m.name === req.model);
      if (!model || before.model !== req.previous[0] || before.effort !== req.previous[1]
        || (model.efforts.length ? !model.efforts.includes(req.effort) : !!req.effort)) throw Error('Settings changed');
      await query.applyFlagSettings({model:req.model, effortLevel:req.effort || null});
      const after = await read();
      if (after.model !== req.model || (model.efforts.length && after.effort !== req.effort)) throw Error('Unconfirmed');
      return {confirmed:true};
    });
  }

  const server = net.createServer(conn => {
    let input = '', handled = false;
    conn.setEncoding('utf8');
    conn.setTimeout(5000, () => conn.destroy());
    conn.on('error', () => {});
    conn.on('data', async chunk => {
      if (handled) return;
      input += chunk;
      if (input.length > 4096) { conn.destroy(); return; }
      if (!input.includes('\n')) return;
      handled = true;
      try { conn.end(JSON.stringify(await handle(JSON.parse(input)))+'\n'); }
      catch { conn.end('{"error":"Check on Mac"}\n'); }
    });
  });
  await new Promise((resolve,reject) => {server.once('error', reject); server.listen(socketPath, resolve);});
  await chmod(socketPath, 0o600);
  return {socketPath, close:async () => {
    await new Promise(resolve => server.close(resolve));
    await unlink(socketPath).catch(e => {if (e.code !== 'ENOENT') throw e;});
    await rmdir(directory);
  }};
}
