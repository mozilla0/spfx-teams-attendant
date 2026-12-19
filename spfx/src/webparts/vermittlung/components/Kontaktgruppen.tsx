import * as React from 'react';
import styles from './Vermittlung.module.scss';
import type { IContactGroup } from '../services/BotService';
import type { DirectoryService, IContact, IGroupHit } from '../services/DirectoryService';
import { t } from '../i18n';

export interface IKontaktgruppenProps {
  groups: IContactGroup[];
  contacts: IContact[];
  directory?: DirectoryService;
  onChange: (groups: IContactGroup[]) => void;
}

const MAX = 20;

/**
 * Chips der Kontaktliste festlegen: Abteilungen (Feld «Abteilung» in Entra ID)
 * oder Entra-Gruppen bzw. Teams. Ohne Eintrag zeigt die Konsole die fünf
 * grössten Abteilungen.
 */
const Kontaktgruppen: React.FC<IKontaktgruppenProps> = ({ groups, contacts, directory, onChange }) => {
  const [department, setDepartment] = React.useState('');
  const [query, setQuery] = React.useState('');
  const [hits, setHits] = React.useState<IGroupHit[] | undefined>();
  const [searchError, setSearchError] = React.useState(false);
  const [names, setNames] = React.useState<Map<string, string>>(new Map());

  // Namen der eingestellten Gruppen nachschlagen (gespeichert ist nur die Objekt-ID)
  const missing = groups
    .filter((g) => g.kind === 'group' && !names.has(g.value))
    .map((g) => g.value)
    .join(',');
  React.useEffect(() => {
    if (!directory || !missing) return;
    missing.split(',').forEach((id) => {
      directory
        .groupName(id)
        .then((n) => setNames((m) => new Map(m).set(id, n)))
        .catch(() => setNames((m) => new Map(m).set(id, id)));
    });
  }, [directory, missing]);

  // Abteilungen aus dem Verzeichnis, nach Anzahl Personen
  const departments = React.useMemo(() => {
    const count = new Map<string, number>();
    contacts.forEach((c) => c.department && count.set(c.department, (count.get(c.department) || 0) + 1));
    return Array.from(count.entries()).sort((a, b) => a[0].localeCompare(b[0], 'de-CH'));
  }, [contacts]);

  // Gruppensuche mit kurzer Verzögerung
  React.useEffect(() => {
    if (!directory || query.trim().length < 2) {
      setHits(undefined);
      return undefined;
    }
    let stop = false;
    const timer = window.setTimeout(() => {
      directory
        .searchGroups(query)
        .then((r) => {
          if (stop) return;
          setHits(r);
          setSearchError(false);
        })
        .catch(() => {
          if (stop) return;
          setHits([]);
          setSearchError(true);
        });
    }, 350);
    return () => {
      stop = true;
      window.clearTimeout(timer);
    };
  }, [directory, query]);

  const has = (kind: string, value: string): boolean =>
    groups.some((g) => g.kind === kind && g.value.toLowerCase() === value.toLowerCase());
  const full = groups.length >= MAX;

  const add = (g: IContactGroup): void => {
    if (full || has(g.kind, g.value)) return;
    onChange([...groups, g]);
  };
  const update = (i: number, patch: Partial<IContactGroup>): void =>
    onChange(groups.map((g, k) => (k === i ? { ...g, ...patch } : g)));
  const move = (i: number, d: number): void => {
    const next = [...groups];
    const [g] = next.splice(i, 1);
    next.splice(i + d, 0, g);
    onChange(next);
  };
  const remove = (i: number): void => onChange(groups.filter((_, k) => k !== i));

  const describe = (g: IContactGroup): string =>
    g.kind === 'department' ? t('cgDepartmentOf', g.value) : t('cgGroupOf', names.get(g.value) || g.value);

  return (
    <section className={styles.card}>
      <h2>{t('contactGroupsTitle')}</h2>
      <p className={styles.sub}>{t('contactGroupsHint')}</p>

      {groups.length > 0 && (
        <div className={styles.groupList}>
          {groups.map((g, i) => (
            <div key={`${g.kind}-${g.value}`} className={styles.groupRow}>
              <div className={styles.groupText}>
                <input
                  aria-label={t('cgLabel')}
                  value={g.label}
                  maxLength={40}
                  onChange={(e) => update(i, { label: e.target.value })}
                />
                <span className={styles.sub}>{describe(g)}</span>
              </div>
              <button
                type="button"
                className={styles.secondary}
                aria-label={t('cgUp', g.label)}
                disabled={i === 0}
                onClick={() => move(i, -1)}
              >
                ↑
              </button>
              <button
                type="button"
                className={styles.secondary}
                aria-label={t('cgDown', g.label)}
                disabled={i === groups.length - 1}
                onClick={() => move(i, 1)}
              >
                ↓
              </button>
              <button type="button" className={styles.link} onClick={() => remove(i)}>
                {t('cgRemove')}
              </button>
            </div>
          ))}
        </div>
      )}

      <div className={styles.row}>
        <div className={styles.field}>
          <label htmlFor="v-cg-dep">{t('cgAddDepartment')}</label>
          <div className={styles.row}>
            <select id="v-cg-dep" value={department} onChange={(e) => setDepartment(e.target.value)}>
              <option value="">{departments.length ? t('cgChooseDepartment') : t('cgNoDepartments')}</option>
              {departments.map(([d, n]) => (
                <option key={d} value={d} disabled={has('department', d)}>
                  {`${d} (${n})`}
                </option>
              ))}
            </select>
            <button
              type="button"
              className={styles.secondary}
              disabled={!department || full || has('department', department)}
              onClick={() => {
                add({ kind: 'department', value: department, label: department.slice(0, 40) });
                setDepartment('');
              }}
            >
              {t('cgAdd')}
            </button>
          </div>
        </div>

        <div className={styles.field}>
          <label htmlFor="v-cg-group">{t('cgAddGroup')}</label>
          <input
            id="v-cg-group"
            type="search"
            value={query}
            placeholder={t('cgSearchGroup')}
            disabled={!directory || full}
            onChange={(e) => setQuery(e.target.value)}
          />
          {hits && (
            <div className={styles.groupHits} role="listbox" aria-label={t('cgAddGroup')}>
              {hits.length === 0 && (
                <span className={searchError ? styles.callError : styles.sub}>
                  {searchError ? t('cgSearchFailed') : t('cgNoGroups')}
                </span>
              )}
              {hits.map((h) => (
                <button
                  key={h.id}
                  type="button"
                  role="option"
                  aria-selected={false}
                  className={styles.groupHit}
                  disabled={has('group', h.id)}
                  onClick={() => {
                    setNames((m) => new Map(m).set(h.id.toLowerCase(), h.name));
                    add({ kind: 'group', value: h.id.toLowerCase(), label: h.name.slice(0, 40) });
                    setQuery('');
                  }}
                >
                  <strong>{h.name}</strong>
                  {h.mail && <span className={styles.sub}>{h.mail}</span>}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
      {full && <p className={styles.sub}>{t('cgMax')}</p>}
    </section>
  );
};

export default Kontaktgruppen;
