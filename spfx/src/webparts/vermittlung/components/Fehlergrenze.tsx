import * as React from 'react';
import styles from './Vermittlung.module.scss';
import { t } from '../i18n';

interface IProps {
  children: React.ReactNode;
}

interface IState {
  message?: string;
}

/**
 * Fängt Fehler beim Zeichnen ab, damit statt einer leeren Fläche ein Hinweis
 * mit «Neu laden» erscheint.
 */
export default class Fehlergrenze extends React.Component<IProps, IState> {
  public state: IState = {};

  public static getDerivedStateFromError(e: Error): IState {
    return { message: e.message || String(e) };
  }

  public componentDidCatch(e: Error): void {
    console.error('Vermittlung:', e);
  }

  public render(): React.ReactNode {
    if (this.state.message === undefined) return this.props.children;
    return (
      <div className={styles.settings}>
        <section className={styles.card} role="alert">
          <h2>{t('crashTitle')}</h2>
          <p className={styles.callError}>{this.state.message}</p>
          <button type="button" className={styles.secondary} onClick={() => this.setState({ message: undefined })}>
            {t('crashRetry')}
          </button>
        </section>
      </div>
    );
  }
}
