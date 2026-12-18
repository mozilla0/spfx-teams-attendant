import * as React from 'react';
import styles from './Vermittlung.module.scss';
import type { BotService, IAdminSettings, IPromptInfo, ISettings, ITargetSetting } from '../services/BotService';
import type { IContact } from '../services/DirectoryService';

export interface IEinstellungenProps {
  bot: BotService;
  contacts: IContact[];
  /** nach dem Speichern (Konsole neu laden) */
  onSaved: () => void;
}

const DAYS = ['Montag', 'Dienstag', 'Mittwoch', 'Donnerstag', 'Freitag', 'Samstag', 'Sonntag'];

const NONE = '';
const NUMBER = '__nummer';

interface ITargetProps {
  id: string;
  label: string;
  emptyText: string;
  value?: ITargetSetting;
  contacts: IContact[];
  onChange: (v: ITargetSetting | undefined) => void;
}

/** Ziel wählen: nichts, ein Kontakt aus dem Verzeichnis oder eine Nummer */
const TargetPicker: React.FC<ITargetProps> = (p) => {
  const t = p.value?.target || '';
  const isNumber = t.startsWith('+') || t.startsWith('00');
  const known = p.contacts.some((c) => c.id === t);
  const [numberMode, setNumberMode] = React.useState(isNumber);
  const selected = numberMode ? NUMBER : t ? t : NONE;
  return (
    <div className={styles.field}>
      <label htmlFor={p.id}>{p.label}</label>
      <div className={styles.row}>
        <select
          id={p.id}
          value={selected}
          onChange={(e) => {
            const v = e.target.value;
            if (v === NUMBER) {
              setNumberMode(true);
              p.onChange({ target: '', label: '' });
            } else if (v === NONE) {
              setNumberMode(false);
              p.onChange(undefined);
            } else {
              setNumberMode(false);
              const c = p.contacts.find((x) => x.id === v);
              p.onChange({ target: v, label: c?.name || '' });
            }
          }}
        >
          <option value={NONE}>{p.emptyText}</option>
          <option value={NUMBER}>Telefonnummer …</option>
          {!known && t && !isNumber && <option value={t}>{p.value?.label || t}</option>}
          {p.contacts.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
              {c.department ? ` – ${c.department}` : ''}
            </option>
          ))}
        </select>
        {numberMode && (
          <input
            aria-label={`${p.label}: Nummer`}
            value={t}
            placeholder="+41 …"
            inputMode="tel"
            onChange={(e) => p.onChange({ target: e.target.value, label: e.target.value })}
          />
        )}
      </div>
    </div>
  );
};

const Einstellungen: React.FC<IEinstellungenProps> = ({ bot, contacts, onSaved }) => {
  const [data, setData] = React.useState<IAdminSettings | undefined>();
  const [s, setS] = React.useState<ISettings | undefined>();
  const [prompts, setPrompts] = React.useState<IPromptInfo[]>([]);
  const [message, setMessage] = React.useState<{ ok: boolean; text: string } | undefined>();
  const [busy, setBusy] = React.useState(false);
  const [playing, setPlaying] = React.useState<{ key: string; url: string } | undefined>();

  React.useEffect(() => {
    bot
      .settings()
      .then((d) => {
        setData(d);
        setS(d.settings);
        setPrompts(d.prompts);
      })
      .catch((e: Error) => setMessage({ ok: false, text: e.message }));
  }, [bot]);

  React.useEffect(
    () => () => {
      if (playing) URL.revokeObjectURL(playing.url);
    },
    [playing]
  );

  if (!s || !data) {
    return (
      <div className={styles.settings}>
        <p className={message ? styles.callError : styles.empty}>{message ? message.text : 'Einstellungen werden geladen …'}</p>
      </div>
    );
  }

  const update = (patch: Partial<ISettings>): void => setS({ ...s, ...patch });

  const setSlot = (day: number, idx: number, part: 0 | 1, value: string): void => {
    const week = s.week.map((d) => d.map((r) => [...r]));
    week[day][idx][part] = value;
    update({ week });
  };
  const toggleDay = (day: number, open: boolean): void => {
    const week = s.week.map((d) => d.map((r) => [...r]));
    week[day] = open ? [['08:00', '12:00']] : [];
    update({ week });
  };
  const addSlot = (day: number): void => {
    const week = s.week.map((d) => d.map((r) => [...r]));
    week[day].push(['13:30', '17:00']);
    update({ week });
  };
  const removeSlot = (day: number, idx: number): void => {
    const week = s.week.map((d) => d.map((r) => [...r]));
    week[day].splice(idx, 1);
    update({ week });
  };
  const copyMonday = (): void => {
    const week = s.week.map((d, i) => (i > 0 && i < 5 ? s.week[0].map((r) => [...r]) : d.map((r) => [...r])));
    update({ week });
  };

  const save = async (): Promise<void> => {
    setBusy(true);
    setMessage(undefined);
    try {
      await bot.saveSettings(s);
      setMessage({ ok: true, text: 'Gespeichert. Die Einstellungen gelten ab sofort.' });
      onSaved();
    } catch (e) {
      setMessage({ ok: false, text: (e as Error).message });
    } finally {
      setBusy(false);
    }
  };

  const run = (fn: () => Promise<void>): void => {
    fn().catch((e: Error) => setMessage({ ok: false, text: e.message }));
  };

  const play = (key: string): void =>
    run(async () => {
      const blob = await bot.promptAudio(key);
      setPlaying({ key, url: URL.createObjectURL(blob) });
    });

  const upload = (key: string, file?: File): void => {
    if (!file) return;
    setBusy(true);
    setMessage(undefined);
    bot
      .uploadPrompt(key, file)
      .then((p) => {
        setPrompts(p);
        setMessage({ ok: true, text: `«${file.name}» übernommen und umgewandelt.` });
        setBusy(false);
      })
      .catch((e: Error) => {
        setMessage({ ok: false, text: e.message });
        setBusy(false);
      });
  };

  const reset = (key: string): void => {
    setBusy(true);
    bot
      .deletePrompt(key)
      .then((p) => {
        setPrompts(p);
        setMessage({ ok: true, text: 'Eigene Datei entfernt, die eingebaute gilt wieder.' });
        if (key === 'wartemusik' && s.hold_music === 'eigene') update({ hold_music: 'klavier' });
        setBusy(false);
      })
      .catch((e: Error) => {
        setMessage({ ok: false, text: e.message });
        setBusy(false);
      });
  };

  const customHold = prompts.some((p) => p.key === 'wartemusik' && p.custom);

  return (
    <div className={styles.settings}>
      <section className={styles.card}>
        <h2>Warteschlange</h2>
        <div className={styles.field}>
          <label htmlFor="v-name">Name in der Konsole</label>
          <input id="v-name" value={s.queue_name} maxLength={40} onChange={(e) => update({ queue_name: e.target.value })} />
        </div>
        <div className={styles.row}>
          <div className={styles.field}>
            <label htmlFor="v-overflow">Überlauf nach (Sekunden)</label>
            <input
              id="v-overflow"
              type="number"
              min={15}
              max={3600}
              value={s.overflow_seconds}
              onChange={(e) => update({ overflow_seconds: Number(e.target.value) })}
            />
          </div>
          <TargetPicker
            id="v-overflow-target"
            label="Überlauf an"
            emptyText="Kein Überlauf"
            value={s.overflow}
            contacts={contacts}
            onChange={(v) => update({ overflow: v })}
          />
        </div>
      </section>

      <section className={styles.card}>
        <div className={styles.cardHead}>
          <h2>Öffnungszeiten</h2>
          <span className={styles.sub}>Zeitzone {data.timezone}</span>
        </div>
        <label className={styles.check}>
          <input type="checkbox" checked={s.always_open} onChange={(e) => update({ always_open: e.target.checked })} />
          Immer geöffnet
        </label>
        {!s.always_open && (
          <>
            <div className={styles.week}>
              {DAYS.map((name, d) => (
                <div key={name} className={styles.day}>
                  <label className={styles.check}>
                    <input type="checkbox" checked={s.week[d].length > 0} onChange={(e) => toggleDay(d, e.target.checked)} />
                    {name}
                  </label>
                  <div className={styles.slots}>
                    {s.week[d].length === 0 && <span className={styles.sub}>geschlossen</span>}
                    {s.week[d].map((slot, i) => (
                      <span key={i} className={styles.slot}>
                        <input
                          type="time"
                          aria-label={`${name} Zeitfenster ${i + 1} von`}
                          value={slot[0]}
                          onChange={(e) => setSlot(d, i, 0, e.target.value)}
                        />
                        –
                        <input
                          type="time"
                          aria-label={`${name} Zeitfenster ${i + 1} bis`}
                          value={slot[1]}
                          onChange={(e) => setSlot(d, i, 1, e.target.value)}
                        />
                        <button type="button" className={styles.link} onClick={() => removeSlot(d, i)}>
                          entfernen
                        </button>
                      </span>
                    ))}
                    {s.week[d].length > 0 && s.week[d].length < 4 && (
                      <button type="button" className={styles.link} onClick={() => addSlot(d)}>
                        + Zeitfenster
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
            <button type="button" className={styles.link} onClick={copyMonday}>
              Montag auf Dienstag bis Freitag übertragen
            </button>
          </>
        )}

        <h3 className={styles.subhead}>Feiertage und Betriebsferien</h3>
        {s.holidays.length === 0 && <p className={styles.empty}>Keine Feiertage eingetragen.</p>}
        {s.holidays.map((h, i) => (
          <div key={i} className={styles.row}>
            <input
              type="date"
              aria-label="Datum"
              value={h.date}
              onChange={(e) => update({ holidays: s.holidays.map((x, j) => (j === i ? { ...x, date: e.target.value } : x)) })}
            />
            <input
              aria-label="Bezeichnung"
              placeholder="Bezeichnung, z. B. Weihnachten"
              value={h.name}
              maxLength={60}
              onChange={(e) => update({ holidays: s.holidays.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)) })}
            />
            <button type="button" className={styles.link} onClick={() => update({ holidays: s.holidays.filter((_, j) => j !== i) })}>
              entfernen
            </button>
          </div>
        ))}
        <button
          type="button"
          className={styles.link}
          onClick={() => update({ holidays: [...s.holidays, { date: new Date().toISOString().slice(0, 10), name: '' }] })}
        >
          + Feiertag
        </button>

        <TargetPicker
          id="v-closed-target"
          label="Ausserhalb der Öffnungszeiten: nach der Ansage weiterleiten an"
          emptyText="Nicht weiterleiten (auflegen)"
          value={s.closed}
          contacts={contacts}
          onChange={(v) => update({ closed: v })}
        />
      </section>

      <section className={styles.card}>
        <h2>Ansagen und Wartemusik</h2>
        <div className={styles.field}>
          <label htmlFor="v-hold">Wartemusik</label>
          <select id="v-hold" value={s.hold_music} onChange={(e) => update({ hold_music: e.target.value })}>
            <option value="klavier">Melodie 1 (Klavier)</option>
            <option value="arpeggio">Melodie 2 (Arpeggio)</option>
            <option value="eigene" disabled={!customHold}>
              Eigene Datei{customHold ? '' : ' (zuerst hochladen)'}
            </option>
          </select>
        </div>
        <div className={styles.prompts}>
          {prompts.map((p) => (
            <div key={p.key} className={styles.prompt}>
              <div className={styles.promptText}>
                <strong>{p.label}</strong>
                <span className={styles.sub}>
                  {p.custom ? 'Eigene Datei' : p.key === 'wartemusik' ? 'Noch keine eigene Datei' : 'Eingebaute Ansage'}
                  {p.seconds ? ` · ${Math.round(p.seconds)} s` : ''}
                </span>
                {playing?.key === p.key && <audio className={styles.player} src={playing.url} controls autoPlay />}
              </div>
              <div className={styles.row}>
                {(p.custom || p.key !== 'wartemusik') && (
                  <button type="button" className={styles.secondary} onClick={() => play(p.key)}>
                    Anhören
                  </button>
                )}
                <label className={styles.upload}>
                  Hochladen
                  <input
                    type="file"
                    accept="audio/*,.wav,.mp3,.m4a,.ogg,.flac"
                    disabled={busy}
                    onChange={(e) => {
                      upload(p.key, e.target.files?.[0]);
                      e.target.value = '';
                    }}
                  />
                </label>
                {p.custom && (
                  <button type="button" className={styles.link} disabled={busy} onClick={() => reset(p.key)}>
                    Eingebaute verwenden
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
        <p className={styles.sub}>WAV, MP3, M4A, OGG oder FLAC bis 25 MB. Ansagen höchstens 30 Sekunden, Wartemusik höchstens 3 Minuten.</p>
      </section>

      <div className={styles.saveBar}>
        {message && (
          <span className={message.ok ? styles.notice : styles.callError} role="status">
            {message.text}
          </span>
        )}
        <span className={styles.flex} />
        <button type="button" className={styles.primary} disabled={busy} onClick={() => run(save)}>
          Speichern
        </button>
      </div>
    </div>
  );
};

export default Einstellungen;
