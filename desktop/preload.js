// Gives a screen share the sound that main.js records (see sound.js) in place of the engine's own.
const { contextBridge, ipcRenderer } = require('electron');

let hear = null;
ipcRenderer.on('sound', (_event, bytes) => { if (hear) hear(bytes); });

contextBridge.executeInMainWorld({
  func: (bridge) => {
    const devices = window.MediaDevices && window.MediaDevices.prototype;
    if (!devices || !devices.getDisplayMedia) return;
    const ask = devices.getDisplayMedia;
    const player = `registerProcessor('rwnd-sound', class extends AudioWorkletProcessor {
      constructor() { super(); this.q = []; this.at = 0; this.n = 0; this.on = false; this.port.onmessage = (e) => { this.q.push(e.data); this.n += e.data.length / 2; while (this.n > 14400 && this.q.length > 1) { this.n -= (this.q[0].length - this.at) / 2; this.q.shift(); this.at = 0; } }; }
      process(_, [out]) { if (!this.on && this.n < 1920) return true; this.on = true;
        for (let i = 0; i < out[0].length; i++) { const c = this.q[0]; if (!c) { this.on = false; break; } out[0][i] = c[this.at]; if (out[1]) out[1][i] = c[this.at + 1]; this.at += 2; this.n--; if (this.at >= c.length) { this.q.shift(); this.at = 0; } }
        return true; } });`;
    let ctx = null;
    const track = async () => {
      if (!ctx) {
        ctx = new AudioContext({ sampleRate: 48000 });
        const url = URL.createObjectURL(new Blob([player], { type: 'text/javascript' }));
        await ctx.audioWorklet.addModule(url);
        URL.revokeObjectURL(url);
      }
      await ctx.resume();
      const node = new AudioWorkletNode(ctx, 'rwnd-sound', { numberOfInputs: 0, outputChannelCount: [2] });
      const out = ctx.createMediaStreamDestination();
      node.connect(out);
      bridge.hear((bytes) => { const pcm = new Float32Array(bytes); node.port.postMessage(pcm, [pcm.buffer]); });
      return { track: out.stream.getAudioTracks()[0], end: () => node.disconnect() };
    };
    devices.getDisplayMedia = async function (wanted = {}) {
      // Its sound is asked for in the picker, and is ours to give.
      const stream = await ask.call(this, { ...wanted, audio: false });
      if (!wanted.audio || !(await bridge.start())) return stream;
      try {
        const sound = await track();
        stream.addTrack(sound.track);
        const watch = setInterval(() => {
          if (stream.getVideoTracks().some((t) => t.readyState === 'live')) return;
          clearInterval(watch);
          bridge.stop();
          sound.track.stop();
          sound.end();
        }, 500);
      } catch (why) {
        console.warn('[rwnd] the shared sound', why);
        bridge.stop();
      }
      return stream;
    };
  },
  args: [{
    start: () => ipcRenderer.invoke('sound:start'),
    stop: () => { hear = null; ipcRenderer.send('sound:stop'); },
    // An ArrayBuffer of its own, which is what crosses over.
    hear: (f) => { hear = (bytes) => f(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength)); },
  }],
});
