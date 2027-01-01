#!/bin/bash
# Abre Plume en este Mac (mac) o en un iPhone simulado (sim), hace lo que dice su guion y deja las fotos en apple/out/fotos.
set -u; cd "$(dirname "$0")/.."; que=$1; F=$PWD/out/fotos; rm -rf "$F"; mkdir -p "$F"; sed "s|@|$F|" "prueba/$que.txt" > "$F/guion.txt"
(cd .. && exec python3 -m http.server 8765 --bind 127.0.0.1 > /dev/null 2>&1) & web=$!; trap 'kill $web 2>/dev/null' EXIT
if [ "$que" = mac ]; then
  curl -sv -m 10 -o /dev/null https://example.org/ 2>&1 | grep -E '^\*|^< HTTP' | head -20 > "$F/registro.txt"
  NAV_GUION=$F/guion.txt NAV_CARPETA=$F/casa NAV_MUDO=1 out/mac/Plume.app/Contents/MacOS/Plume > "$F/dicho.txt" 2>&1 & p=$!
  sleep 12; screencapture -x "$F/pantalla.png"; ps -axo pid,ppid,rss,command | grep -i "[P]lume.app" > "$F/memoria.txt"
  for i in $(seq 240); do kill -0 $p 2>/dev/null || break; sleep 1; done; kill $p 2>/dev/null && echo "no ha acabado a tiempo" >> "$F/dicho.txt"; wait $p; echo "fin $?" >> "$F/dicho.txt"
  log show --last 5m --style compact --predicate 'eventMessage CONTAINS "Sandbox" AND (eventMessage CONTAINS "Plume" OR eventMessage CONTAINS "nido")' 2>/dev/null | cut -c1-260 | tail -60 > "$F/cajas.txt"
else
  id=$(xcrun simctl list devices available | grep -oE "iPhone 1[67][^(]*\([0-9A-F-]{36}\)" | head -1 | grep -oE "[0-9A-F-]{36}"); xcrun simctl boot "$id"; xcrun simctl bootstatus "$id" > /dev/null; xcrun simctl install "$id" out/sim/Plume.app
  # recién encendido va tan cargado que ni él mismo abre una web: hasta que pueda, dos veces seguidas
  xcrun -sdk iphonesimulator swiftc -target "$(uname -m)-apple-ios17.0-simulator" prueba/testigo.swift -o out/testigo; bien=0
  for i in $(seq 40); do if xcrun simctl spawn "$id" "$PWD/out/testigo"; then bien=$((bien + 1)); else bien=0; fi; [ $bien -ge 2 ] && break; sleep 8; done; uptime
  SIMCTL_CHILD_NAV_GUION=$F/guion.txt SIMCTL_CHILD_NAV_MUDO=1 xcrun simctl launch --stdout="$F/dicho.txt" --stderr="$F/fallos.txt" "$id" io.github.mrtinotano.plume
  for i in $(seq 24); do sleep 8; xcrun simctl io "$id" screenshot "$F/pantalla_$i.png" > /dev/null 2>&1; grep -q "se acabó" "$F/dicho.txt" && break; done
  xcrun simctl spawn "$id" "$PWD/out/testigo"
  xcrun simctl spawn "$id" launchctl list | grep -i plume >> "$F/dicho.txt"
fi
cp ~/Library/Logs/DiagnosticReports/*.ips "$F/" 2>/dev/null; cat "$F/dicho.txt"; head -c 6000 "$F"/*.ips 2>/dev/null; cat "$F/memoria.txt" "$F/cajas.txt" 2>/dev/null; rm -rf "$F/casa"; ls -la "$F"
# una página en blanco pesa 63 kB
[ "$(stat -f %z "$F/3_wikipedia.png")" -gt 120000 ] || { echo "Wikipedia en blanco"; exit 1; }
grep -q "se acabó" "$F/dicho.txt"
