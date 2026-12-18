// Azure Bot für die Vermittlung: Registrierung mit Teams-Kanal und aktivierten Anrufen.
// Namen nach den Konventionen des Cloud Adoption Framework:
//   <Ressourcentyp>-<Workload>-<Umgebung>-<Region>-<Instanz>, z. B. bot-vermittlung-prod-chn-001
// Die Bot-Ressource ist global, die Region steht nur im Namen (wie bei der Ressourcengruppe).
//
// Bereitstellen:
//   az group create -n rg-vermittlung-prod-chn-001 -l switzerlandnorth
//   az deployment group create -g rg-vermittlung-prod-chn-001 -f bot.bicep \
//     -p appId=<anwendungs-id> botUrl=https://vermittlung.example.ch

targetScope = 'resourceGroup'

@description('Anwendungs-ID (Client-ID) der App-Registrierung «Vermittlung». Kein Client-Secret nötig.')
@minLength(36)
@maxLength(36)
param appId string

@description('Tenant der App-Registrierung')
param tenantId string = subscription().tenantId

@description('Öffentliche Adresse des Bots, ohne / am Ende')
param botUrl string

@description('Workload-Name')
param workload string = 'vermittlung'

@description('Umgebung')
@allowed([
  'prod'
  'test'
  'dev'
])
param environment string = 'prod'

@description('Kürzel der Region (chn = Switzerland North, chw = Switzerland West)')
param regionAbbreviation string = 'chn'

@description('Laufnummer')
param instance string = '001'

@description('Anzeigename in Teams')
param displayName string = 'Vermittlung'

@description('Tags für alle Ressourcen')
param tags object = {
  workload: workload
  environment: environment
}

var botName = 'bot-${workload}-${environment}-${regionAbbreviation}-${instance}'

resource bot 'Microsoft.BotService/botServices@2022-09-15' = {
  name: botName
  location: 'global'
  kind: 'azurebot'
  sku: {
    name: 'F0'
  }
  tags: tags
  properties: {
    displayName: displayName
    // Nachrichten nutzt der Bot nicht; der Endpunkt ist Pflicht, bleibt aber unbenutzt.
    endpoint: '${botUrl}/api/messages'
    msaAppId: appId
    msaAppTenantId: tenantId
    msaAppType: 'SingleTenant'
    publicNetworkAccess: 'Enabled'
  }
}

resource teams 'Microsoft.BotService/botServices/channels@2022-09-15' = {
  parent: bot
  name: 'MsTeamsChannel'
  location: 'global'
  properties: {
    channelName: 'MsTeamsChannel'
    properties: {
      isEnabled: true
      acceptedTerms: true
      enableCalling: true
      callingWebhook: '${botUrl}/calling'
      deploymentEnvironment: 'CommercialDeployment'
    }
  }
}

output botName string = bot.name
output callingWebhook string = '${botUrl}/calling'
