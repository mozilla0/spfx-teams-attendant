#!/usr/bin/env bash
# Betrieb: status | update | rollback | log
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$DIR"
port=$(grep -oP '^BOT_PORT=\K\d+' .env 2>/dev/null || echo 8085)
image=$(grep -oP '^BOT_IMAGE=\K.+' .env 2>/dev/null || echo ghcr.io/mozilla0/spfx-teams-attendant-bot:latest)

health() { curl -fsS --max-time 5 "http://127.0.0.1:${port}/health"; }

case "${1:-status}" in
  status)
    docker compose ps
    health && echo
    ;;
  update)
    if grep -qiE '^(ENTRA_)?CLIENT_SECRET=' .env; then
      echo "Abbruch: In .env steht noch ein Client-Secret. Erst auf Zertifikat umstellen (README)."
      exit 1
    fi
    # Datenverzeichnis für Einstellungen (ab 0.4.0)
    mkdir -p data && chown 65532:65532 data 2>/dev/null || true
    current=$(docker compose images -q bot 2>/dev/null | head -n1 || true)
    [ -n "$current" ] && docker tag "$current" attendant-bot:rollback
    docker compose pull
    docker compose up -d
    for _ in $(seq 1 15); do
      if health >/dev/null 2>&1; then
        echo "Update erfolgreich:"; health; echo; exit 0
      fi
      sleep 2
    done
    echo "Bot antwortet nicht – Rücksprung auf die vorherige Version."
    if [ -n "$current" ]; then
      BOT_IMAGE=attendant-bot:rollback docker compose up -d
    fi
    exit 1
    ;;
  rollback)
    docker image inspect attendant-bot:rollback >/dev/null 2>&1 || { echo "Keine vorherige Version vorhanden."; exit 1; }
    BOT_IMAGE=attendant-bot:rollback docker compose up -d
    echo "Zurück auf die vorherige Version. Mit «$0 update» wieder auf $image."
    ;;
  log)
    docker compose logs --tail "${2:-200}" bot
    ;;
  *)
    echo "Aufruf: $0 status|update|rollback|log [Zeilen]"
    exit 1
    ;;
esac
