/**
 * Kurzer Hinweiston für neue Anrufe, im Browser erzeugt (Web Audio, keine
 * Datei, keine externe Quelle).
 *
 * Browser spielen Ton erst nach einer Bedienung der Seite ab. `unlock()` wird
 * deshalb beim ersten Klick bzw. Tastendruck aufgerufen; bis dahin meldet
 * `ready` false und die Konsole zeigt einen Hinweis.
 */
export class Chime {
  private ctx: AudioContext | undefined;

  public get ready(): boolean {
    return this.ctx?.state === 'running';
  }

  /** Audio freigeben (nur aus einer Bedienung heraus wirksam) */
  public async unlock(): Promise<boolean> {
    try {
      if (!this.ctx) {
        const Ctor =
          window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
        if (!Ctor) return false;
        this.ctx = new Ctor();
      }
      if (this.ctx.state !== 'running') await this.ctx.resume();
      return this.ready;
    } catch {
      return false;
    }
  }

  /** Zweiklang, etwa 0,7 Sekunden */
  public play(): boolean {
    const ctx = this.ctx;
    if (!ctx || ctx.state !== 'running') return false;
    const start = ctx.currentTime + 0.02;
    const notes: Array<[number, number]> = [
      [880, 0],
      [1318.5, 0.18]
    ];
    for (const [freq, at] of notes) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.value = freq;
      const t0 = start + at;
      gain.gain.setValueAtTime(0.0001, t0);
      gain.gain.exponentialRampToValueAtTime(0.25, t0 + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.5);
      osc.connect(gain).connect(ctx.destination);
      osc.start(t0);
      osc.stop(t0 + 0.55);
    }
    return true;
  }
}
