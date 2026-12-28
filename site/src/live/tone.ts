// The gravitational-wave demo's sound: a plain tone at the wave's own pitch,
// as loud as the wave is strong. Browsers let a page sound only after a click,
// so the tone is started from its switch.

export interface Tone {
  /** Glides to `hz` at `level` (0 silent, 1 full). */
  set(hz: number, level: number): void;
  stop(): void;
}

/** Full level's gain: a steady tone tires soon, so it stays quiet. */
const PEAK_GAIN = 0.12;
/** The glide's time constant, in seconds: no clicks between frames. */
const GLIDE = 0.03;

/** A silent running tone, or undefined where the browser has no Web Audio. */
export function startTone(): Tone | undefined {
  if (typeof AudioContext === 'undefined') return undefined;
  const audio = new AudioContext();
  const oscillator = audio.createOscillator();
  const gain = audio.createGain();
  gain.gain.value = 0;
  oscillator.connect(gain).connect(audio.destination);
  oscillator.start();
  return {
    set(hz, level) {
      oscillator.frequency.setTargetAtTime(hz, audio.currentTime, GLIDE);
      gain.gain.setTargetAtTime(PEAK_GAIN * Math.min(Math.max(level, 0), 1), audio.currentTime, GLIDE);
    },
    stop() {
      oscillator.stop();
      void audio.close();
    },
  };
}
