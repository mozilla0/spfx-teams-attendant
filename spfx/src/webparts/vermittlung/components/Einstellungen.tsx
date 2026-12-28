import * as React from 'react';
import styles from './Vermittlung.module.scss';
import type {
  BotService,
  IAdminSettings,
  IPromptInfo,
  IQueueSettings,
  ISettings,
  ITargetSetting
} from '../services/BotService';
import type { DirectoryService, IContact } from '../services/DirectoryService';
import Kontaktgruppen from './Kontaktgruppen';
import GroupPicker from './GroupPicker';
import { type Key, t } from '../i18n';

export interface IEinstellungenProps {
  bot: BotService;
  contacts: IContact[];
  directory?: DirectoryService;
  /** nach dem Speichern (Konsole neu laden) */
  onSaved: () => void;
}

const DAY_KEYS: Key[] = ['day0', 'day1', 'day2', 'day3', 'day4', 'day5', 'day6'];
const LANGS = ['de', 'fr', 'it', 'en'];
const LANG_KEYS: Record<string, Key> = { de: 'langDe', fr: 'langFr', it: 'langIt', en: 'langEn' };
const PROMPT_KEYS: Record<string, Key> = {
  begruessung: 'promptBegruessung',
  geschlossen: 'promptGeschlossen',
  combox: 'promptCombox',
  wartemusik: 'promptWartemusik'
};

const NONE = '';
const NUMBER = '__nummer';
const COMBOX = 'combox';
const VOICEMAIL = 'voicemail:';
const MANUAL = '__manuell';
const GUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

interface ITargetProps {
  id: string;
  label: string;
  emptyText: string;
  value?: ITargetSetting;
  contacts: IContact[];
  /** andere Warteschlangen als Ziel (queue:<kennung>) */
  queues?: { id: string; name: string }[];
  /** Voicemail eines Teams-Benutzers anbieten */
  voicemail?: boolean;
  /** Combox des Bots anbieten */
  combox?: boolean;
  onChange: (v: ITargetSetting | undefined) => void;
}

/** Ziel wählen: nichts, ein Kontakt, eine andere Warteschlange, eine Nummer, Combox oder Voicemail */
const TargetPicker: React.FC<ITargetProps> = (p) => {
  const cur = p.value?.target || '';
  const isNumber = cur.startsWith('+') || cur.startsWith('00');
  const known = p.contacts.some((c) => c.id === cur) || cur.startsWith('queue:');
  const isVoicemail = cur.startsWith(VOICEMAIL);
  const person = isVoicemail ? cur.slice(VOICEMAIL.length) : '';
  const isBox = (!!p.combox && cur === COMBOX) || (!!p.voicemail && isVoicemail);
  const [numberMode, setNumberMode] = React.useState(isNumber);
  React.useEffect(() => setNumberMode(isNumber), [p.id]);
  const selected = numberMode ? NUMBER : isVoicemail ? VOICEMAIL : cur ? cur : NONE;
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
            } else if (v === COMBOX) {
              setNumberMode(false);
              p.onChange({ target: COMBOX, label: t('comboxOption') });
            } else if (v === VOICEMAIL) {
              setNumberMode(false);
              p.onChange({ target: VOICEMAIL, label: '' });
            } else if (v.startsWith('queue:')) {
              setNumberMode(false);
              const q = (p.queues || []).find((x) => `queue:${x.id}` === v);
              p.onChange({ target: v, label: q?.name || v });
            } else {
              setNumberMode(false);
              const c = p.contacts.find((x) => x.id === v);
              p.onChange({ target: v, label: c?.name || '' });
            }
          }}
        >
          <option value={NONE}>{p.emptyText}</option>
          <option value={NUMBER}>{t('phoneNumberOption')}</option>
          {p.combox && <option value={COMBOX}>{t('comboxOption')}</option>}
          {p.voicemail && <option value={VOICEMAIL}>{t('voicemailOption')}</option>}
          {!known && cur && !isNumber && !isBox && <option value={cur}>{p.value?.label || cur}</option>}
          {(p.queues || []).length > 0 && (
            <optgroup label={t('queuesTitle')}>
              {(p.queues || []).map((q) => (
                <option key={q.id} value={`queue:${q.id}`}>
                  {t('queueOption', q.name)}
                </option>
              ))}
            </optgroup>
          )}
          {p.contacts.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
              {c.department ? ` – ${c.department}` : ''}
            </option>
          ))}
        </select>
        {isVoicemail && (
          <select
            aria-label={t('voicemailPerson')}
            value={person}
            onChange={(e) => {
              const c = p.contacts.find((x) => x.id === e.target.value);
              p.onChange({ target: VOICEMAIL + e.target.value, label: c ? t('voicemailOf', c.name) : '' });
            }}
          >
            <option value="">{t('voicemailPerson')}</option>
            {person && !p.contacts.some((c) => c.id === person) && (
              <option value={person}>{p.value?.label || person}</option>
            )}
            {p.contacts.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
                {c.department ? ` – ${c.department}` : ''}
              </option>
            ))}
          </select>
        )}
        {numberMode && (
          <input
            aria-label={t('numberOf', p.label)}
            value={cur}
            placeholder="+41 …"
            inputMode="tel"
            onChange={(e) => p.onChange({ target: e.target.value, label: e.target.value })}
          />
        )}
      </div>
    </div>
  );
};

/** Kennung aus dem Namen: «Filiale Bern» → filiale-bern */
function slug(name: string, taken: string[]): string {
  const map: Record<string, string> = { ä: 'ae', ö: 'oe', ü: 'ue', é: 'e', è: 'e', à: 'a', ç: 'c' };
  let base = name
    .toLowerCase()
    .replace(/[äöüéèàç]/g, (c) => map[c] || c)
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 24);
  if (!base) base = 'warteschlange';
  let id = base;
  let n = 2;
  while (taken.indexOf(id) >= 0) {
    id = `${base}-${n}`;
    n++;
  }
  return id;
}

function newQueue(template: IQueueSettings, taken: string[]): IQueueSettings {
  const name = t('newQueueName');
  return {
    ...template,
    id: slug(name, taken),
    name,
    entry: '',
    holidays: template.holidays.map((h) => ({ ...h })),
    week: template.week.map((d) => d.map((r) => [...r])),
    overflow: undefined,
    closed: undefined,
    voicemail: false,
    number: '',
    groups: [],
    quick: []
  };
}

const Einstellungen: React.FC<IEinstellungenProps> = ({ bot, contacts, directory, onSaved }) => {
  const [data, setData] = React.useState<IAdminSettings | undefined>();
  const [s, setS] = React.useState<ISettings | undefined>();
  const [qi, setQi] = React.useState(0);
  const [prompts, setPrompts] = React.useState<IPromptInfo[]>([]);
  const [promptLang, setPromptLang] = React.useState('de');
  const [manualEntry, setManualEntry] = React.useState(false);
  const [message, setMessage] = React.useState<{ ok: boolean; text: string } | undefined>();
  const [busy, setBusy] = React.useState(false);
  const [playing, setPlaying] = React.useState<{ key: string; url: string } | undefined>();

  React.useEffect(() => {
    bot
      .settings()
      .then((d) => {
        // ein Bot vor 0.6 liefert Einstellungen ohne Warteschlangen
        if (!d?.settings || !Array.isArray(d.settings.queues) || d.settings.queues.length === 0) {
          setMessage({ ok: false, text: t('settingsOldBot') });
          return;
        }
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
        <p className={message ? styles.callError : styles.empty}>{message ? message.text : t('loadingSettings')}</p>
      </div>
    );
  }

  const index = Math.min(qi, s.queues.length - 1);
  const q = s.queues[index];
  const entries = data.entries || [];
  const entryKnown = !q.entry || entries.some((e) => e.id === q.entry);
  const showManual = manualEntry || !entryKnown;

  const updateQueue = (patch: Partial<IQueueSettings>): void =>
    setS({ ...s, queues: s.queues.map((x, i) => (i === index ? { ...x, ...patch } : x)) });
  const others = s.queues.filter((_, i) => i !== index).map((x) => ({ id: x.id, name: x.name || x.id }));
  const quick = q.quick || [];
  const setQuick = (i: number, v: ITargetSetting | undefined): void =>
    updateQueue({ quick: v ? quick.map((x, j) => (j === i ? v : x)) : quick.filter((_, j) => j !== i) });

  const copyWeek = (): string[][][] => q.week.map((d) => d.map((r) => [...r]));
  const setSlot = (day: number, idx: number, part: 0 | 1, value: string): void => {
    const week = copyWeek();
    week[day][idx][part] = value;
    updateQueue({ week });
  };
  const toggleDay = (day: number, open: boolean): void => {
    const week = copyWeek();
    week[day] = open ? [['08:00', '12:00']] : [];
    updateQueue({ week });
  };
  const addSlot = (day: number): void => {
    const week = copyWeek();
    week[day].push(['13:30', '17:00']);
    updateQueue({ week });
  };
  const removeSlot = (day: number, idx: number): void => {
    const week = copyWeek();
    week[day].splice(idx, 1);
    updateQueue({ week });
  };
  const copyMonday = (): void => {
    const week = q.week.map((d, i) => (i > 0 && i < 5 ? q.week[0].map((r) => [...r]) : d.map((r) => [...r])));
    updateQueue({ week });
  };

  const setMainLanguage = (l: string): void =>
    updateQueue({ languages: [l, ...q.languages.filter((x) => x !== l)] });
  const toggleMenuLanguage = (l: string, on: boolean): void => {
    const rest = q.languages.slice(1).filter((x) => x !== l);
    const extra = on ? LANGS.filter((x) => x !== q.languages[0] && (rest.indexOf(x) >= 0 || x === l)) : rest;
    updateQueue({ languages: [q.languages[0], ...extra] });
  };

  const afterHours = q.voicemail ? 'voicemail' : q.closed ? 'transfer' : 'hangup';
  const setAfterHours = (mode: string): void => {
    if (mode === 'voicemail') updateQueue({ voicemail: true });
    else if (mode === 'transfer') updateQueue({ voicemail: false, closed: q.closed || { target: '', label: '' } });
    else updateQueue({ voicemail: false, closed: undefined });
  };

  const addQueue = (): void => {
    const next = newQueue(q, s.queues.map((x) => x.id));
    setS({ ...s, queues: [...s.queues, next] });
    setQi(s.queues.length);
    setManualEntry(false);
  };
  const removeQueue = (): void => {
    if (s.queues.length < 2 || !confirm(t('removeQueueConfirm', q.name))) return;
    setS({ ...s, queues: s.queues.filter((_, i) => i !== index) });
    setQi(0);
  };

  const save = async (): Promise<void> => {
    setBusy(true);
    setMessage(undefined);
    try {
      // leere Schnellziele weglassen
      const clean: ISettings = {
        ...s,
        queues: s.queues.map((x) => ({ ...x, quick: (x.quick || []).filter((qt) => qt.target.trim()) }))
      };
      await bot.saveSettings(clean);
      setMessage({ ok: true, text: t('saved') });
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

  const play = (key: string, lang: string): void =>
    run(async () => {
      const blob = await bot.promptAudio(key, lang || 'de');
      setPlaying({ key: `${key}-${lang}`, url: URL.createObjectURL(blob) });
    });

  const upload = (key: string, lang: string, file?: File): void => {
    if (!file) return;
    setBusy(true);
    setMessage(undefined);
    bot
      .uploadPrompt(key, lang || 'de', file)
      .then((p) => {
        setPrompts(p);
        setMessage({ ok: true, text: t('uploaded', file.name) });
        setBusy(false);
      })
      .catch((e: Error) => {
        setMessage({ ok: false, text: e.message });
        setBusy(false);
      });
  };

  const reset = (key: string, lang: string): void => {
    setBusy(true);
    bot
      .deletePrompt(key, lang || 'de')
      .then((p) => {
        setPrompts(p);
        setMessage({ ok: true, text: t('resetDone') });
        if (key === 'wartemusik' && s.hold_music === 'eigene') setS({ ...s, hold_music: 'klavier' });
        setBusy(false);
      })
      .catch((e: Error) => {
        setMessage({ ok: false, text: e.message });
        setBusy(false);
      });
  };

  const customHold = prompts.some((p) => p.key === 'wartemusik' && p.custom);
  const shownPrompts = prompts.filter((p) => p.lang === promptLang || p.lang === '');

  return (
    <div className={styles.settings}>
      <section className={styles.card}>
        <div className={styles.cardHead}>
          <h2>{t('queuesTitle')}</h2>
          <button type="button" className={styles.link} onClick={addQueue} disabled={s.queues.length >= 20}>
            {t('addQueue')}
          </button>
        </div>
        <div className={styles.chips} role="tablist">
          {s.queues.map((x, i) => (
            <button
              key={`${x.id}-${i}`}
              type="button"
              role="tab"
              aria-selected={i === index}
              className={i === index ? styles.chipOn : styles.chip}
              onClick={() => {
                setQi(i);
                setManualEntry(false);
              }}
            >
              {x.name || x.id}
            </button>
          ))}
        </div>
      </section>

      <section className={styles.card}>
        <div className={styles.cardHead}>
          <h2>{q.name || t('queue')}</h2>
          {s.queues.length > 1 && (
            <button type="button" className={styles.link} onClick={removeQueue}>
              {t('removeQueue')}
            </button>
          )}
        </div>
        <div className={styles.row}>
          <div className={styles.field}>
            <label htmlFor="v-name">{t('queueName')}</label>
            <input id="v-name" value={q.name} maxLength={40} onChange={(e) => updateQueue({ name: e.target.value })} />
          </div>
          <div className={styles.field}>
            <label htmlFor="v-number">{t('queueNumber')}</label>
            <input
              id="v-number"
              value={q.number || ''}
              maxLength={30}
              placeholder="000 000 00 00"
              onChange={(e) => updateQueue({ number: e.target.value })}
            />
          </div>
          <div className={styles.field}>
            <label htmlFor="v-id">{t('queueId')}</label>
            <input
              id="v-id"
              value={q.id}
              maxLength={30}
              onChange={(e) => updateQueue({ id: e.target.value.toLowerCase().replace(/[^a-z0-9-]/g, '') })}
            />
            <span className={styles.sub}>{t('queueIdHint')}</span>
          </div>
        </div>
        <div className={styles.field}>
          <label htmlFor="v-entry">{t('entry')}</label>
          <div className={styles.row}>
            <select
              id="v-entry"
              value={showManual ? MANUAL : q.entry}
              onChange={(e) => {
                const v = e.target.value;
                if (v === MANUAL) {
                  setManualEntry(true);
                } else {
                  setManualEntry(false);
                  updateQueue({ entry: v });
                }
              }}
            >
              <option value="">{t('entryAll')}</option>
              {entries.map((en) => (
                <option key={en.id} value={en.id}>
                  {en.name || t('entryUnknown')} ({en.id.slice(0, 8)}…)
                </option>
              ))}
              <option value={MANUAL}>{t('entryManual')}</option>
            </select>
            {showManual && (
              <input
                aria-label={t('entry')}
                value={q.entry}
                placeholder="00000000-0000-0000-0000-000000000000"
                onChange={(e) => updateQueue({ entry: e.target.value.trim() })}
                aria-invalid={!!q.entry && !GUID.test(q.entry)}
              />
            )}
          </div>
          <span className={styles.sub}>{t('entryHint')}</span>
        </div>
        <div className={styles.row}>
          <div className={styles.field}>
            <label htmlFor="v-overflow">{t('overflowAfter')}</label>
            <input
              id="v-overflow"
              type="number"
              min={15}
              max={3600}
              value={q.overflow_seconds}
              onChange={(e) => updateQueue({ overflow_seconds: Number(e.target.value) })}
            />
          </div>
          <TargetPicker
            id={`v-overflow-target-${index}`}
            label={t('overflowTo')}
            emptyText={t('noOverflow')}
            value={q.overflow}
            contacts={contacts}
            queues={others}
            voicemail
            combox
            onChange={(v) => updateQueue({ overflow: v })}
          />
        </div>

        <h3 className={styles.subhead}>{t('accessTitle')}</h3>
        <GroupPicker
          id={`v-groups-${index}`}
          label={t('queueGroups')}
          hint={t('queueGroupsHint')}
          value={q.groups || []}
          directory={directory}
          onChange={(groups) => updateQueue({ groups })}
        />

        <h3 className={styles.subhead}>{t('quickTitle')}</h3>
        <span className={styles.sub}>{t('quickHint')}</span>
        {quick.map((qt, i) => (
          // Anzahl im Schlüssel: nach Hinzufügen oder Entfernen zeigt jede Zeile wieder ihr eigenes Ziel
          <div key={`${quick.length}-${i}`} className={styles.row}>
            <TargetPicker
              id={`v-quick-${index}-${i}`}
              label={t('quickTarget', i + 1)}
              emptyText={t('quickChoose')}
              value={qt}
              contacts={contacts}
              queues={others}
              onChange={(v) => setQuick(i, v || { target: '', label: '' })}
            />
            <div className={styles.field}>
              <label htmlFor={`v-quick-label-${index}-${i}`}>{t('quickLabel')}</label>
              <input
                id={`v-quick-label-${index}-${i}`}
                value={qt.label}
                maxLength={40}
                onChange={(e) => setQuick(i, { ...qt, label: e.target.value })}
              />
            </div>
            <button
              type="button"
              className={`${styles.link} ${styles.rowRemove}`}
              aria-label={t('quickRemove', i + 1)}
              onClick={() => setQuick(i, undefined)}
            >
              {t('remove')}
            </button>
          </div>
        ))}
        <button
          type="button"
          className={styles.link}
          disabled={quick.length >= 8}
          onClick={() => updateQueue({ quick: [...quick, { target: '', label: '' }] })}
        >
          {t('quickAdd')}
        </button>

        <h3 className={styles.subhead}>{t('languagesTitle')}</h3>
        <div className={styles.row}>
          <div className={styles.field}>
            <label htmlFor="v-lang">{t('languageMain')}</label>
            <select id="v-lang" value={q.languages[0]} onChange={(e) => setMainLanguage(e.target.value)}>
              {LANGS.map((l) => (
                <option key={l} value={l}>
                  {t(LANG_KEYS[l])}
                </option>
              ))}
            </select>
          </div>
          <div className={styles.field}>
            <span className={styles.fieldLabel}>{t('languageMenu')}</span>
            <div className={styles.row}>
              {LANGS.filter((l) => l !== q.languages[0]).map((l) => (
                <label key={l} className={styles.check}>
                  <input
                    type="checkbox"
                    checked={q.languages.indexOf(l) > 0}
                    onChange={(e) => toggleMenuLanguage(l, e.target.checked)}
                  />
                  {t(LANG_KEYS[l])}
                </label>
              ))}
            </div>
          </div>
        </div>
        <span className={styles.sub}>
          {q.languages.length > 1
            ? q.languages.map((l, i) => t('menuHint', i + 1, t(LANG_KEYS[l]))).join(' · ')
            : t('languageHint')}
        </span>
      </section>

      <section className={styles.card}>
        <div className={styles.cardHead}>
          <h2>{t('openingHours')}</h2>
          <span className={styles.sub}>{t('timezone', data.timezone)}</span>
        </div>
        <label className={styles.check}>
          <input type="checkbox" checked={q.always_open} onChange={(e) => updateQueue({ always_open: e.target.checked })} />
          {t('alwaysOpen')}
        </label>
        {!q.always_open && (
          <>
            <div className={styles.week}>
              {DAY_KEYS.map((key, d) => {
                const name = t(key);
                return (
                  <div key={key} className={styles.day}>
                    <label className={styles.check}>
                      <input type="checkbox" checked={q.week[d].length > 0} onChange={(e) => toggleDay(d, e.target.checked)} />
                      {name}
                    </label>
                    <div className={styles.slots}>
                      {q.week[d].length === 0 && <span className={styles.sub}>{t('closed')}</span>}
                      {q.week[d].map((slot, i) => (
                        <span key={i} className={styles.slot}>
                          <input
                            type="time"
                            aria-label={t('slotFrom', name, i + 1)}
                            value={slot[0]}
                            onChange={(e) => setSlot(d, i, 0, e.target.value)}
                          />
                          –
                          <input
                            type="time"
                            aria-label={t('slotTo', name, i + 1)}
                            value={slot[1]}
                            onChange={(e) => setSlot(d, i, 1, e.target.value)}
                          />
                          <button type="button" className={styles.link} onClick={() => removeSlot(d, i)}>
                            {t('remove')}
                          </button>
                        </span>
                      ))}
                      {q.week[d].length > 0 && q.week[d].length < 4 && (
                        <button type="button" className={styles.link} onClick={() => addSlot(d)}>
                          {t('addSlot')}
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
            <button type="button" className={styles.link} onClick={copyMonday}>
              {t('copyMonday')}
            </button>
          </>
        )}

        <h3 className={styles.subhead}>{t('holidays')}</h3>
        {q.holidays.length === 0 && <p className={styles.empty}>{t('noHolidays')}</p>}
        {q.holidays.map((h, i) => (
          <div key={i} className={styles.row}>
            <input
              type="date"
              aria-label={t('date')}
              value={h.date}
              onChange={(e) => updateQueue({ holidays: q.holidays.map((x, j) => (j === i ? { ...x, date: e.target.value } : x)) })}
            />
            <input
              aria-label={t('holidayName')}
              placeholder={t('holidayPlaceholder')}
              value={h.name}
              maxLength={60}
              onChange={(e) => updateQueue({ holidays: q.holidays.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)) })}
            />
            <button type="button" className={styles.link} onClick={() => updateQueue({ holidays: q.holidays.filter((_, j) => j !== i) })}>
              {t('remove')}
            </button>
          </div>
        ))}
        <button
          type="button"
          className={styles.link}
          onClick={() => updateQueue({ holidays: [...q.holidays, { date: new Date().toISOString().slice(0, 10), name: '' }] })}
        >
          {t('addHoliday')}
        </button>

        <h3 className={styles.subhead}>{t('afterHours')}</h3>
        <div className={styles.radios} role="radiogroup" aria-label={t('afterHours')}>
          {[
            ['hangup', t('ahHangup')],
            ['transfer', t('ahTransfer')],
            ['voicemail', t('ahVoicemail')]
          ].map(([mode, label]) => (
            <label key={mode} className={styles.check}>
              <input type="radio" name={`v-after-${index}`} checked={afterHours === mode} onChange={() => setAfterHours(mode)} />
              {label}
            </label>
          ))}
        </div>
        {afterHours === 'transfer' && (
          <TargetPicker
            id={`v-closed-target-${index}`}
            label={t('transferTarget')}
            emptyText={t('noClosedTarget')}
            value={q.closed}
            contacts={contacts}
            queues={others}
            voicemail
            onChange={(v) => updateQueue({ closed: v || { target: '', label: '' } })}
          />
        )}
      </section>

      <section className={styles.card}>
        <h2>{t('supervisorTitle')}</h2>
        <GroupPicker
          id="v-supervisors"
          label={t('supervisorGroups')}
          hint={t('supervisorHint')}
          value={s.supervisor_groups || []}
          directory={directory}
          onChange={(supervisor_groups) => setS({ ...s, supervisor_groups })}
        />
      </section>

      <Kontaktgruppen
        groups={s.contact_groups || []}
        contacts={contacts}
        directory={directory}
        onChange={(contact_groups) => setS({ ...s, contact_groups })}
      />

      <section className={styles.card}>
        <h2>{t('prompts')}</h2>
        <div className={styles.field}>
          <label htmlFor="v-hold">{t('holdMusic')}</label>
          <select id="v-hold" value={s.hold_music} onChange={(e) => setS({ ...s, hold_music: e.target.value })}>
            <option value="klavier">{t('holdPiano')}</option>
            <option value="arpeggio">{t('holdArpeggio')}</option>
            <option value="eigene" disabled={!customHold}>
              {customHold ? t('holdOwn') : t('holdOwnFirst')}
            </option>
          </select>
        </div>
        <div className={styles.chips} role="tablist" aria-label={t('promptsLanguage')}>
          {LANGS.map((l) => (
            <button
              key={l}
              type="button"
              role="tab"
              aria-selected={promptLang === l}
              className={promptLang === l ? styles.chipOn : styles.chip}
              onClick={() => setPromptLang(l)}
            >
              {t(LANG_KEYS[l])}
            </button>
          ))}
        </div>
        <div className={styles.prompts}>
          {shownPrompts.map((p) => {
            const k = `${p.key}-${p.lang}`;
            return (
              <div key={k} className={styles.prompt}>
                <div className={styles.promptText}>
                  <strong>{PROMPT_KEYS[p.key] ? t(PROMPT_KEYS[p.key]) : p.key}</strong>
                  <span className={styles.sub}>
                    {p.custom ? t('promptCustom') : p.key === 'wartemusik' ? t('promptNoCustom') : t('promptBuiltIn')}
                    {p.seconds ? ` · ${Math.round(p.seconds)} s` : ''}
                  </span>
                  {playing?.key === k && <audio className={styles.player} src={playing.url} controls autoPlay />}
                </div>
                <div className={styles.row}>
                  {(p.custom || p.key !== 'wartemusik') && (
                    <button type="button" className={styles.secondary} onClick={() => play(p.key, p.lang)}>
                      {t('listen')}
                    </button>
                  )}
                  <label className={styles.upload}>
                    {t('upload')}
                    <input
                      type="file"
                      accept="audio/*,.wav,.mp3,.m4a,.ogg,.flac"
                      disabled={busy}
                      onChange={(e) => {
                        upload(p.key, p.lang, e.target.files?.[0]);
                        e.target.value = '';
                      }}
                    />
                  </label>
                  {p.custom && (
                    <button type="button" className={styles.link} disabled={busy} onClick={() => reset(p.key, p.lang)}>
                      {t('useBuiltIn')}
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        <p className={styles.sub}>{t('uploadHint')}</p>
      </section>

      <div className={styles.saveBar}>
        {message && (
          <span className={message.ok ? styles.notice : styles.callError} role="status">
            {message.text}
          </span>
        )}
        <span className={styles.flex} />
        <button type="button" className={styles.primary} disabled={busy} onClick={() => run(save)}>
          {t('save')}
        </button>
      </div>
    </div>
  );
};

export default Einstellungen;
