import { setMuted, setVolume, type DeviceReading } from "./api";

class Store<T> {
  private readonly listeners = new Set<() => void>();

  constructor(private snapshot: T) {}

  readonly subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  readonly current = () => this.snapshot;

  protected publish(snapshot: T) {
    this.snapshot = snapshot;
    for (const listener of this.listeners) listener();
  }
}

interface Target<T> {
  outputId: number;
  value: T;
}

interface Edit<T> {
  draft: Target<T> | null;
  failure: string | null;
}

/** Keep just the latest edit while the native result of the current one is in flight. */
class AudioWrites<T> extends Store<Edit<T>> {
  private next: Target<T> | null = null;
  private running = false;

  constructor(
    private readonly write: (outputId: number, value: T) => Promise<DeviceReading>,
    private readonly observe: (reading: DeviceReading) => void,
  ) {
    super({ draft: null, failure: null });
  }

  reset() {
    this.next = null;
    this.publish({ draft: null, failure: null });
  }

  clearFailure() {
    const snapshot = this.current();
    if (snapshot.failure !== null) this.publish({ ...snapshot, failure: null });
  }

  change(outputId: number, value: T) {
    this.next = { outputId, value };
    this.publish({ draft: this.next, failure: null });
    if (!this.running) void this.drain();
  }

  private async drain() {
    this.running = true;
    while (this.next) {
      const target = this.next;
      this.next = null;
      try {
        // A native reply carries the same revision as an event. A slow event
        // cannot roll it back, and an unrelated event cannot complete this edit.
        // Once the queue drains, the panel shows what the output applied.
        this.observe(await this.write(target.outputId, target.value));
      } catch (error) {
        if (this.current().draft === target) this.publish({ draft: null, failure: String(error) });
      }
    }
    this.running = false;
    if (this.current().draft) this.reset();
  }
}

/** One store per bar for native readings and edits that outlive the Device panel. */
export class DeviceReadings extends Store<DeviceReading | null> {
  constructor() {
    super(null);
  }

  readonly observe = (reading: DeviceReading) => {
    const current = this.current();
    if (current && reading.revision <= current.revision) return;
    if (current?.audio?.outputId !== reading.audio?.outputId) {
      this.volume.reset();
      this.mute.reset();
    }
    this.publish(reading);
  };

  readonly volume = new AudioWrites(setVolume, this.observe);
  readonly mute = new AudioWrites(setMuted, this.observe);

  changeVolume(outputId: number, percent: number) {
    const audio = this.current()?.audio;
    if (audio?.outputId !== outputId || !audio.volumeSettable) return;
    this.mute.clearFailure();
    this.volume.change(outputId, percent);
  }

  toggleMute(outputId: number) {
    const audio = this.current()?.audio;
    if (audio?.outputId !== outputId || !audio.muteSettable) return;
    this.volume.clearFailure();
    this.mute.change(outputId, !(this.mute.current().draft?.value ?? audio.muted));
  }
}
