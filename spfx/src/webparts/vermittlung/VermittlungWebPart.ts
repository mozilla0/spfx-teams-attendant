import * as React from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { Version } from '@microsoft/sp-core-library';
import {
  type IPropertyPaneConfiguration,
  PropertyPaneDropdown,
  PropertyPaneTextField,
  PropertyPaneToggle
} from '@microsoft/sp-property-pane';
import { BaseClientSideWebPart } from '@microsoft/sp-webpart-base';
import { SPHttpClient } from '@microsoft/sp-http';

import * as strings from 'VermittlungWebPartStrings';
import Vermittlung, { type IVermittlungProps } from './components/Vermittlung';
import { BotService } from './services/BotService';
import { DirectoryService } from './services/DirectoryService';
import { setLanguage, t } from './i18n';
import { buildTheme, type IDesign } from './theme';

export interface IVermittlungWebPartProps {
  /** öffentliche Adresse des Bots, z. B. https://vermittlung.example.ch */
  botUrl: string;
  /** API der App-Registrierung, z. B. api://<Anwendungs-ID> */
  apiResource: string;
  /** angemeldeten Benutzer oben rechts zeigen (nur SharePoint; fehlt der Wert, gilt ja) */
  showMe?: boolean;
  /** Design: dark oder light */
  designScheme?: string;
  designAccent?: string;
  designHeader?: string;
  designSquare?: boolean;
  designFont?: string;
  designHeadFont?: string;
  designFontUrl?: string;
  designHeadFontUrl?: string;
  designLogoUrl?: string;
  designTitle?: string;
}

export default class VermittlungWebPart extends BaseClientSideWebPart<IVermittlungWebPartProps> {
  private _root: Root | undefined;

  /** Sprache des Benutzers: in Teams aus dem Teams-Kontext, sonst aus SharePoint */
  protected async onInit(): Promise<void> {
    await super.onInit();
    let tag = this.context.pageContext.cultureInfo.currentUICultureName;
    try {
      const teams = this.context.sdks.microsoftTeams;
      if (teams) {
        const ctx = await teams.teamsJs.app.getContext();
        tag = ctx.app.locale || tag;
      }
    } catch {
      // ohne Teams-Kontext gilt die Sprache von SharePoint
    }
    setLanguage(tag || navigator.language);
  }

  /** Tenant-Eigenschaft aus dem App-Katalog (Set-PnPStorageEntity), leer wenn nicht gesetzt */
  private async tenantProperty(key: string): Promise<string> {
    try {
      const res = await this.context.spHttpClient.get(
        `${this.context.pageContext.web.absoluteUrl}/_api/web/GetStorageEntity('${key}')`,
        SPHttpClient.configurations.v1
      );
      if (!res.ok) return '';
      const body: { Value?: string } = await res.json();
      return body.Value || '';
    } catch {
      return '';
    }
  }

  private async services(): Promise<{ bot?: BotService; directory: DirectoryService; problem?: string }> {
    const directory = new DirectoryService(await this.context.msGraphClientFactory.getClient('3'));
    // Einstellungen des Web Parts haben Vorrang, sonst Tenant-Eigenschaften (für die Teams-App)
    const url = (this.properties.botUrl || (await this.tenantProperty('VermittlungBotUrl'))).trim().replace(/\/+$/, '');
    const resource = (this.properties.apiResource || (await this.tenantProperty('VermittlungApiResource'))).trim();
    if (!/^https:\/\/[^/]+$/.test(url) || !/^api:\/\/[0-9a-f-]{36}$/i.test(resource)) {
      return {
        directory,
        problem: t('notConfigured')
      };
    }
    const client = await this.context.aadHttpClientFactory.getClient(resource);
    return { bot: new BotService(client, url), directory };
  }

  /**
   * Design aus den Web-Part-Eigenschaften; fehlen sie (z. B. in der Teams-App), gilt die
   * Tenant-Eigenschaft «VermittlungDesign» (JSON mit denselben Feldern wie IDesign).
   */
  private async design(): Promise<IDesign> {
    const p = this.properties;
    const own: IDesign = {
      scheme: p.designScheme,
      accent: p.designAccent,
      header: p.designHeader,
      square: p.designSquare,
      font: p.designFont,
      headFont: p.designHeadFont,
      fontUrl: p.designFontUrl,
      headFontUrl: p.designHeadFontUrl,
      logoUrl: p.designLogoUrl,
      title: p.designTitle
    };
    if (Object.keys(own).some((k) => own[k as keyof IDesign] !== undefined && own[k as keyof IDesign] !== '')) return own;
    try {
      const v = JSON.parse((await this.tenantProperty('VermittlungDesign')) || '{}');
      return v && typeof v === 'object' ? (v as IDesign) : {};
    } catch {
      return {};
    }
  }

  /** @font-face-Regeln einmal in die Seite setzen */
  private applyFonts(css: string): void {
    const id = `vermittlung-fonts-${this.instanceId}`;
    let el = document.getElementById(id) as HTMLStyleElement | null;
    if (!css) {
      el?.remove();
      return;
    }
    if (!el) {
      el = document.createElement('style');
      el.id = id;
      document.head.appendChild(el);
    }
    el.textContent = css;
  }

  /** In Teams über Teams öffnen (z. B. Anruf-Link), sonst in einem neuen Fenster */
  private openLink(url: string): void {
    const teams = this.context.sdks.microsoftTeams;
    if (teams) {
      teams.teamsJs.app.openLink(url).catch(() => window.open(url, '_blank', 'noopener'));
    } else {
      window.open(url, '_blank', 'noopener');
    }
  }

  public render(): void {
    if (!this._root) {
      this._root = createRoot(this.domElement);
    }
    Promise.all([this.services(), this.design()])
      .then(([{ bot, directory, problem }, design]) => {
        const theme = buildTheme(design, window.location.origin);
        this.applyFonts(theme.fontCss);
        const element: React.ReactElement<IVermittlungProps> = React.createElement(Vermittlung, {
          bot,
          directory,
          problem,
          storageKey: `vermittlung-favoriten-${this.context.pageContext.user.loginName}`,
          version: this.manifest.version,
          // in Teams zeigt Teams selbst das Konto an, dort entfällt das Kürzel
          showMe: !this.context.sdks.microsoftTeams && this.properties.showMe !== false,
          // in Teams stehen Symbol und Name schon im Kopf von Teams
          showBrand: !this.context.sdks.microsoftTeams,
          openLink: (url: string) => this.openLink(url),
          themeVars: theme.vars,
          brandTitle: theme.title,
          logoUrl: theme.logoUrl
        });
        this._root?.render(element);
      })
      .catch((e: Error) => {
        this._root?.render(
          React.createElement(Vermittlung, {
            directory: undefined,
            problem: t('connectionFailed', e.message),
            storageKey: '',
            version: this.manifest.version
          })
        );
      });
  }

  protected onDispose(): void {
    this.applyFonts('');
    this._root?.unmount();
    this._root = undefined;
  }

  protected get dataVersion(): Version {
    return Version.parse('1.0');
  }

  protected get disableReactivePropertyChanges(): boolean {
    return true;
  }

  protected getPropertyPaneConfiguration(): IPropertyPaneConfiguration {
    return {
      pages: [
        {
          header: { description: strings.PropertyPaneDescription },
          groups: [
            {
              groupName: strings.BasicGroupName,
              groupFields: [
                PropertyPaneTextField('botUrl', { label: strings.BotUrlLabel, placeholder: 'https://vermittlung.example.ch' }),
                PropertyPaneTextField('apiResource', { label: strings.ApiResourceLabel, placeholder: 'api://00000000-0000-0000-0000-000000000000' })
              ]
            },
            {
              groupName: strings.DisplayGroupName,
              groupFields: [
                PropertyPaneToggle('showMe', { label: strings.ShowMeLabel, checked: this.properties.showMe !== false, onText: strings.On, offText: strings.Off })
              ]
            },
            {
              groupName: strings.DesignGroupName,
              groupFields: [
                PropertyPaneDropdown('designScheme', {
                  label: strings.DesignSchemeLabel,
                  options: [
                    { key: 'dark', text: strings.DesignDark },
                    { key: 'light', text: strings.DesignLight }
                  ],
                  selectedKey: this.properties.designScheme || 'dark'
                }),
                PropertyPaneTextField('designAccent', { label: strings.DesignAccentLabel, placeholder: '#f2c14e' }),
                PropertyPaneTextField('designHeader', { label: strings.DesignHeaderLabel, placeholder: '#1a1f26' }),
                PropertyPaneToggle('designSquare', { label: strings.DesignSquareLabel, onText: strings.On, offText: strings.Off }),
                PropertyPaneTextField('designTitle', { label: strings.DesignTitleLabel }),
                PropertyPaneTextField('designLogoUrl', { label: strings.DesignLogoLabel, placeholder: '/sites/…/SiteAssets/logo.svg' }),
                PropertyPaneTextField('designFont', { label: strings.DesignFontLabel }),
                PropertyPaneTextField('designFontUrl', { label: strings.DesignFontUrlLabel, placeholder: '/sites/…/SiteAssets/text.woff2' }),
                PropertyPaneTextField('designHeadFont', { label: strings.DesignHeadFontLabel }),
                PropertyPaneTextField('designHeadFontUrl', { label: strings.DesignHeadFontUrlLabel, placeholder: '/sites/…/SiteAssets/titel.woff2' })
              ]
            }
          ]
        }
      ]
    };
  }
}
