import { AadHttpClient, type HttpClientResponse } from '@microsoft/sp-http';
import { t, tryT } from '../i18n';

/** Phase eines Anrufs im Bot */
export type Phase = 'incoming' | 'waiting' | 'transferring' | 'closed';

export interface ICall {
  id: string;
  number: string;
  name?: string;
  arrived: number;
  phase: Phase;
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
}

export interface IState {
  queue_name: string;
  open: boolean;
  now: number;
  calls: ICall[];
  waiting: number;
  longest_wait: number;
  overflow_seconds?: number;
  stats: IStats;
  me: { oid: string; name: string; upn: string; admin: boolean };
  overflow_label?: string;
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

export interface ISettings {
  queue_name: string;
  always_open: boolean;
  /** Mo bis So, je Liste von [von, bis] */
  week: string[][][];
  holidays: IHoliday[];
  overflow_seconds: number;
  overflow?: ITargetSetting;
  closed?: ITargetSetting;
  hold_music: string;
  /** Sprache der Ansagen: de, fr, it, en */
  language: string;
}

export interface IPromptInfo {
  key: string;
  custom: boolean;
  seconds?: number;
}

export interface IAdminSettings {
  settings: ISettings;
  prompts: IPromptInfo[];
  timezone: string;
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

  // ---------- Einstellungen (Rolle Vermittlung.Admin) ----------

  public async settings(): Promise<IAdminSettings> {
    const res = await this.client.get(`${this.baseUrl}/api/admin/settings`, AadHttpClient.configurations.v1);
    await this.check(res);
    return res.json();
  }

  public saveSettings(s: ISettings): Promise<void> {
    return this.post('/api/admin/settings', s);
  }

  /** Ansage als Audio-Daten zum Anhören */
  public async promptAudio(key: string): Promise<Blob> {
    const res = await this.client.get(
      `${this.baseUrl}/api/admin/prompts/${encodeURIComponent(key)}`,
      AadHttpClient.configurations.v1
    );
    await this.check(res);
    return new Blob([await res.arrayBuffer()], { type: 'audio/wav' });
  }

  public async uploadPrompt(key: string, file: File): Promise<IPromptInfo[]> {
    const res = await this.client.post(
      `${this.baseUrl}/api/admin/prompts/${encodeURIComponent(key)}`,
      AadHttpClient.configurations.v1,
      { headers: { 'Content-Type': 'application/octet-stream' }, body: file }
    );
    await this.check(res);
    return res.json();
  }

  public async deletePrompt(key: string): Promise<IPromptInfo[]> {
    const res = await this.client.fetch(
      `${this.baseUrl}/api/admin/prompts/${encodeURIComponent(key)}`,
      AadHttpClient.configurations.v1,
      { method: 'DELETE' }
    );
    await this.check(res);
    return res.json();
  }
}
