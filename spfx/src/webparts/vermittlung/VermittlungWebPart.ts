import * as React from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { Version } from '@microsoft/sp-core-library';
import { type IPropertyPaneConfiguration, PropertyPaneTextField, PropertyPaneToggle } from '@microsoft/sp-property-pane';
import { BaseClientSideWebPart } from '@microsoft/sp-webpart-base';
import { SPHttpClient } from '@microsoft/sp-http';

import * as strings from 'VermittlungWebPartStrings';
import Vermittlung, { type IVermittlungProps } from './components/Vermittlung';
import { BotService } from './services/BotService';
import { DirectoryService } from './services/DirectoryService';
import { setLanguage, t } from './i18n';

export interface IVermittlungWebPartProps {
  /** öffentliche Adresse des Bots, z. B. https://vermittlung.example.ch */
  botUrl: string;
  /** API der App-Registrierung, z. B. api://<Anwendungs-ID> */
  apiResource: string;
  /** angemeldeten Benutzer oben rechts zeigen (nur SharePoint; fehlt der Wert, gilt ja) */
  showMe?: boolean;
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
    this.services()
      .then(({ bot, directory, problem }) => {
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
          openLink: (url: string) => this.openLink(url)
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
            }
          ]
        }
      ]
    };
  }
}
