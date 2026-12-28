/**
 * Uhr des Bots im Browser. Der Bot meldet ganze Sekunden, dazu kommt die Laufzeit der
 * Anfrage: Jede einzelne Messung liegt bis über eine Sekunde daneben, und zwar immer in
 * dieselbe Richtung. Massgebend ist darum die kleinste gemessene Abweichung. Würde jede
 * Messung gelten, spränge die Wartezeit bei jeder Abfrage vor und zurück.
 */
export class ServerClock {
  private offset: number | undefined;

  /** Messung übernehmen: Zeit des Bots und Zeit des Browsers, beide in Sekunden */
  public sync(server: number, local: number): void {
    const sample = local - server;
    // grosser Sprung nach oben: Die Uhr des Computers wurde verstellt
    if (this.offset === undefined || sample < this.offset || sample - this.offset > 60) this.offset = sample;
  }

  /** Aktuelle Zeit des Bots in Sekunden */
  public now(local: number): number {
    return local - (this.offset || 0);
  }

  /** Millisekunden bis zur nächsten vollen Sekunde */
  public untilNextSecond(local: number): number {
    const n = this.now(local);
    return Math.ceil((1 - (n - Math.floor(n))) * 1000) + 5;
  }
}
