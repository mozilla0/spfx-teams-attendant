#!/usr/bin/env bash
# Einrichtung des Vermittlungs-Bots auf dem Server.
# - legt .env an (Fragen), erzeugt das Zertifikat für Entra ID und startet den Container
# - der private Schlüssel bleibt auf dem Server (secrets/entra.pem, chmod 600)
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$DIR"

ask() {
  local var="$1" text="$2" def="${3:-}" val
  read -r -p "$text${def:+ [$def]}: " val
  printf -v "$var" '%s' "${val:-$def}"
}

guid='^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'

if [ ! -f .env ]; then
  echo "== Konfiguration =="
  ask TENANT "Tenant-ID"
  [[ "$TENANT" =~ $guid ]] || { echo "Tenant-ID ist keine GUID"; exit 1; }
  ask CLIENT "Anwendungs-ID der App-Registrierung"
  [[ "$CLIENT" =~ $guid ]] || { echo "Anwendungs-ID ist keine GUID"; exit 1; }
  ask URL "Öffentliche Adresse des Bots" "https://vermittlung.example.ch"
  [[ "$URL" == https://* ]] || { echo "Adresse muss mit https:// beginnen"; exit 1; }
  ask ORIGIN "SharePoint-Adresse des Tenants" "https://contoso.sharepoint.com"
  ask QUEUE "Name der Warteschlange" "Zentrale"
  sed -e "s#^ENTRA_TENANT_ID=.*#ENTRA_TENANT_ID=$TENANT#" \
      -e "s#^ENTRA_CLIENT_ID=.*#ENTRA_CLIENT_ID=$CLIENT#" \
      -e "s#^PUBLIC_URL=.*#PUBLIC_URL=$URL#" \
      -e "s#^CORS_ORIGINS=.*#CORS_ORIGINS=$ORIGIN#" \
      -e "s#^QUEUE_NAME=.*#QUEUE_NAME=$QUEUE#" \
      .env.example > .env
  chmod 600 .env
  echo ".env angelegt – weitere Einstellungen (Öffnungszeiten, Überlauf) dort anpassen."
fi

if grep -qiE '^(ENTRA_)?CLIENT_SECRET=' .env; then
  echo "In .env steht ein Client-Secret. Das ist nicht erlaubt: Zeile entfernen und das Secret in Entra ID löschen."
  exit 1
fi

mkdir -p secrets prompts data
chmod 700 secrets
# Container-Benutzer «nonroot» (UID 65532) schreibt Einstellungen und Ansagen
chown 65532:65532 data 2>/dev/null || true
if [ ! -f secrets/entra.pem ]; then
  echo "== Zertifikat für Entra ID erzeugen (RSA 3072, 2 Jahre) =="
  openssl req -x509 -newkey rsa:3072 -sha256 -days 730 -nodes \
    -subj "/CN=Vermittlung" -keyout secrets/key.pem -out secrets/cert.pem 2>/dev/null
  cat secrets/cert.pem secrets/key.pem > secrets/entra.pem
  rm -f secrets/key.pem
  # Container-Benutzer «nonroot» (UID 65532) muss lesen können
  chown 65532:65532 secrets/entra.pem 2>/dev/null || true
  chmod 600 secrets/entra.pem
fi
echo
echo "Öffentliches Zertifikat für die App-Registrierung (Zertifikate & Geheimnisse → Zertifikat hochladen):"
echo "  $DIR/secrets/cert.pem"
openssl x509 -in secrets/cert.pem -noout -fingerprint -sha1 -enddate | sed 's/^/  /'
echo
read -r -p "Zertifikat in Entra ID hochgeladen? Dann Enter zum Starten." _

docker compose pull
docker compose up -d
sleep 3
port=$(grep -oP '^BOT_PORT=\K\d+' .env || echo 8085)
curl -fsS "http://127.0.0.1:${port}/health" && echo && echo "Bot läuft."
