/** The sound of an alert. */

/** Two short knocks on the glass. `level`: from 0 to 1, and not 0. */
export function knock(audio: BaseAudioContext, level: number, to: AudioNode = audio.destination) {
  for (const delay of [0, 0.25]) {
    const at = audio.currentTime + delay;
    const tone = audio.createOscillator();
    const volume = audio.createGain();
    tone.frequency.setValueAtTime(220, at);
    tone.frequency.exponentialRampToValueAtTime(90, at + 0.15);
    volume.gain.setValueAtTime(level, at);
    volume.gain.exponentialRampToValueAtTime(0.001, at + 0.15);
    tone.connect(volume).connect(to);
    tone.start(at);
    tone.stop(at + 0.15);
  }
}

/** Knocks for a button. A click while it still sounds starts it over instead of adding to it. */
export function sample(make: () => AudioContext = () => new AudioContext()) {
  let audio: AudioContext | undefined;
  let output: GainNode | undefined;
  return async (level: number) => {
    // Inside the click, or the browser keeps it silent.
    audio ??= make();
    await audio.resume();
    output?.disconnect();
    output = undefined;
    if (!level) return;
    output = audio.createGain();
    output.connect(audio.destination);
    knock(audio, level, output);
  };
}
