import { AadHttpClient, type HttpClientResponse } from '@microsoft/sp-http';
import { t, tryT } from '../i18n';

/** Phase eines Anrufs im Bot */
export type Phase = 'incoming' | 'menu' | 'waiting' | 'transferring' | 'closed' | 'voicemail';

export interface ICall {
  id: string;
  number: string;
  name?: string;
  arrived: number;
  /** Anrufe derselben Nummer in den letzten 30 Tagen (vor diesem) */
  known?: number;
  phase: Phase;
  /** Kennung der Warteschlange */
  queue: string;
  /** Sprache des Anrufers (de, fr, it, en) */
  language: string;
  transfer_to?: string;
  error?: ICallNote;
}

/** Hinweis zu einem Anruf, Code wird in der Konsole übersetzt */
export interface ICallNote {
  code: string;
  target: string;
  /** deutsche Meldung als Rückfall */
  text: string;
}

export interface IStats {
  day: string;
  answered: number;
  transferred: number;
  overflow: number;
  abandoned: number;
  closed: number;
  voicemail: number;
}

/** Warteschlange im Zustand für die Konsole */
export interface IQueue {
  id: string;
  name: string;
  open: boolean;
  languages: string[];
  voicemail: boolean;
  waiting: number;
  overflow_seconds?: number;
  overflow_label?: string;
  /** nächster Wechsel offen/geschlossen (Unix-Sekunden) */
  next_change?: number;
  /** Nummer zur Anzeige */
  number?: string;
  /** Entra-Gruppen, die die Warteschlange bedienen */
  groups?: string[];
  /** Schnellziele beim Weiterleiten */
  quick?: ITargetSetting[];
  /** Tageszahlen dieser Warteschlange */
  stats?: IStats;
}

/** Warteschlange als Ziel zum Weiterleiten */
export interface IQueueTarget {
  id: string;
  name: string;
}

/** Eintrag der Rückrufliste */
export interface ICallback {
  id: string;
  time: number;
  number: string;
  name?: string;
  queue: string;
  kind: 'abandoned' | 'voicemail';
  waited: number;
  /** an dieses Ziel übergeben (Voicemail eines Teams-Benutzers) */
  forwarded?: string;
  seconds?: number;
}

/** Chip der Kontaktliste: Abteilung oder Entra-Gruppe */
export interface IContactGroup {
  kind: 'department' | 'group';
  /** Abteilung bzw. Objekt-ID der Gruppe */
  value: string;
  label: string;
}

export interface IState {
  queues: IQueue[];
  /** alle Warteschlangen (Kennung, Name) als Ziel */
  queue_targets?: IQueueTarget[];
  /** sieht alle Warteschlangen */
  all_queues?: boolean;
  now: number;
  calls: ICall[];
  waiting: number;
  longest_wait: number;
  stats: IStats;
  callbacks: ICallback[];
  /** leer: die grössten Abteilungen automatisch */
  contact_groups?: IContactGroup[];
  me: { oid: string; name: string; upn: string; admin: boolean };
  version: string;
}

export interface ITargetSetting {
  target: string;
  label: string;
}

export interface IHoliday {
  date: string;
  name: string;
}

export interface IQueueSettings {
  id: string;
  name: string;
  /** Objekt-ID des Ressourcenkontos; leer = alle übrigen Anrufe */
  entry: string;
  /** erste = Vorgabe; mehrere = Sprachmenü */
  languages: string[];
  always_open: boolean;
  /** Mo bis So, je Liste von [von, bis] */
  week: string[][][];
  holidays: IHoliday[];
  overflow_seconds: number;
  overflow?: ITargetSetting;
  closed?: ITargetSetting;
  voicemail: boolean;
  /** Nummer zur Anzeige */
  number?: string;
  /** Entra-Gruppen (Objekt-IDs); leer = alle Vermittler */
  groups?: string[];
  /** Schnellziele (Benutzer, Nummer oder queue:<kennung>) */
  quick?: ITargetSetting[];
}

export interface ISettings {
  queues: IQueueSettings[];
  hold_music: string;
  contact_groups?: IContactGroup[];
  /** Entra-Gruppen, die alle Warteschlangen sehen */
  supervisor_groups?: string[];
}

/** Ressourcenkonto, das schon angerufen wurde */
export interface ISeenEntry {
  id: string;
  name: string;
  last: number;
}

export interface IPromptInfo {
  key: string;
  /** de, fr, it, en; leer bei der Wartemusik */
  lang: string;
  custom: boolean;
  seconds?: number;
}

export interface IAdminSettings {
  settings: ISettings;
  prompts: IPromptInfo[];
  timezone: string;
  entries: ISeenEntry[];
}

/**
 * Zugriff auf die Schnittstelle des Bots, im Namen des angemeldeten Benutzers
 * (Zugriffstoken für den Scope «access» der App-Registrierung).
 */
export class BotService {
  constructor(private readonly client: AadHttpClient, private readonly baseUrl: string) {}

  private async check(res: HttpClientResponse): Promise<void> {
    if (res.ok) return;
    let msg = t('errHttp', res.status);
    try {
      const body = await res.json();
      if (body && typeof body.error === 'string') msg = body.error;
      if (body && typeof body.code === 'string') {
        const args: string[] = Array.isArray(body.args) ? body.args.map(String) : [];
        msg = tryT(`err.${body.code}`, args) || msg;
      }
    } catch {
      // Antwort ohne JSON
    }
    throw new Error(msg);
  }

  public async state(): Promise<IState> {
    const res = await this.client.get(`${this.baseUrl}/api/state`, AadHttpClient.configurations.v1);
    await this.check(res);
    return res.json();
  }

  private async post(path: string, body?: unknown): Promise<void> {
    const res = await this.client.post(`${this.baseUrl}${path}`, AadHttpClient.configurations.v1, {
      headers: { 'Content-Type': 'application/json' },
      body: body === undefined ? '{}' : JSON.stringify(body)
    });
    await this.check(res);
  }

  public pickup(id: string): Promise<void> {
    return this.post(`/api/calls/${encodeURIComponent(id)}/pickup`);
  }

  public transfer(id: string, target: string, label: string): Promise<void> {
    return this.post(`/api/calls/${encodeURIComponent(id)}/transfer`, { target, label });
  }

  public hangup(id: string): Promise<void> {
    return this.post(`/api/calls/${encodeURIComponent(id)}/hangup`);
  }

  /** Wartenden Anrufer in die Combox schicken */
  public voicemail(id: string): Promise<void> {
    return this.post(`/api/calls/${encodeURIComponent(id)}/voicemail`);
  }

  // ---------- Rückrufliste ----------

  public callbackDone(id: string): Promise<void> {
    return this.post(`/api/callbacks/${encodeURIComponent(id)}/done`);
  }

  /** Nachricht aus der Combox als Audio-Daten */
  public async callbackAudio(id: string): Promise<Blob> {
    const res = await this.client.get(
      `${this.baseUrl}/api/callbacks/${encodeURIComponent(id)}/audio`,
      AadHttpClient.configurations.v1
    );
    await this.check(res);
    return new Blob([await res.arrayBuffer()], { type: 'audio/wav' });
  }

  // ---------- Einstellungen (Rolle Vermittlung.Admin) ----------

  public async settings(): Promise<IAdminSettings> {
    const res = await this.client.get(`${this.baseUrl}/api/admin/settings`, AadHttpClient.configurations.v1);
    await this.check(res);
    return res.json();
  }

  public saveSettings(s: ISettings): Promise<void> {
    return this.post('/api/admin/settings', s);
  }

  private promptUrl(key: string, lang: string): string {
    return `${this.baseUrl}/api/admin/prompts/${encodeURIComponent(key)}?lang=${encodeURIComponent(lang)}`;
  }

  /** Ansage als Audio-Daten zum Anhören */
  public async promptAudio(key: string, lang: string): Promise<Blob> {
    const res = await this.client.get(this.promptUrl(key, lang), AadHttpClient.configurations.v1);
    await this.check(res);
    return new Blob([await res.arrayBuffer()], { type: 'audio/wav' });
  }

  public async uploadPrompt(key: string, lang: string, file: File): Promise<IPromptInfo[]> {
    const res = await this.client.post(
      this.promptUrl(key, lang),
      AadHttpClient.configurations.v1,
      { headers: { 'Content-Type': 'application/octet-stream' }, body: file }
    );
    await this.check(res);
    return res.json();
  }

  public async deletePrompt(key: string, lang: string): Promise<IPromptInfo[]> {
    const res = await this.client.fetch(
      this.promptUrl(key, lang),
      AadHttpClient.configurations.v1,
      { method: 'DELETE' }
    );
    await this.check(res);
    return res.json();
  }
}
