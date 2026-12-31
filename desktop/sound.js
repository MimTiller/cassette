// What a computer plays, for a screen share: all of it but this app, or one program. The browser engine's own capture has the
// call in it, so everybody would hear themselves. Given out as 48 kHz stereo 32 bit floats, about 100 times a second.
//
//   choices(pids)          [{ id, name }] of the programs that play something now
//   start(what, pids, hear, over)   `what` is 'all', 'app:<id>' or 'window:<handle>'; answers a function that ends it, or null
const { spawn, execFile } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const RATE = 48000;
const FRAME = 8;

function run(file, args, options) {
  return new Promise((done, fail) => execFile(file, args, { timeout: 4000, maxBuffer: 1 << 24, windowsHide: true, ...options }, (why, out) => (why ? fail(why) : done(out))));
}

// ---- Windows: native/, which records a process tree or all but one ----

const helper = () => [path.join(process.resourcesPath || '', 'rwnd-sound.exe'), path.join(__dirname, 'native/target/release/rwnd-sound.exe')].find((f) => fs.existsSync(f));

const windows = {
  async choices(own) {
    const seen = new Map();
    for (const line of (await run(helper(), ['list'])).split(/\r?\n/)) {
      const [pid, file] = line.split('\t');
      if (!file || own.has(Number(pid))) continue;
      const name = path.win32.basename(file).replace(/\.exe$/i, '');
      if (!seen.has(name)) seen.set(name, { id: pid, name });
    }
    return [...seen.values()];
  },
  start(what, own, hear, over) {
    const [kind, id] = what.split(':');
    const args = kind === 'all' ? ['without', String(process.pid)] : [kind === 'app' ? 'only' : 'window', id];
    const child = spawn(helper(), args, { stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
    let rest = Buffer.alloc(0);
    child.stdout.on('data', (bytes) => {
      const all = rest.length ? Buffer.concat([rest, bytes]) : bytes;
      const whole = all.length - (all.length % FRAME);
      if (whole) hear(all.subarray(0, whole));
      rest = all.subarray(whole);
    });
    child.stderr.on('data', (said) => { if (!/^ready/.test(said)) console.error('[sound]', String(said).trim()); });
    child.on('error', over);
    child.on('exit', over);
    return () => child.kill();
  },
};

// ---- Linux: PulseAudio, or PipeWire, which speaks it too. Every program's stream is recorded by itself and mixed here ----

// An AppImage puts its own libraries first, which are not for the system's programs.
function env() {
  const e = { ...process.env, LC_ALL: 'C' };
  if (e.APPDIR && e.LD_LIBRARY_PATH) e.LD_LIBRARY_PATH = e.LD_LIBRARY_PATH.split(':').filter((dir) => dir && !dir.startsWith(e.APPDIR)).join(':');
  if (!e.LD_LIBRARY_PATH) delete e.LD_LIBRARY_PATH;
  return e;
}

async function streams(own) {
  const all = JSON.parse(await run('pactl', ['-f', 'json', 'list', 'sink-inputs'], { env: env() }));
  const self = path.basename(process.execPath);
  return all.map((s) => ({ index: s.index, of: s.properties || {} }))
    .filter(({ of }) => !own.has(Number(of['application.process.id'])) && of['application.process.binary'] !== self)
    .map(({ index, of }) => {
      const id = of['application.process.binary'] || of['application.name'] || of['node.name'] || of['media.name'];
      return { index, id, name: of['application.name'] || id };
    }).filter((s) => s.id);
}

const linux = {
  async choices(own) {
    return [...new Map((await streams(own)).map((s) => [s.id, { id: s.id, name: s.name }])).values()];
  },
  start(what, own, hear, over) {
    const only = what.startsWith('app:') ? what.slice(4) : null;
    const heard = new Map(); // stream index -> { child, chunks, bytes }
    const drop = (index) => { const s = heard.get(index); if (s) { heard.delete(index); s.child.kill(); } };
    const add = (index) => {
      const child = spawn('parec', [`--monitor-stream=${index}`, '--format=float32le', `--rate=${RATE}`, '--channels=2', '--latency-msec=20', '--raw'], { env: env(), stdio: ['ignore', 'pipe', 'ignore'] });
      const s = { child, chunks: [], bytes: 0, playing: false };
      heard.set(index, s);
      child.stdout.on('data', (bytes) => {
        s.chunks.push(bytes);
        s.bytes += bytes.length;
        // Never more than a fifth of a second behind.
        while (s.bytes > RATE * FRAME / 5 && s.chunks.length > 1) s.bytes -= s.chunks.shift().length;
      });
      child.on('error', () => heard.delete(index));
      child.on('exit', () => { if (heard.get(index) === s) heard.delete(index); });
    };
    let ended = false;
    const look = async () => {
      let now;
      try { now = await streams(own()); } catch (why) { console.error('[sound]', why.message); return over(); }
      if (ended) return undefined;
      const wanted = new Set(now.filter((s) => !only || s.id === only).map((s) => s.index));
      for (const index of heard.keys()) if (!wanted.has(index)) drop(index);
      for (const index of wanted) if (!heard.has(index)) add(index);
      return undefined;
    };
    look();
    // Programs start and stop playing meanwhile.
    const events = spawn('pactl', ['subscribe'], { env: env(), stdio: ['ignore', 'pipe', 'ignore'] });
    let soon = null;
    events.stdout.on('data', (said) => {
      if (/'(new|remove)' on sink-input/.test(said) && !soon) soon = setTimeout(() => { soon = null; look(); }, 60);
    });
    events.on('error', over);

    const began = process.hrtime.bigint();
    let given = 0;
    const take = (s, out) => {
      // Two rounds in hand before it starts, so that a late one is not a gap.
      if (!s.playing && s.bytes < out.length * 8) return;
      s.playing = true;
      let at = 0;
      while (at < out.length && s.chunks.length) {
        const chunk = s.chunks[0];
        const n = Math.min(Math.floor(chunk.length / 4), out.length - at);
        for (let i = 0; i < n; i++) out[at + i] += chunk.readFloatLE(i * 4);
        at += n;
        s.bytes -= n * 4;
        if (n * 4 >= chunk.length - 3) s.chunks.shift(); else s.chunks[0] = chunk.subarray(n * 4);
      }
      if (at < out.length) s.playing = false;
    };
    const timer = setInterval(() => {
      const due = Math.floor(Number(process.hrtime.bigint() - began) / 1e9 * RATE) - given;
      if (due < 128) return;
      const frames = Math.min(due, RATE / 10);
      given += due;
      const mix = new Float32Array(frames * 2);
      for (const s of heard.values()) take(s, mix);
      for (let i = 0; i < mix.length; i++) mix[i] = Math.max(-1, Math.min(1, mix[i]));
      hear(Buffer.from(mix.buffer));
    }, 10);
    return () => {
      ended = true;
      clearInterval(timer);
      clearTimeout(soon);
      events.kill();
      for (const index of [...heard.keys()]) drop(index);
    };
  },
};

const system = process.platform === 'win32' ? windows : linux;

module.exports = {
  async choices(own) {
    try { return await system.choices(own); } catch (why) { console.error('[sound]', why.message); return []; }
  },
  async possible() {
    if (process.platform === 'win32') return !!helper();
    try { await run('pactl', ['info'], { env: env() }); await run('parec', ['--version'], { env: env() }); return true; } catch { return false; }
  },
  start(what, own, hear, over) {
    try { return system.start(what, own, hear, over); } catch (why) { console.error('[sound]', why.message); return null; }
  },
};
