#Requires -Version 7.2
<#
.SYNOPSIS
    Richtet die Vermittlung in Entra ID und Teams ein.

.DESCRIPTION
    1. App-Registrierung ergänzen: API «api://<Anwendungs-ID>» mit Scope «access», App-Rolle
       «Vermittlung.Operator», Graph-Anwendungsberechtigungen für Anrufe (mit Admin-Zustimmung).
    2. Optional die Rolle einer Gruppe zuweisen (-OperatorGroupId).
    3. Ressourcenkonto mit der App verknüpfen, Lizenz «Teams Phone Resource Account» zuweisen,
       Direct-Routing-Nummer und Voice-Routing-Richtlinie setzen.
    4. Optional Tenant-Eigenschaften für die Teams-App setzen (-AppCatalogUrl, -BotUrl).

    Jeder Schritt prüft zuerst, ob er schon erledigt ist, und kann mehrfach laufen.
    Es wird kein Client-Secret angelegt.

.EXAMPLE
    ./setup.ps1 -ClientId 00000000-0000-0000-0000-000000000000 `
        -ResourceAccountUpn vermittlung@contoso.ch -PhoneNumber +41441234567 `
        -VoiceRoutingPolicy "Schweiz" -OperatorGroupId 11111111-1111-1111-1111-111111111111
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F-]{36}$')][string]$ClientId,
    [Parameter(Mandatory)][string]$ResourceAccountUpn,
    [ValidatePattern('^\+\d{6,15}$')][string]$PhoneNumber,
    [string]$VoiceRoutingPolicy,
    [string]$DisplayName = 'Vermittlung',
    [ValidatePattern('^[0-9a-fA-F-]{36}$')][string]$OperatorGroupId,
    [ValidatePattern('^[0-9a-fA-F-]{36}$')][string]$AdminGroupId,
    [string]$UsageLocation = 'CH',
    [string]$AppCatalogUrl,
    [string]$BotUrl,
    [string]$PnPClientId,
    [switch]$SkipEntra,
    [switch]$SkipTeams
)

$ErrorActionPreference = 'Stop'
$roleValue = 'Vermittlung.Operator'
$adminRoleValue = 'Vermittlung.Admin'
# Anrufe annehmen, weiterleiten und beenden (Anwendungsberechtigungen)
$graphAppPermissions = @('Calls.Initiate.All', 'Calls.JoinGroupCall.All', 'Calls.AccessMedia.All', 'GroupMember.Read.All', 'User.ReadBasic.All')

function Write-Step($text) { Write-Host "`n== $text ==" -ForegroundColor Cyan }
function Write-Ok($text) { Write-Host "  ✓ $text" -ForegroundColor Green }
function Write-Note($text) { Write-Host "  ! $text" -ForegroundColor Yellow }

$needGraph = -not ($SkipEntra -and $SkipTeams)
$modules = @()
if ($needGraph) { $modules += 'Microsoft.Graph.Authentication' }
if (-not $SkipTeams) { $modules += 'MicrosoftTeams' }
foreach ($m in $modules) {
    if (-not (Get-Module -ListAvailable -Name $m)) {
        throw "Modul $m fehlt: Install-Module $m -Scope CurrentUser"
    }
}
# PnP.PowerShell verträgt sich nicht mit den Graph- und Teams-Modulen in derselben Sitzung
# (Absturz beim Laden der Bibliotheken). Die Tenant-Eigenschaften laufen deshalb separat.
if ($AppCatalogUrl -and $needGraph) {
    throw 'Tenant-Eigenschaften (-AppCatalogUrl, -BotUrl) bitte in einer neuen PowerShell-Sitzung separat mit -SkipEntra -SkipTeams setzen.'
}

if ($needGraph) {
    Connect-MgGraph -Scopes 'Application.ReadWrite.All', 'AppRoleAssignment.ReadWrite.All', 'User.ReadWrite.All', 'Organization.Read.All' -NoWelcome
    $tenantId = (Get-MgContext).TenantId
}

if (-not $SkipEntra) {
    Write-Step 'App-Registrierung'
    $app = (Invoke-MgGraphRequest GET "v1.0/applications?`$filter=appId eq '$ClientId'").value | Select-Object -First 1
    if (-not $app) { throw "App-Registrierung $ClientId nicht gefunden" }

    $patch = @{}
    if ($app.identifierUris -notcontains "api://$ClientId") {
        $patch.identifierUris = @($app.identifierUris + "api://$ClientId")
    }
    $scopes = @($app.api.oauth2PermissionScopes)
    if (-not ($scopes | Where-Object value -eq 'access')) {
        $scopes += @{
            id                      = [guid]::NewGuid().ToString()
            value                   = 'access'
            type                    = 'User'
            isEnabled               = $true
            adminConsentDisplayName = 'Vermittlung bedienen'
            adminConsentDescription = 'Erlaubt der Konsole, die Vermittlung im Namen des Benutzers zu bedienen.'
            userConsentDisplayName  = 'Vermittlung bedienen'
            userConsentDescription  = 'Die Konsole darf die Vermittlung in Ihrem Namen bedienen.'
        }
        $patch.api = @{ oauth2PermissionScopes = $scopes; requestedAccessTokenVersion = 2 }
    }
    $roles = @($app.appRoles)
    if (-not ($roles | Where-Object value -eq $roleValue)) {
        $roles += @{
            id                 = [guid]::NewGuid().ToString()
            value              = $roleValue
            displayName        = 'Vermittler'
            description        = 'Darf Anrufe der Vermittlung annehmen und weiterleiten.'
            allowedMemberTypes = @('User')
            isEnabled          = $true
        }
        $patch.appRoles = $roles
    }
    if (-not ($roles | Where-Object value -eq $adminRoleValue)) {
        $roles += @{
            id                 = [guid]::NewGuid().ToString()
            value              = $adminRoleValue
            displayName        = 'Vermittlung verwalten'
            description        = 'Darf vermitteln und die Einstellungen (Öffnungszeiten, Ansagen, Überlauf) ändern.'
            allowedMemberTypes = @('User')
            isEnabled          = $true
        }
        $patch.appRoles = $roles
    }
    if ($patch.Count) {
        Invoke-MgGraphRequest PATCH "v1.0/applications/$($app.id)" -Body ($patch | ConvertTo-Json -Depth 6) -ContentType 'application/json'
        Write-Ok 'API-Scope «access» und App-Rolle ergänzt'
    } else {
        Write-Ok 'API-Scope und App-Rolle vorhanden'
    }
    if (@($app.keyCredentials).Count -eq 0) {
        Write-Note 'Noch kein Zertifikat hochgeladen: secrets/cert.pem vom Server unter «Zertifikate & Geheimnisse» hochladen.'
    }
    if (@($app.passwordCredentials).Count -gt 0) {
        Write-Note 'Die App hat ein Client-Secret. Der Bot braucht keines: bitte in Entra ID löschen.'
    }

    $sp = (Invoke-MgGraphRequest GET "v1.0/servicePrincipals?`$filter=appId eq '$ClientId'").value | Select-Object -First 1
    if (-not $sp) {
        $sp = Invoke-MgGraphRequest POST 'v1.0/servicePrincipals' -Body (@{ appId = $ClientId } | ConvertTo-Json) -ContentType 'application/json'
        Write-Ok 'Dienstprinzipal angelegt'
    }

    Write-Step 'Graph-Berechtigungen (Admin-Zustimmung)'
    $graphSp = (Invoke-MgGraphRequest GET "v1.0/servicePrincipals?`$filter=appId eq '00000003-0000-0000-c000-000000000000'").value[0]
    $have = (Invoke-MgGraphRequest GET "v1.0/servicePrincipals/$($sp.id)/appRoleAssignments").value
    foreach ($perm in $graphAppPermissions) {
        $role = $graphSp.appRoles | Where-Object { $_.value -eq $perm }
        if ($have | Where-Object { $_.appRoleId -eq $role.id }) {
            Write-Ok "$perm vorhanden"
            continue
        }
        $body = @{ principalId = $sp.id; resourceId = $graphSp.id; appRoleId = $role.id } | ConvertTo-Json
        Invoke-MgGraphRequest POST "v1.0/servicePrincipals/$($graphSp.id)/appRoleAssignedTo" -Body $body -ContentType 'application/json' | Out-Null
        Write-Ok "$perm erteilt"
    }

    $app = Invoke-MgGraphRequest GET "v1.0/applications/$($app.id)"
    foreach ($pair in @(@($OperatorGroupId, $roleValue), @($AdminGroupId, $adminRoleValue))) {
        $groupId, $value = $pair
        if (-not $groupId) { continue }
        Write-Step "Rolle $value der Gruppe zuweisen"
        $roleId = ($app.appRoles | Where-Object value -eq $value).id
        $assigned = (Invoke-MgGraphRequest GET "v1.0/servicePrincipals/$($sp.id)/appRoleAssignedTo").value |
            Where-Object { $_.principalId -eq $groupId -and $_.appRoleId -eq $roleId }
        if ($assigned) {
            Write-Ok 'bereits zugewiesen'
        } else {
            $body = @{ principalId = $groupId; resourceId = $sp.id; appRoleId = $roleId } | ConvertTo-Json
            Invoke-MgGraphRequest POST "v1.0/servicePrincipals/$($sp.id)/appRoleAssignedTo" -Body $body -ContentType 'application/json' | Out-Null
            Write-Ok 'zugewiesen'
        }
    }
}

if (-not $SkipTeams) {
    Write-Step 'Ressourcenkonto'
    Connect-MicrosoftTeams | Out-Null
    $inst = Get-CsOnlineApplicationInstance -Identity $ResourceAccountUpn -ErrorAction SilentlyContinue
    if (-not $inst) {
        $inst = New-CsOnlineApplicationInstance -UserPrincipalName $ResourceAccountUpn -ApplicationId $ClientId -DisplayName $DisplayName
        Write-Ok "angelegt: $ResourceAccountUpn"
    } elseif ($inst.ApplicationId -ne $ClientId) {
        Set-CsOnlineApplicationInstance -Identity $ResourceAccountUpn -ApplicationId $ClientId | Out-Null
        Write-Ok 'mit der App verknüpft'
    } else {
        Write-Ok 'vorhanden und verknüpft'
    }
    Sync-CsOnlineApplicationInstance -ObjectId $inst.ObjectId -ApplicationId $ClientId
    Write-Ok 'mit der App synchronisiert'

    Write-Step 'Lizenz «Teams Phone Resource Account»'
    # Ein frisch angelegtes Ressourcenkonto erscheint erst nach einiger Zeit in Entra ID.
    $user = $null
    for ($i = 1; $i -le 20 -and -not $user; $i++) {
        try {
            $user = Invoke-MgGraphRequest GET "v1.0/users/$($inst.ObjectId)?`$select=id,usageLocation,assignedLicenses"
        } catch {
            if ($i -eq 1) { Write-Host '  … warte, bis das Konto in Entra ID sichtbar ist (bis 5 Minuten)' }
            Start-Sleep -Seconds 15
        }
    }
    if (-not $user) { throw "Konto $ResourceAccountUpn ist in Entra ID noch nicht sichtbar. In einigen Minuten erneut ausführen." }
    if ($user.usageLocation -ne $UsageLocation) {
        Invoke-MgGraphRequest PATCH "v1.0/users/$($user.id)" -Body (@{ usageLocation = $UsageLocation } | ConvertTo-Json) -ContentType 'application/json'
    }
    $sku = (Invoke-MgGraphRequest GET 'v1.0/subscribedSkus').value | Where-Object skuPartNumber -eq 'PHONESYSTEM_VIRTUALUSER' | Select-Object -First 1
    if (-not $sku) {
        Write-Note 'Lizenz «Microsoft Teams Phone Resource Account» (kostenlos) zuerst im Microsoft 365 Admin Center beziehen, dann erneut ausführen.'
    } elseif ($user.assignedLicenses.skuId -contains $sku.skuId) {
        Write-Ok 'zugewiesen'
    } else {
        $body = @{ addLicenses = @(@{ skuId = $sku.skuId }); removeLicenses = @() } | ConvertTo-Json -Depth 4
        Invoke-MgGraphRequest POST "v1.0/users/$($user.id)/assignLicense" -Body $body -ContentType 'application/json' | Out-Null
        Write-Ok 'zugewiesen (Teams braucht danach oft einige Minuten)'
    }

    if ($PhoneNumber) {
        Write-Step "Nummer $PhoneNumber"
        try {
            Set-CsPhoneNumberAssignment -Identity $ResourceAccountUpn -PhoneNumber $PhoneNumber -PhoneNumberType DirectRouting -ErrorAction Stop
            Write-Ok 'zugewiesen'
        } catch {
            Write-Note "Zuweisung noch nicht möglich ($($_.Exception.Message)). Meist fehlt die Lizenz noch: in 15 Minuten erneut ausführen."
        }
        if ($VoiceRoutingPolicy) {
            Grant-CsOnlineVoiceRoutingPolicy -Identity $ResourceAccountUpn -PolicyName $VoiceRoutingPolicy -ErrorAction Stop
            Write-Ok "Voice-Routing-Richtlinie «$VoiceRoutingPolicy»"
        }
    }
}

if ($AppCatalogUrl -and $BotUrl) {
    Write-Step 'Tenant-Eigenschaften für die Teams-App'
    if (-not (Get-Module -ListAvailable -Name PnP.PowerShell)) { throw 'Modul PnP.PowerShell fehlt' }
    if (-not $PnPClientId) { throw '-PnPClientId (eigene PnP-App-Registrierung) angeben' }
    Connect-PnPOnline -Url $AppCatalogUrl -ClientId $PnPClientId -Interactive
    Set-PnPStorageEntity -Key VermittlungBotUrl -Value $BotUrl.TrimEnd('/') -Description 'Adresse des Vermittlungs-Bots' -Scope Tenant
    Set-PnPStorageEntity -Key VermittlungApiResource -Value "api://$ClientId" -Description 'API der Vermittlung' -Scope Tenant
    Write-Ok 'VermittlungBotUrl und VermittlungApiResource gesetzt'
}

Write-Step 'Noch von Hand'
Write-Host '  - Azure Bot mit Teams-Kanal und Anrufen anlegen (README, Abschnitt «Azure Bot»).'
Write-Host '  - Paket spfx-teams-attendant.sppkg im App-Katalog hochladen und die API-Berechtigungen'
Write-Host '    im SharePoint Admin Center genehmigen (Graph und «Vermittlung / access»).'
Write-Host '  - teams/TeamsSPFxApp.zip im Teams Admin Center hochladen und den Vermittlern zuweisen.'
if ($tenantId) { Write-Host "  - Tenant: $tenantId" }
