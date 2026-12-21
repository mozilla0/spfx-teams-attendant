import * as React from 'react';
import styles from './Vermittlung.module.scss';
import type { DirectoryService, IGroupHit } from '../services/DirectoryService';
import { t } from '../i18n';

export interface IGroupPickerProps {
  id: string;
  label: string;
  hint?: string;
  /** Objekt-IDs der gewählten Gruppen */
  value: string[];
  directory?: DirectoryService;
  max?: number;
  onChange: (ids: string[]) => void;
}

/** Entra-Gruppen wählen: suchen, hinzufügen, entfernen (gespeichert wird die Objekt-ID) */
const GroupPicker: React.FC<IGroupPickerProps> = ({ id, label, hint, value, directory, max = 10, onChange }) => {
  const [query, setQuery] = React.useState('');
  const [hits, setHits] = React.useState<IGroupHit[] | undefined>();
  const [failed, setFailed] = React.useState(false);
  const [names, setNames] = React.useState<Map<string, string>>(new Map());

  // Namen der gewählten Gruppen nachschlagen
  const missing = value.filter((g) => !names.has(g)).join(',');
  React.useEffect(() => {
    if (!directory || !missing) return;
    missing.split(',').forEach((g) => {
      directory
        .groupName(g)
        .then((n) => setNames((m) => new Map(m).set(g, n)))
        .catch(() => setNames((m) => new Map(m).set(g, g)));
    });
  }, [directory, missing]);

  // Suche mit kurzer Verzögerung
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
          setFailed(false);
        })
        .catch(() => {
          if (stop) return;
          setHits([]);
          setFailed(true);
        });
    }, 350);
    return () => {
      stop = true;
      window.clearTimeout(timer);
    };
  }, [directory, query]);

  const full = value.length >= max;

  return (
    <div className={styles.field}>
      <label htmlFor={id}>{label}</label>
      {value.length > 0 && (
        <div className={styles.groupPills}>
          {value.map((g) => (
            <span key={g} className={styles.chipOn}>
              {names.get(g) || g}
              <button
                type="button"
                className={styles.link}
                aria-label={t('groupRemove', names.get(g) || g)}
                onClick={() => onChange(value.filter((x) => x !== g))}
              >
                ×
              </button>
            </span>
          ))}
        </div>
      )}
      <input
        id={id}
        type="search"
        value={query}
        placeholder={t('cgSearchGroup')}
        disabled={!directory || full}
        onChange={(e) => setQuery(e.target.value)}
      />
      {hits && (
        <div className={styles.groupHits} role="listbox" aria-label={label}>
          {hits.length === 0 && (
            <span className={failed ? styles.callError : styles.sub}>{failed ? t('cgSearchFailed') : t('cgNoGroups')}</span>
          )}
          {hits.map((h) => {
            const gid = h.id.toLowerCase();
            return (
              <button
                key={h.id}
                type="button"
                role="option"
                aria-selected={value.indexOf(gid) >= 0}
                className={styles.groupHit}
                disabled={value.indexOf(gid) >= 0 || full}
                onClick={() => {
                  setNames((m) => new Map(m).set(gid, h.name));
                  onChange([...value, gid]);
                  setQuery('');
                }}
              >
                <strong>{h.name}</strong>
                {h.mail && <span className={styles.sub}>{h.mail}</span>}
              </button>
            );
          })}
        </div>
      )}
      {hint && <span className={styles.sub}>{hint}</span>}
    </div>
  );
};

export default GroupPicker;
