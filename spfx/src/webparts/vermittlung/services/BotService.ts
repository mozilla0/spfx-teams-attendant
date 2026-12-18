import { AadHttpClient, type HttpClientResponse } from '@microsoft/sp-http';

/** Phase eines Anrufs im Bot */
export type Phase = 'incoming' | 'waiting' | 'transferring' | 'closed';

export interface ICall {
  id: string;
  number: string;
  name?: string;
  arrived: number;
  phase: Phase;
  transfer_to?: string;
  error?: string;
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
  me: { oid: string; name: string; upn: string };
  version: string;
}

/**
 * Zugriff auf die Schnittstelle des Bots, im Namen des angemeldeten Benutzers
 * (Zugriffstoken für den Scope «access» der App-Registrierung).
 */
export class BotService {
  constructor(private readonly client: AadHttpClient, private readonly baseUrl: string) {}

  private async check(res: HttpClientResponse): Promise<void> {
    if (res.ok) return;
    let msg = `Fehler ${res.status}`;
    try {
      const body = await res.json();
      if (body && typeof body.error === 'string') msg = body.error;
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
}
