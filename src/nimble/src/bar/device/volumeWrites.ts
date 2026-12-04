import { setVolume, type DeviceReading } from "./api";

interface Target {
  outputId: number;
  percent: number;
}

interface VolumeEdit {
  draft: Target | null;
  failure: string | null;
}

/** Serialises slider writes through their native observations. It lives with
 * the webview, not the panel, so closing the panel still commits the last drag. */
export class VolumeWrites {
  private snapshot: VolumeEdit = { draft: null, failure: null };
  private readonly listeners = new Set<() => void>();
  private reading: DeviceReading | null = null;
  private next: Target | null = null;
  private running = false;
  private acknowledge: ((reading: DeviceReading) => void) | null = null;

  readonly subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  readonly current = () => this.snapshot;

  observe(reading: DeviceReading) {
    if (this.reading && reading.revision <= this.reading.revision) return;
    const previous = this.reading?.audio?.outputId;
    this.reading = reading;
    if (previous !== reading.audio?.outputId) {
      this.next = null;
      this.publish(null, null);
    }
    this.acknowledge?.(reading);
  }

  readonly change = async (outputId: number, percent: number) => {
    this.next = { outputId, percent };
    this.publish(this.next, null);
    if (this.running) return;
    this.running = true;
    try {
      while (this.next) {
        const target = this.next;
        this.next = null;
        if (this.reading?.audio?.outputId !== target.outputId) continue;
        try {
          await this.send(target);
        } catch (error) {
          if (!this.next && this.reading?.audio?.outputId === target.outputId) {
            this.publish(null, String(error));
            return;
          }
        }
      }
      this.publish(null, null);
    } finally {
      this.running = false;
    }
  };

  private async send({ outputId, percent }: Target) {
    let finish!: () => void;
    const observed = new Promise<void>((resolve) => { finish = resolve; });
    this.acknowledge = (reading) => {
      if (reading.audio?.outputId !== outputId || reading.audio.volume === percent) finish();
    };
    let fallback: ReturnType<typeof setTimeout> | undefined;
    try {
      // Register first: the device change can arrive before the IPC response.
      await setVolume(outputId, percent);
      // Quantised devices or a closed panel without a Volume widget may not
      // deliver an exact observation. This bounds the wait without polling.
      fallback = setTimeout(finish, 2000);
      await observed;
    } finally {
      clearTimeout(fallback);
      this.acknowledge = null;
    }
  }

  private publish(draft: Target | null, failure: string | null) {
    this.snapshot = { draft, failure };
    for (const listener of this.listeners) listener();
  }
}
