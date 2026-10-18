// A subtle, synthesised needle sound for the simulator (WebAudio, no audio files): each needle
// drop is a short filtered noise "tick" over a soft low thump. The tick rate follows the
// playback but is capped so fast playback becomes a steady purr instead of noise.

export const MAX_TICKS_PER_SECOND = 24;

export function soundSupported(): boolean {
  const w = globalThis as unknown as { AudioContext?: unknown; webkitAudioContext?: unknown };
  return typeof w.AudioContext === 'function' || typeof w.webkitAudioContext === 'function';
}

export class NeedleSound {
  private ctx: AudioContext | null = null;
  private noise: AudioBuffer | null = null;
  private master: GainNode | null = null;
  private carry = 0;
  private volume = 0.4;

  setVolume(v: number): void {
    this.volume = Math.max(0, Math.min(1, v));
    if (this.master) this.master.gain.value = this.volume * 0.5;
  }

  private ensure(): AudioContext | null {
    if (this.ctx) return this.ctx;
    if (!soundSupported()) return null;
    const W = globalThis as unknown as { AudioContext?: typeof AudioContext; webkitAudioContext?: typeof AudioContext };
    const Ctor = W.AudioContext ?? W.webkitAudioContext;
    if (!Ctor) return null;
    try {
      this.ctx = new Ctor();
    } catch {
      return null;
    }
    const ctx = this.ctx;
    this.master = ctx.createGain();
    this.master.gain.value = this.volume * 0.5;
    this.master.connect(ctx.destination);
    // 40 ms of noise, reused for every tick
    const len = Math.floor(ctx.sampleRate * 0.04);
    this.noise = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = this.noise.getChannelData(0);
    for (let i = 0; i < len; i++) data[i] = (Math.random() * 2 - 1) * (1 - i / len);
    return ctx;
  }

  /** Needle drops during the last `dt` seconds of playback (`stitches` may be huge at Max). */
  play(stitches: number, dt: number): void {
    if (stitches <= 0 || dt <= 0) return;
    const ctx = this.ensure();
    if (!ctx || !this.master || !this.noise) return;
    if (ctx.state === 'suspended') void ctx.resume().catch(() => undefined);
    const rate = Math.min(MAX_TICKS_PER_SECOND, stitches / dt);
    this.carry += rate * dt;
    const n = Math.floor(this.carry);
    this.carry -= n;
    const now = ctx.currentTime;
    for (let i = 0; i < n; i++) this.tick(now + (i * dt) / Math.max(1, n));
  }

  private tick(at: number): void {
    const ctx = this.ctx!;
    // click
    const src = ctx.createBufferSource();
    src.buffer = this.noise;
    const hp = ctx.createBiquadFilter();
    hp.type = 'highpass';
    hp.frequency.value = 2200;
    const g = ctx.createGain();
    g.gain.setValueAtTime(0.0001, at);
    g.gain.exponentialRampToValueAtTime(0.6, at + 0.002);
    g.gain.exponentialRampToValueAtTime(0.0001, at + 0.03);
    src.connect(hp).connect(g).connect(this.master!);
    src.start(at);
    src.stop(at + 0.04);
    // thump
    const osc = ctx.createOscillator();
    osc.type = 'sine';
    osc.frequency.setValueAtTime(140, at);
    osc.frequency.exponentialRampToValueAtTime(70, at + 0.05);
    const og = ctx.createGain();
    og.gain.setValueAtTime(0.0001, at);
    og.gain.exponentialRampToValueAtTime(0.35, at + 0.004);
    og.gain.exponentialRampToValueAtTime(0.0001, at + 0.06);
    osc.connect(og).connect(this.master!);
    osc.start(at);
    osc.stop(at + 0.07);
  }

  dispose(): void {
    void this.ctx?.close().catch(() => undefined);
    this.ctx = null;
    this.master = null;
    this.noise = null;
  }
}
