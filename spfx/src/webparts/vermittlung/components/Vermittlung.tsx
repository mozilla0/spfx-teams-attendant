import * as React from 'react';
import styles from './Vermittlung.module.scss';
import type { BotService, ICall, ICallback, IContactGroup, IQueue, IState } from '../services/BotService';
import { RELEASES } from '../changelog.generated';
import { ServerClock } from '../services/ServerClock';
import { Chime } from '../services/Chime';
import Einstellungen from './Einstellungen';
import Fehlergrenze from './Fehlergrenze';
import { getLanguage, type Language, locale, setLanguage, t, tryT } from '../i18n';
import {
  type Availability,
  type DirectoryService,
  type IBusy,
  type IContact,
  type IPresence,
  normalizeNumber
} from '../services/DirectoryService';

export interface IVermittlungProps {
  bot?: BotService;
  directory?: DirectoryService;
  problem?: string;
  /** Schlüssel für die Favoriten im Browser */
  storageKey: string;
  version: string;
  /** angemeldeten Benutzer oben rechts zeigen */
  showMe?: boolean;
  /** Symbol und Titel im Kopf zeigen (in Teams nicht, dort zeigt Teams beides) */
  showBrand?: boolean;
  /** Link öffnen (in Teams über Teams, sonst neues Fenster) */
  openLink?: (url: string) => void;
  /** Farben, Schrift und Ecken als CSS-Variablen (Design aus den Web-Part-Eigenschaften) */
  themeVars?: Record<string, string>;
  /** eigener Titel statt «Vermittlung» (nur wenn Symbol und Titel sichtbar sind) */
  brandTitle?: string;
  /** Logo (Bild auf derselben SharePoint-Umgebung) statt des Symbols */
  logoUrl?: string;
}

const LANGS: Language[] = ['de', 'fr', 'it', 'en'];

function presenceName(a: Availability): string {
  switch (a) {
    case 'Available':
      return t('presenceAvailable');
    case 'Busy':
      return t('presenceBusy');
    case 'DoNotDisturb':
      return t('presenceDoNotDisturb');
    case 'Away':
      return t('presenceAway');
    case 'Offline':
      return t('presenceOffline');
    default:
      return t('presenceUnknown');
  }
}

function activityName(a: string): string | undefined {
  switch (a) {
    case 'InACall':
    case 'InAConferenceCall':
      return t('activityInACall');
    case 'InAMeeting':
      return t('activityInAMeeting');
    case 'Presenting':
      return t('activityPresenting');
    case 'OutOfOffice':
      return t('activityOutOfOffice');
    case 'BeRightBack':
      return t('activityBeRightBack');
    default:
      return undefined;
  }
}

function presenceClass(a?: Availability): string {
  switch (a) {
    case 'Available':
      return styles.dotFree;
    case 'Busy':
    case 'DoNotDisturb':
      return styles.dotBusy;
    case 'Away':
      return styles.dotAway;
    default:
      return styles.dotOff;
  }
}

function presenceText(p?: IPresence): string {
  if (!p) return '…';
  return activityName(p.activity) || presenceName(p.availability);
}

function duration(s: number): string {
  const v = Math.max(0, Math.floor(s));
  const sec = v % 60;
  return `${Math.floor(v / 60)}:${sec < 10 ? '0' : ''}${sec}`;
}

function clock(d: Date): string {
  return d.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
}

/** Nummer lesbar: +41 41 870 12 34 */
function prettyNumber(n: string): string {
  const m = /^\+41(\d{2})(\d{3})(\d{2})(\d{2})$/.exec(n);
  return m ? `+41 ${m[1]} ${m[2]} ${m[3]} ${m[4]}` : n || t('hiddenNumber');
}

/** Bot älter als die Konsole (Haupt- oder Nebenversion)? */
function botOutdated(bot: string | undefined, consoleVersion: string): boolean {
  const parts = (v: string): number[] => v.split('.').slice(0, 2).map((x) => parseInt(x, 10) || 0);
  if (!bot) return true;
  const [bm, bn] = parts(bot);
  const [cm, cn] = parts(consoleVersion);
  return bm < cm || (bm === cm && bn < cn);
}

function initials(name: string): string {
  const parts = name.split(/[\s,]+/).filter(Boolean);
  return ((parts[0]?.[0] || '') + (parts[1]?.[0] || '')).toUpperCase() || '?';
}

const Vermittlung: React.FC<IVermittlungProps> = (props) => {
  const { bot, directory } = props;
  const [state, setState] = React.useState<IState | undefined>();
  const botClock = React.useRef(new ServerClock());
  const [, setTick] = React.useState(0);
  const [error, setError] = React.useState<string | undefined>(props.problem);
  const [notice, setNotice] = React.useState<string | undefined>();
  const [contacts, setContacts] = React.useState<IContact[]>([]);
  const [presence, setPresence] = React.useState<Map<string, IPresence>>(new Map());
  const [search, setSearch] = React.useState('');
  const [chip, setChip] = React.useState<string>('');
  const [favorites, setFavorites] = React.useState<Set<string>>(() => {
    try {
      return new Set<string>(JSON.parse(localStorage.getItem(props.storageKey) || '[]'));
    } catch {
      return new Set<string>();
    }
  });
  const [selectedCall, setSelectedCall] = React.useState<string | undefined>();
  const [selectedContact, setSelectedContact] = React.useState<string | undefined>();
  const [busy, setBusy] = React.useState<IBusy[] | undefined>();
  const [number, setNumber] = React.useState('');
  const [working, setWorking] = React.useState(false);
  const [showVersion, setShowVersion] = React.useState(false);
  const [tab, setTab] = React.useState<'konsole' | 'rueckrufe' | 'einstellungen'>('konsole');
  const [quickQueue, setQuickQueue] = React.useState('');

  // Sprache von Hand (im Browser gespeichert); «auto» = Sprache von Teams bzw. SharePoint
  const langKey = `${props.storageKey}:sprache`;
  const autoLang = React.useRef<Language>(getLanguage());
  const [lang, setLang] = React.useState<string>(() => {
    try {
      const v = localStorage.getItem(langKey) || 'auto';
      if (v !== 'auto') setLanguage(v);
      return v;
    } catch {
      return 'auto';
    }
  });
  const chooseLang = (v: string): void => {
    setLanguage(v === 'auto' ? autoLang.current : v);
    setLang(v);
    try {
      localStorage.setItem(langKey, v);
    } catch {
      // ohne Speicher gilt die Wahl nur bis zum Neuladen
    }
  };
  const [queueFilter, setQueueFilter] = React.useState('');
  const [voicemail, setVoicemail] = React.useState<{ id: string; url: string } | undefined>();

  // Hinweiston bei neuen Anrufen (Einstellung pro Benutzer im Browser)
  const soundKey = `${props.storageKey}:ton`;
  const [soundOn, setSoundOn] = React.useState<boolean>(() => {
    try {
      return localStorage.getItem(soundKey) !== 'aus';
    } catch {
      return true;
    }
  });
  const chime = React.useRef(new Chime());
  const [soundReady, setSoundReady] = React.useState(false);
  React.useEffect(() => {
    // Browser erlauben Ton erst nach einer Bedienung der Seite
    const unlock = (): void => {
      chime.current
        .unlock()
        .then((ok) => {
          if (!ok) return;
          setSoundReady(true);
          document.removeEventListener('pointerdown', unlock);
          document.removeEventListener('keydown', unlock);
        })
        .catch(() => undefined);
    };
    unlock();
    document.addEventListener('pointerdown', unlock);
    document.addEventListener('keydown', unlock);
    return () => {
      document.removeEventListener('pointerdown', unlock);
      document.removeEventListener('keydown', unlock);
    };
  }, []);
  const toggleSound = (): void => {
    const next = !soundOn;
    setSoundOn(next);
    try {
      localStorage.setItem(soundKey, next ? 'an' : 'aus');
    } catch {
      // ohne Speicher gilt die Wahl nur bis zum Neuladen
    }
    if (next) chime.current.play();
  };

  // Neue wartende Anrufe erkennen; beim ersten Laden kein Ton
  const seenCalls = React.useRef<Set<string> | undefined>();
  const lastRing = React.useRef(0);
  const waitingIds = (state?.calls || [])
    .filter((c) => c.phase === 'waiting' && (!queueFilter || c.queue === queueFilter))
    .map((c) => c.id);
  const waitingKey = waitingIds.join(',');
  React.useEffect(() => {
    if (!state) return;
    const ids = waitingKey ? waitingKey.split(',') : [];
    const before = seenCalls.current;
    seenCalls.current = new Set(ids);
    if (!before || !soundOn) return;
    const now = Date.now();
    const fresh = ids.some((id) => !before.has(id));
    // neuer Anruf: sofort; wartet weiterhin jemand: alle 30 Sekunden erinnern
    if (fresh || (ids.length > 0 && now - lastRing.current >= 30000)) {
      if (chime.current.play()) lastRing.current = now;
    }
  }, [state, waitingKey, soundOn]);

  React.useEffect(
    () => () => {
      if (voicemail) URL.revokeObjectURL(voicemail.url);
    },
    [voicemail]
  );

  // Zustand des Bots alle 2 Sekunden
  React.useEffect(() => {
    if (!bot) return undefined;
    let stop = false;
    const load = async (): Promise<void> => {
      try {
        const s = await bot.state();
        if (stop) return;
        botClock.current.sync(s.now, Date.now() / 1000);
        setState(s);
        setError(undefined);
      } catch (e) {
        if (!stop) setError((e as Error).message);
      }
    };
    const kick = (): void => {
      load().catch(() => undefined);
    };
    kick();
    const iv = window.setInterval(kick, 2000);
    // Anzeige genau zum Sekundenwechsel des Bots erneuern, damit keine Sekunde ausfällt
    let t = 0;
    const beat = (): void => {
      setTick((x) => x + 1);
      t = window.setTimeout(beat, botClock.current.untilNextSecond(Date.now() / 1000));
    };
    beat();
    return () => {
      stop = true;
      window.clearInterval(iv);
      window.clearTimeout(t);
    };
  }, [bot]);

  // Verzeichnis einmal laden
  React.useEffect(() => {
    if (!directory) return;
    directory
      .contacts()
      .then(setContacts)
      .catch((e: Error) => setNotice(t('contactsError', e.message)));
  }, [directory]);

  // Ohne Favoriten startet die Liste mit «Alle»
  const activeChip = chip || (favorites.size > 0 ? 'fav' : 'all');
  const searchRef = React.useRef<HTMLInputElement>(null);

  const departments = React.useMemo(() => {
    const count = new Map<string, number>();
    contacts.forEach((c) => c.department && count.set(c.department, (count.get(c.department) || 0) + 1));
    return Array.from(count.entries()).sort((a, b) => b[1] - a[1]).slice(0, 5).map(([d]) => d);
  }, [contacts]);

  // Chips der Kontaktliste: eingestellte Kontaktgruppen, sonst die grössten Abteilungen
  const groupsKey = JSON.stringify(state?.contact_groups || []);
  const groupChips = React.useMemo((): { key: string; label: string; group?: IContactGroup }[] => {
    const configured: IContactGroup[] = JSON.parse(groupsKey);
    if (configured.length > 0) {
      return configured.map((g, i) => ({ key: `g${i}:${g.kind}:${g.value}`, label: g.label, group: g }));
    }
    return departments.map((d) => ({ key: `d:${d}`, label: d, group: { kind: 'department', value: d, label: d } }));
  }, [groupsKey, departments]);
  const chipKey = activeChip === 'fav' || activeChip === 'all' || groupChips.some((g) => g.key === activeChip) ? activeChip : 'all';
  const chipGroup = groupChips.find((g) => g.key === chipKey)?.group;

  // Mitglieder von Gruppen, erst beim Anklicken geladen
  const [members, setMembers] = React.useState<Map<string, Set<string> | 'error'>>(new Map());
  const groupId = chipGroup?.kind === 'group' ? chipGroup.value : '';
  React.useEffect(() => {
    if (!directory || !groupId || members.has(groupId)) return;
    directory
      .groupMembers(groupId)
      .then((ids) => setMembers((m) => new Map(m).set(groupId, ids)))
      .catch(() => setMembers((m) => new Map(m).set(groupId, 'error')));
  }, [directory, groupId, members]);
  const groupState = groupId ? members.get(groupId) : undefined;

  const byNumber = React.useMemo(() => {
    const m = new Map<string, IContact>();
    contacts.forEach((c) => c.phones.forEach((p) => m.set(normalizeNumber(p), c)));
    return m;
  }, [contacts]);

  const shown = React.useMemo(() => {
    const q = search.trim().toLowerCase();
    let list = contacts;
    if (q) {
      const digits = q.replace(/\D/g, '');
      list = list.filter(
        (c) =>
          c.name.toLowerCase().includes(q) ||
          c.department.toLowerCase().includes(q) ||
          c.jobTitle.toLowerCase().includes(q) ||
          (digits.length >= 3 && c.phones.some((p) => p.replace(/\D/g, '').includes(digits)))
      );
    } else if (chipKey === 'fav') {
      list = list.filter((c) => favorites.has(c.id));
    } else if (chipGroup?.kind === 'department') {
      const d = chipGroup.value.toLowerCase();
      list = list.filter((c) => c.department.toLowerCase() === d);
    } else if (chipGroup?.kind === 'group') {
      const ids = groupState instanceof Set ? groupState : new Set<string>();
      list = list.filter((c) => ids.has(c.id));
    }
    return list.slice(0, 150);
  }, [contacts, search, chipKey, chipGroup, groupState, favorites]);

  // Präsenz der angezeigten Kontakte alle 30 Sekunden
  const shownIds = shown.map((c) => c.id).join(',');
  React.useEffect(() => {
    if (!directory || !shownIds) return undefined;
    const ids = shownIds.split(',');
    const load = (): void => {
      directory
        .presence(ids)
        .then((m) =>
          setPresence((old) => {
            const next = new Map(old);
            m.forEach((v, k) => next.set(k, v));
            return next;
          })
        )
        .catch(() => undefined);
    };
    load();
    const iv = window.setInterval(load, 30000);
    return () => window.clearInterval(iv);
  }, [directory, shownIds]);

  const contact = contacts.find((c) => c.id === selectedContact);
  React.useEffect(() => {
    setBusy(undefined);
    if (!directory || !contact) return;
    directory
      .busyToday(contact.mail)
      .then(setBusy)
      .catch(() => setBusy([]));
  }, [directory, contact?.id]);

  const queues = state?.queues || [];
  const multi = queues.length > 1;
  const queueName = (id: string): string =>
    queues.find((x) => x.id === id)?.name || state?.queue_targets?.find((x) => x.id === id)?.name || id;
  // Warteschlange im Blick: gefiltert oder die einzige sichtbare
  const focus: IQueue | undefined = queueFilter
    ? queues.find((x) => x.id === queueFilter)
    : queues.length === 1
      ? queues[0]
      : undefined;

  // Wie viele im Team der Warteschlange frei sind (Mitglieder ihrer Gruppen, Präsenz)
  const focusGroups = (focus?.groups || []).join(',');
  const [team, setTeam] = React.useState<{ key: string; total: number; free: number } | undefined>();
  React.useEffect(() => {
    setTeam(undefined);
    if (!directory || !focusGroups) return undefined;
    let stop = false;
    const load = async (): Promise<void> => {
      const ids = new Set<string>();
      for (const g of focusGroups.split(',')) {
        (await directory.groupMembers(g)).forEach((id) => ids.add(id));
      }
      const list = Array.from(ids).slice(0, 650);
      const pres = list.length ? await directory.presence(list) : new Map<string, IPresence>();
      let free = 0;
      pres.forEach((p) => {
        if (p.availability === 'Available') free++;
      });
      if (!stop) setTeam({ key: focusGroups, total: list.length, free });
    };
    const kick = (): void => {
      load().catch(() => undefined);
    };
    kick();
    const iv = window.setInterval(kick, 60000);
    return () => {
      stop = true;
      window.clearInterval(iv);
    };
  }, [directory, focusGroups]);

  const calls = (state?.calls || []).filter((c) => !queueFilter || c.queue === queueFilter);
  const callbacks = (state?.callbacks || []).filter((c) => !queueFilter || c.queue === queueFilter);
  const call: ICall | undefined = calls.find((c) => c.id === selectedCall) || calls.find((c) => c.phase === 'waiting');
  const now = botClock.current.now(Date.now() / 1000);
  // selbst rechnen: Der Wert des Bots kommt nur alle 2 Sekunden
  const longestWait = (state?.calls || []).reduce((m, c) => (c.phase === 'waiting' ? Math.max(m, now - c.arrived) : m), 0);

  const toggleFavorite = (id: string): void => {
    const next = new Set(favorites);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setFavorites(next);
    try {
      localStorage.setItem(props.storageKey, JSON.stringify(Array.from(next)));
    } catch {
      // Speicher nicht verfügbar
    }
  };

  const run = async (action: () => Promise<void>, ok: string): Promise<void> => {
    setWorking(true);
    setNotice(undefined);
    try {
      await action();
      setNotice(ok);
    } catch (e) {
      setNotice((e as Error).message);
    } finally {
      setWorking(false);
    }
  };

  /** Aktion ausführen, ohne auf das Ergebnis zu warten */
  const act = (action: () => Promise<void>, ok: string): void => {
    run(action, ok).catch(() => undefined);
  };

  const callerName = (c: ICall): string => {
    const known = byNumber.get(normalizeNumber(c.number))?.name;
    // Liefert Teams als Namen nur die Nummer, zählt er nicht als Name
    const name = c.name && /[a-zA-ZÀ-ÿ]/.test(c.name) ? c.name : undefined;
    return name || known || t('unknownCaller');
  };

  const phaseText = (c: ICall): string => {
    switch (c.phase) {
      case 'incoming':
        return t('phaseIncoming');
      case 'menu':
        return t('phaseMenu');
      case 'voicemail':
        return t('phaseVoicemail');
      case 'transferring':
        return t('phaseTransferring', c.transfer_to || '');
      case 'closed':
        return t('phaseClosed');
      default:
        return queueName(c.queue) || t('queue');
    }
  };

  /** Hinweis zum Anruf (vom Bot als Code geliefert) */
  const noteText = (c: ICall): string => {
    const n = c.error;
    if (!n) return '';
    if (n.code === 'unreachable') return n.target ? t('noteUnreachable', n.target) : t('noteUnreachableNoTarget');
    return tryT(`err.${n.code}`, [n.target]) || n.text;
  };

  const waitClass = (s: number, queue: string): string =>
    s >= (queues.find((x) => x.id === queue)?.overflow_seconds || 60) * 0.75
      ? styles.waitLong
      : s >= 20
        ? styles.waitMid
        : styles.waitShort;

  /** «bis 17:30» bzw. «ab Mo 08:00» */
  const changeText = (q: IQueue): string => {
    if (!q.next_change) return q.open ? t('statusAlways') : '';
    const d = new Date(q.next_change * 1000);
    const sameDay = new Date().toDateString() === d.toDateString();
    const at = sameDay ? clock(d) : `${d.toLocaleDateString(locale(), { weekday: 'short' })} ${clock(d)}`;
    return q.open ? t('statusUntil', at) : t('statusFrom', at);
  };

  const knownText = (c: ICall): string =>
    c.known === undefined ? '' : c.known > 0 ? t('knownNumber', c.known) : t('newNumber');

  /** Zeit eines Rückrufs: heute nur Uhrzeit, sonst Datum und Uhrzeit */
  const when = (ts: number): string => {
    const d = new Date(ts * 1000);
    const today = new Date().toDateString() === d.toDateString();
    return today ? clock(d) : `${d.toLocaleDateString(locale(), { day: '2-digit', month: '2-digit' })} ${clock(d)}`;
  };

  const callBack = (cb: ICallback): void => {
    const url = `https://teams.microsoft.com/l/call/0/0?users=4:${encodeURIComponent(cb.number)}`;
    if (props.openLink) props.openLink(url);
    else window.open(url, '_blank', 'noopener');
  };

  const listen = (cb: ICallback): void => {
    if (!bot) return;
    if (voicemail?.id === cb.id) {
      setVoicemail(undefined);
      return;
    }
    bot
      .callbackAudio(cb.id)
      .then((blob) => setVoicemail({ id: cb.id, url: URL.createObjectURL(blob) }))
      .catch((e: Error) => setNotice(e.message));
  };

  const cbName = (cb: ICallback): string => {
    const known = byNumber.get(normalizeNumber(cb.number))?.name;
    const name = cb.name && /[a-zA-ZÀ-ÿ]/.test(cb.name) ? cb.name : undefined;
    return name || known || prettyNumber(cb.number);
  };

  return (
    <div className={styles.app} style={props.themeVars as React.CSSProperties}>
      <header className={styles.header}>
        <div className={styles.brand}>
          {props.showBrand !== false && props.logoUrl && <img className={styles.logoImg} src={props.logoUrl} alt="" />}
          {props.showBrand !== false && !props.logoUrl && (
            <span className={styles.logo} aria-hidden="true">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                <path d="M4 13a8 8 0 0 1 16 0" />
                <rect x="3" y="13" width="4" height="6" rx="1.5" />
                <rect x="17" y="13" width="4" height="6" rx="1.5" />
              </svg>
            </span>
          )}
          <h1 className={props.showBrand !== false ? styles.title : styles.srOnly}>{props.brandTitle || t('title')}</h1>
          {state && (
            <div className={styles.tabs} role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={tab === 'konsole'}
                className={tab === 'konsole' ? styles.tabOn : styles.tab}
                onClick={() => setTab('konsole')}
              >
                {t('tabConsole')}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={tab === 'rueckrufe'}
                className={tab === 'rueckrufe' ? styles.tabOn : styles.tab}
                onClick={() => setTab('rueckrufe')}
              >
                {t('callbacks')}
                {callbacks.length > 0 && <span className={styles.tabCount}>{callbacks.length}</span>}
              </button>
              {state.me.admin && (
                <button
                  type="button"
                  role="tab"
                  aria-selected={tab === 'einstellungen'}
                  className={tab === 'einstellungen' ? styles.tabOn : styles.tab}
                  onClick={() => setTab('einstellungen')}
                >
                  {t('tabSettings')}
                </button>
              )}
            </div>
          )}
          {queues.length <= 3 && queues.map((qq) => (
            <span key={qq.id} className={qq.open ? styles.badgeOpen : styles.badgeClosed}>
              {qq.name} · {qq.open ? t('open') : t('closed')}
            </span>
          ))}
        </div>
        {state && (
          <div className={styles.kpis}>
            <div>
              {t('kpiWaiting')} <strong className={styles.gold}>{state.waiting}</strong>
            </div>
            <div>
              {t('kpiLongest')} <strong>{duration(longestWait)}</strong>
            </div>
            <div>
              {t('kpiAnswered')} <strong>{(focus && multi && focus.stats ? focus.stats : state.stats).answered ?? 0}</strong>
            </div>
            <button
              type="button"
              className={soundOn ? styles.soundOn : styles.soundOff}
              aria-pressed={soundOn}
              title={soundOn ? (soundReady ? t('soundOnTitle') : t('soundBlocked')) : t('soundOffTitle')}
              onClick={toggleSound}
            >
              <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
                <path
                  fill="currentColor"
                  d={
                    soundOn
                      ? 'M12 22a2.5 2.5 0 0 0 2.45-2h-4.9A2.5 2.5 0 0 0 12 22Zm7-6V11a7 7 0 0 0-5.5-6.84V3.5a1.5 1.5 0 0 0-3 0v.66A7 7 0 0 0 5 11v5l-2 2v1h18v-1l-2-2Z'
                      : 'M12 22a2.5 2.5 0 0 0 2.45-2h-4.9A2.5 2.5 0 0 0 12 22Zm7-6V11a7 7 0 0 0-5.5-6.84V3.5a1.5 1.5 0 0 0-3 0v.66a6.9 6.9 0 0 0-2.36 1L19 16.04V16ZM3.7 2.3 2.3 3.7 5.4 6.8A6.9 6.9 0 0 0 5 11v5l-2 2v1h14.2l3.1 3.1 1.4-1.4L3.7 2.3Z'
                  }
                />
              </svg>
              <span>{soundOn ? (soundReady ? t('soundOn') : t('soundClick')) : t('soundOff')}</span>
            </button>
            <select
              className={styles.langSelect}
              aria-label={t('languageSwitch')}
              value={lang}
              onChange={(e) => chooseLang(e.target.value)}
            >
              <option value="auto">{t('languageAuto')}</option>
              {LANGS.map((l) => (
                <option key={l} value={l}>
                  {l.toUpperCase()}
                </option>
              ))}
            </select>
            {props.showMe && (
              <div className={styles.me} title={state.me.upn}>
                {initials(state.me.name)}
              </div>
            )}
          </div>
        )}
      </header>

      {error && (
        <div className={styles.error} role="alert">
          {error}
        </div>
      )}

      {state && botOutdated(state.version, props.version) && (
        <div className={styles.error} role="alert">
          {t('botOutdated', state.version || '?', props.version)}
        </div>
      )}

      {tab === 'einstellungen' && bot && state?.me.admin && (
        <Fehlergrenze>
          <Einstellungen bot={bot} contacts={contacts} directory={directory} onSaved={() => undefined} />
        </Fehlergrenze>
      )}

      {tab === 'konsole' && focus && (
        <div className={styles.status} aria-label={t('statusTitle', focus.name)}>
          <div>
            <strong className={focus.open ? styles.statusOpen : styles.statusClosed}>
              {focus.open ? t('statusOpen') : t('statusClosed')}
            </strong>
            <span>{changeText(focus) || focus.name}</span>
          </div>
          {focus.number && (
            <div>
              <strong>{focus.number}</strong>
              <span>{t('statusNumber')}</span>
            </div>
          )}
          <div>
            <strong>{focus.overflow_seconds ? t('statusOverflow', focus.overflow_seconds) : t('off')}</strong>
            <span>{focus.overflow_seconds ? t('statusOverflowTo', focus.overflow_label || '') : t('overflow')}</span>
          </div>
          {team && team.key === focusGroups && (
            <div>
              <strong>{t('statusFree', team.free)}</strong>
              <span>{t('statusTeam', team.total)}</span>
            </div>
          )}
        </div>
      )}

      {tab === 'rueckrufe' && (
        <main className={styles.callbacksPage}>
          {multi && (
            <div className={styles.chips}>
              {[['', t('allQueues')], ...queues.map((qq) => [qq.id, qq.name])].map(([id, label]) => (
                <button
                  key={id || 'alle'}
                  type="button"
                  className={queueFilter === id ? styles.chipOn : styles.chip}
                  aria-pressed={queueFilter === id}
                  onClick={() => setQueueFilter(id)}
                >
                  {label}
                </button>
              ))}
            </div>
          )}
          <div className={styles.card}>
            <div className={styles.cardHead}>
              <h2>{t('callbacks')}</h2>
              {callbacks.length > 0 && <span className={styles.gold}>{callbacks.length}</span>}
            </div>
            {callbacks.length === 0 && <p className={styles.empty}>{t('noCallbacks')}</p>}
            <div className={styles.callbacks}>
              {callbacks.slice(0, 100).map((cb) => (
                <div key={cb.id} className={styles.callback}>
                  <div className={styles.callbackText}>
                    <strong>{cbName(cb)}</strong>
                    <span className={styles.sub}>
                      {[
                        when(cb.time),
                        multi ? queueName(cb.queue) : '',
                        cb.kind === 'voicemail'
                          ? t('cbVoicemail', duration(cb.seconds || 0))
                          : cb.forwarded
                            ? t('cbForwarded', duration(cb.waited), cb.forwarded)
                            : t('cbAbandoned', duration(cb.waited))
                      ]
                        .filter(Boolean)
                        .join(' · ')}
                    </span>
                    {voicemail?.id === cb.id && <audio className={styles.player} src={voicemail.url} controls autoPlay />}
                  </div>
                  <div className={styles.row}>
                    {cb.kind === 'voicemail' && (
                      <button type="button" className={styles.secondary} onClick={() => listen(cb)}>
                        {voicemail?.id === cb.id ? t('close') : t('cbListen')}
                      </button>
                    )}
                    {cb.number && (
                      <button type="button" className={styles.secondary} onClick={() => callBack(cb)}>
                        {t('cbCall')}
                      </button>
                    )}
                    {bot && (
                      <button
                        type="button"
                        className={styles.link}
                        onClick={() => act(() => bot.callbackDone(cb.id), t('cbDoneNotice'))}
                      >
                        {t('cbDone')}
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
            {notice && (
              <p className={styles.notice} role="status">
                {notice}
              </p>
            )}
          </div>
        </main>
      )}

      <main className={styles.grid} hidden={tab !== 'konsole'}>
        <section className={styles.panel} aria-label={t('queue')}>
          <div className={styles.panelHead}>
            <h2>{t('queue')}</h2>
            <span className={styles.eyebrow}>{queueFilter ? queueName(queueFilter) : multi ? t('allQueues') : queues[0]?.name || ''}</span>
          </div>
          {multi && (
            <div className={styles.chips}>
              {[['', t('allQueues')], ...queues.map((qq) => [qq.id, `${qq.name} (${qq.waiting})`])].map(([id, label]) => (
                <button
                  key={id || 'alle'}
                  type="button"
                  className={queueFilter === id ? styles.chipOn : styles.chip}
                  aria-pressed={queueFilter === id}
                  onClick={() => setQueueFilter(id)}
                >
                  {label}
                </button>
              ))}
            </div>
          )}
          {calls.length === 0 && <p className={styles.empty}>{t('noCalls')}</p>}
          {calls.map((c) => {
            const waited = now - c.arrived;
            return (
              <div key={c.id} className={c.id === call?.id ? styles.callActive : styles.call}>
                <button type="button" className={styles.callMain} onClick={() => setSelectedCall(c.id)}>
                  <span className={styles.callTop}>
                    <span className={styles.callName}>{callerName(c)}</span>
                    <span className={waitClass(waited, c.queue)}>{duration(waited)}</span>
                  </span>
                  <span className={styles.callNumber}>
                    {prettyNumber(c.number)}
                    {c.number && !c.number.startsWith('+41') ? ` · ${t('abroad')}` : ''}
                    {c.language && (multi || (queues.find((x) => x.id === c.queue)?.languages.length || 0) > 1)
                      ? ` · ${c.language.toUpperCase()}`
                      : ''}
                    {c.known ? ` · ${t('knownShort', c.known)}` : ''}
                  </span>
                  <span className={styles.callPhase}>{phaseText(c)}</span>
                </button>
                {c.phase === 'waiting' && bot && (
                  <button
                    type="button"
                    className={styles.primarySmall}
                    disabled={working}
                    onClick={() => act(() => bot.pickup(c.id), t('pickedUp'))}
                  >
                    {t('pickUp')}
                  </button>
                )}
                {c.error && <span className={styles.callError}>{noteText(c)}</span>}
              </div>
            );
          })}
          <div className={styles.spacer} />
          {state && (
            <dl className={styles.rules}>
              {queues
                .filter((qq) => !queueFilter || qq.id === queueFilter)
                .map((qq) => (
                  <React.Fragment key={qq.id}>
                    <dt>{multi ? `${t('overflow')} · ${qq.name}` : t('overflow')}</dt>
                    <dd>{qq.overflow_seconds ? t('overflowRule', qq.overflow_seconds, qq.overflow_label || '') : t('off')}</dd>
                  </React.Fragment>
                ))}
            </dl>
          )}
        </section>

        <section className={styles.center} aria-label={t('selectedCall')}>
          <div className={styles.card}>
            <div className={styles.cardHead}>
              <span className={styles.eyebrow}>{t('selectedCall')}</span>
              {call && <span className={styles.sub}>{phaseText(call)}</span>}
            </div>
            {!call && <p className={styles.empty}>{t('noSelectedCall')}</p>}
            {call && (
              <>
                <div className={styles.caller}>
                  <span className={styles.avatarLarge} aria-hidden="true">
                    {initials(callerName(call))}
                  </span>
                  <div className={styles.callerText}>
                    <div className={styles.callerName}>{callerName(call)}</div>
                    <div className={styles.sub}>{prettyNumber(call.number)}</div>
                    <div className={styles.sub}>
                      {[multi ? queueName(call.queue) : '', knownText(call)].filter(Boolean).join(' · ')}
                    </div>
                  </div>
                  <div className={styles.timer}>
                    <div className={styles.timerValue}>{duration(now - call.arrived)}</div>
                    <div className={styles.sub}>{t('waitingTime')}</div>
                  </div>
                </div>
                {bot && call.phase === 'waiting' && (
                  <div className={styles.actions}>
                    <button
                      type="button"
                      className={styles.primary}
                      disabled={working}
                      onClick={() => act(() => bot.pickup(call.id), t('pickedUp'))}
                    >
                      {t('pickUp')}
                    </button>
                    <button
                      type="button"
                      className={styles.secondary}
                      disabled={working}
                      title={contact ? '' : t('chooseContactHint')}
                      onClick={() => {
                        if (contact) {
                          act(() => bot.transfer(call.id, contact.id, contact.name), t('transferred', contact.name));
                        } else {
                          setChip('all');
                          searchRef.current?.focus();
                          setNotice(t('chooseContactNotice'));
                        }
                      }}
                    >
                      {contact ? t('transferTo', contact.name) : t('transferToContact')}
                    </button>
                    <button
                      type="button"
                      className={styles.secondary}
                      disabled={working}
                      onClick={() => act(() => bot.voicemail(call.id), t('sentToVoicemail'))}
                    >
                      {t('toVoicemail')}
                    </button>
                    <span className={styles.flex} />
                    <button
                      type="button"
                      className={styles.danger}
                      disabled={working}
                      onClick={() => act(() => bot.hangup(call.id), t('hungUp'))}
                    >
                      {t('hangUp')}
                    </button>
                  </div>
                )}
                {bot && call.phase === 'waiting' && (
                  <div className={styles.quick}>
                    <span className={styles.quickLabel}>{t('quickTitle')}</span>
                    {(queues.find((x) => x.id === call.queue)?.quick || []).map((qt, i) => (
                      <button
                        key={`${qt.target}-${i}`}
                        type="button"
                        className={styles.secondary}
                        disabled={working}
                        onClick={() => act(() => bot.transfer(call.id, qt.target, qt.label), t('transferred', qt.label))}
                      >
                        {qt.label}
                      </button>
                    ))}
                    {(state?.queue_targets || []).filter((x) => x.id !== call.queue).length > 0 && (
                      <span className={styles.row}>
                        <select
                          aria-label={t('toQueue')}
                          value={quickQueue}
                          onChange={(e) => setQuickQueue(e.target.value)}
                        >
                          <option value="">{t('toQueueChoose')}</option>
                          {(state?.queue_targets || [])
                            .filter((x) => x.id !== call.queue)
                            .map((x) => (
                              <option key={x.id} value={x.id}>
                                {x.name}
                              </option>
                            ))}
                        </select>
                        <button
                          type="button"
                          className={styles.secondary}
                          disabled={working || !quickQueue}
                          onClick={() => {
                            const name = queueName(quickQueue);
                            act(() => bot.transfer(call.id, `queue:${quickQueue}`, name), t('movedToQueue', name));
                            setQuickQueue('');
                          }}
                        >
                          {t('toQueue')}
                        </button>
                      </span>
                    )}
                  </div>
                )}
                {bot && call.phase === 'waiting' && (
                  <form
                    className={styles.numberForm}
                    onSubmit={(e) => {
                      e.preventDefault();
                      const n = number.trim();
                      if (n) act(() => bot.transfer(call.id, n, n), t('transferred', n));
                    }}
                  >
                    <label htmlFor="vermittlung-nummer">{t('transferToNumber')}</label>
                    <input
                      id="vermittlung-nummer"
                      value={number}
                      placeholder="+41 …"
                      inputMode="tel"
                      onChange={(e) => setNumber(e.target.value)}
                    />
                    <button type="submit" className={styles.secondary} disabled={working || !number.trim()}>
                      {t('transfer')}
                    </button>
                  </form>
                )}
              </>
            )}
            {notice && (
              <p className={styles.notice} role="status">
                {notice}
              </p>
            )}
          </div>

          <div className={styles.cardMuted}>
            <h2>{t('howTitle')}</h2>
            <p>{t('howText')}</p>
          </div>

          {state && (
            <div className={styles.cardMuted}>
              <h2>{focus && multi ? `${t('today')} · ${focus.name}` : t('today')}</h2>
              <div className={styles.stats}>
                <div>
                  <strong>{(focus && multi && focus.stats ? focus.stats : state.stats).answered ?? 0}</strong>
                  <span>{t('statAnswered')}</span>
                </div>
                <div>
                  <strong>{(focus && multi && focus.stats ? focus.stats : state.stats).transferred ?? 0}</strong>
                  <span>{t('statTransferred')}</span>
                </div>
                <div>
                  <strong>{(focus && multi && focus.stats ? focus.stats : state.stats).overflow ?? 0}</strong>
                  <span>{t('statOverflow')}</span>
                </div>
                <div>
                  <strong>{(focus && multi && focus.stats ? focus.stats : state.stats).abandoned ?? 0}</strong>
                  <span>{t('statAbandoned')}</span>
                </div>
                <div>
                  <strong>{(focus && multi && focus.stats ? focus.stats : state.stats).closed ?? 0}</strong>
                  <span>{t('statClosed')}</span>
                </div>
                <div>
                  <strong>{(focus && multi && focus.stats ? focus.stats : state.stats).voicemail ?? 0}</strong>
                  <span>{t('statVoicemail')}</span>
                </div>
              </div>
            </div>
          )}
        </section>

        <section className={styles.panel} aria-label={t('contacts')}>
          <h2>{t('contacts')}</h2>
          <label className={styles.search}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
              <circle cx="11" cy="11" r="7" />
              <path d="m20 20-4-4" />
            </svg>
            <span className={styles.srOnly}>{t('searchContacts')}</span>
            <input ref={searchRef} value={search} placeholder={t('searchPlaceholder')} onChange={(e) => setSearch(e.target.value)} />
          </label>
          <div className={styles.chips}>
            {[['fav', t('favorites')], ['all', t('all')], ...groupChips.map((g) => [g.key, g.label])].map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={chipKey === key ? styles.chipOn : styles.chip}
                aria-pressed={chipKey === key}
                onClick={() => setChip(key)}
              >
                {label}
              </button>
            ))}
          </div>
          <div className={styles.contacts}>
            {shown.length === 0 && (
              <p className={styles.empty}>
                {search
                  ? t('noResults')
                  : chipKey === 'fav'
                    ? t('noFavorites')
                    : groupId && groupState === undefined
                      ? t('groupLoading')
                      : groupState === 'error'
                        ? t('groupLoadFailed')
                        : t('noResults')}
              </p>
            )}
            {shown.map((c) => {
              const p = presence.get(c.id);
              return (
                <div key={c.id} className={c.id === selectedContact ? styles.contactActive : styles.contact}>
                  <button type="button" className={styles.contactMain} onClick={() => setSelectedContact(c.id)}>
                    <span className={styles.avatar} aria-hidden="true">
                      {initials(c.name)}
                      <span className={presenceClass(p?.availability)} />
                    </span>
                    <span className={styles.contactText}>
                      <span className={styles.contactName}>{c.name}</span>
                      <span className={styles.contactRole}>
                        {[c.jobTitle || c.department, presenceText(p)].filter(Boolean).join(' · ')}
                      </span>
                    </span>
                  </button>
                  <button
                    type="button"
                    className={favorites.has(c.id) ? styles.starOn : styles.star}
                    aria-label={favorites.has(c.id) ? t('favoriteRemove', c.name) : t('favoriteAdd', c.name)}
                    aria-pressed={favorites.has(c.id)}
                    onClick={() => toggleFavorite(c.id)}
                  >
                    <svg width="15" height="15" viewBox="0 0 24 24" stroke="currentColor" strokeWidth="2" aria-hidden="true">
                      <path d="m12 3 2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z" />
                    </svg>
                  </button>
                  {bot && call?.phase === 'waiting' && (
                    <button
                      type="button"
                      className={styles.round}
                      aria-label={t('transferCallTo', c.name)}
                      disabled={working}
                      onClick={() => act(() => bot.transfer(call.id, c.id, c.name), t('transferred', c.name))}
                    >
                      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
                        <path d="M5 12h14M13 6l6 6-6 6" />
                      </svg>
                    </button>
                  )}
                </div>
              );
            })}
          </div>
          {contact && (
            <div className={styles.calendar}>
              <div className={styles.calendarHead}>
                <strong>{t('calendarToday', contact.name)}</strong>
                <span className={styles.eyebrow}>{t('calendar')}</span>
              </div>
              <div className={styles.timeline} aria-hidden="true">
                {(busy || []).map((b, i) => {
                  const from = Math.max(0, (b.start.getHours() * 60 + b.start.getMinutes() - 7 * 60) / (12 * 60));
                  const to = Math.min(1, (b.end.getHours() * 60 + b.end.getMinutes() - 7 * 60) / (12 * 60));
                  if (to <= 0 || from >= 1) return null;
                  return (
                    <span
                      key={i}
                      className={b.status === 'oof' ? styles.slotOof : b.status === 'tentative' ? styles.slotTentative : styles.slotBusy}
                      style={{ left: `${from * 100}%`, width: `${Math.max(0.5, (to - from) * 100)}%` }}
                    />
                  );
                })}
                <span
                  className={styles.nowLine}
                  style={{ left: `${Math.min(100, Math.max(0, ((new Date().getHours() * 60 + new Date().getMinutes() - 420) / 720) * 100))}%` }}
                />
              </div>
              <div className={styles.timelineScale}>
                <span>07:00</span>
                <span>13:00</span>
                <span>19:00</span>
              </div>
              <div className={styles.sub}>
                {busy === undefined
                  ? t('calendarLoading')
                  : busy.length === 0
                    ? t('calendarEmpty')
                    : busy.map((b) => `${clock(b.start)}–${clock(b.end)}`).join(', ')}
              </div>
              {contact.phones.length > 0 && <div className={styles.sub}>{contact.phones.join(' · ')}</div>}
            </div>
          )}
        </section>
      </main>
      <footer className={styles.footer}>
        <button type="button" className={styles.versionLink} onClick={() => setShowVersion(true)}>
          {t('version', props.version)}
        </button>
      </footer>

      {showVersion && (
        <div className={styles.overlay} role="dialog" aria-modal="true" aria-labelledby="vermittlung-version-titel">
          <div className={styles.versionPanel}>
            <div className={styles.versionHead}>
              <div>
                <span className={styles.eyebrow}>{t('versionTitle')}</span>
                <h2 id="vermittlung-version-titel">
                  {t('title')} {props.version}
                </h2>
                <div className={styles.sub}>
                  {t('versionConsole', props.version)}
                  {state ? ` · ${t('versionBot', state.version)}` : ''}
                </div>
                {getLanguage() !== 'de' && <div className={styles.sub}>{t('versionNote')}</div>}
              </div>
              <button type="button" className={styles.secondary} onClick={() => setShowVersion(false)}>
                {t('close')}
              </button>
            </div>
            <div className={styles.releases}>
              {RELEASES.map((r) => (
                <section key={r.version} className={styles.release}>
                  <h3>
                    {r.version} <span className={styles.sub}>{r.date.split('-').reverse().join('.')}</span>
                  </h3>
                  {r.sections.map((s) => (
                    <div key={s.title}>
                      <div className={styles.eyebrow}>{s.title}</div>
                      <ul>
                        {s.items.map((it, i) => (
                          <li key={i}>{it.replace(/`/g, '')}</li>
                        ))}
                      </ul>
                    </div>
                  ))}
                </section>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

export default Vermittlung;
