import type { MSGraphClientV3 } from '@microsoft/sp-http';

export interface IContact {
  id: string;
  name: string;
  jobTitle: string;
  department: string;
  mail: string;
  phones: string[];
}

/** Präsenz aus Teams, vereinfacht */
export type Availability = 'Available' | 'Busy' | 'DoNotDisturb' | 'Away' | 'Offline' | 'Unknown';

export interface IPresence {
  availability: Availability;
  activity: string;
}

export interface IBusy {
  start: Date;
  end: Date;
  status: string;
}

/** Gruppe aus der Suche in den Einstellungen */
export interface IGroupHit {
  id: string;
  name: string;
  mail: string;
}

interface IGraphUser {
  id: string;
  displayName?: string;
  jobTitle?: string;
  department?: string;
  mail?: string;
  userPrincipalName?: string;
  businessPhones?: string[];
  mobilePhone?: string;
  accountEnabled?: boolean;
  userType?: string;
  assignedPlans?: { service?: string; capabilityStatus?: string }[];
}

/**
 * Hat das Konto eine aktive Teams-Lizenz? Freigegebene Postfächer und Bookings-Kalender sind
 * in Entra ID auch Benutzer, können aber keine Anrufe annehmen.
 */
export function hasTeams(u: Pick<IGraphUser, 'assignedPlans'>): boolean {
  return (u.assignedPlans || []).some(
    (p) => p.service === 'TeamspaceAPI' && (p.capabilityStatus === 'Enabled' || p.capabilityStatus === 'Warning')
  );
}

/** Nummer vergleichbar machen: nur Ziffern, CH-Inland auf +41 */
export function normalizeNumber(n: string): string {
  let d = n.replace(/[^\d+]/g, '');
  if (d.startsWith('00')) d = '+' + d.slice(2);
  else if (d.startsWith('0')) d = '+41' + d.slice(1);
  return d;
}

/** Verzeichnis, Präsenz und Kalender über Microsoft Graph (delegiert) */
export class DirectoryService {
  constructor(private readonly graph: MSGraphClientV3) {}

  public async contacts(): Promise<IContact[]> {
    const result: IContact[] = [];
    let url: string | undefined =
      '/users?$select=id,displayName,jobTitle,department,mail,userPrincipalName,businessPhones,mobilePhone,accountEnabled,userType,assignedPlans&$top=999';
    let pages = 0;
    while (url && pages < 20) {
      const res: { value: IGraphUser[]; '@odata.nextLink'?: string } = await this.graph.api(url).get();
      for (const u of res.value) {
        if (u.accountEnabled === false || u.userType === 'Guest' || !u.mail || !hasTeams(u)) continue;
        const phones = [...(u.businessPhones || []), ...(u.mobilePhone ? [u.mobilePhone] : [])];
        result.push({
          id: u.id,
          name: u.displayName || u.userPrincipalName || u.mail,
          jobTitle: u.jobTitle || '',
          department: u.department || '',
          mail: u.mail,
          phones
        });
      }
      url = res['@odata.nextLink'];
      pages++;
    }
    return result.sort((a, b) => a.name.localeCompare(b.name, 'de-CH'));
  }

  /** Gruppen nach Namen suchen (Microsoft 365-Gruppen, Teams, Sicherheitsgruppen) */
  public async searchGroups(query: string): Promise<IGroupHit[]> {
    const q = query.replace(/["\\]/g, '').trim();
    if (q.length < 2) return [];
    const res: { value: { id: string; displayName?: string; mail?: string }[] } = await this.graph
      .api('/groups')
      .header('ConsistencyLevel', 'eventual')
      .query({ $search: `"displayName:${q}"`, $select: 'id,displayName,mail', $top: '15', $count: 'true' })
      .get();
    return res.value.map((g) => ({ id: g.id, name: g.displayName || g.id, mail: g.mail || '' }));
  }

  /** Anzeigename einer Gruppe (für die Einstellungen) */
  public async groupName(groupId: string): Promise<string> {
    const g: { displayName?: string } = await this.graph
      .api(`/groups/${encodeURIComponent(groupId)}`)
      .select('displayName')
      .get();
    return g.displayName || groupId;
  }

  /** Objekt-IDs aller Benutzer einer Gruppe, auch aus verschachtelten Gruppen */
  public async groupMembers(groupId: string): Promise<Set<string>> {
    const ids = new Set<string>();
    let url: string | undefined = `/groups/${encodeURIComponent(groupId)}/transitiveMembers/microsoft.graph.user?$select=id&$top=999&$count=true`;
    let pages = 0;
    while (url && pages < 20) {
      const res: { value: { id: string }[]; '@odata.nextLink'?: string } = await this.graph
        .api(url)
        .header('ConsistencyLevel', 'eventual')
        .get();
      res.value.forEach((u) => ids.add(u.id));
      url = res['@odata.nextLink'];
      pages++;
    }
    return ids;
  }

  public async presence(ids: string[]): Promise<Map<string, IPresence>> {
    const map = new Map<string, IPresence>();
    for (let i = 0; i < ids.length; i += 600) {
      const res: { value: { id: string; availability: Availability; activity: string }[] } = await this.graph
        .api('/communications/getPresencesByUserId')
        .post({ ids: ids.slice(i, i + 600) });
      for (const p of res.value) map.set(p.id, { availability: p.availability, activity: p.activity });
    }
    return map;
  }

  /** Belegte Zeiten von heute (Frei/Gebucht-Angaben, ohne Inhalte) */
  public async busyToday(mail: string): Promise<IBusy[]> {
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    const end = new Date(start);
    end.setDate(end.getDate() + 1);
    const res: {
      value: { scheduleItems?: { status: string; start: { dateTime: string }; end: { dateTime: string } }[] }[];
    } = await this.graph.api('/me/calendar/getSchedule').post({
      schedules: [mail],
      startTime: { dateTime: start.toISOString(), timeZone: 'UTC' },
      endTime: { dateTime: end.toISOString(), timeZone: 'UTC' },
      availabilityViewInterval: 15
    });
    const items = res.value[0]?.scheduleItems || [];
    return items
      .filter((i) => i.status !== 'free')
      .map((i) => ({
        status: i.status,
        start: new Date(i.start.dateTime + 'Z'),
        end: new Date(i.end.dateTime + 'Z')
      }));
  }
}
