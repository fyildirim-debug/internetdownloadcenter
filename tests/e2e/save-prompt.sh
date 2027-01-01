#!/bin/bash
# Chrome'un "her dosyanın kaydedileceği yeri sor" ayarı açıkken çift pencere açılmadığını dener.
#   cargo build -p internet-download-center -p idc-host --features internet-download-center/custom-protocol
#   node extension/build.mjs && tests/e2e/save-prompt.sh
# Firefox için: FIREFOX=/yol/firefox tests/e2e/save-prompt.sh
# Chrome Web Mağazası paketi için: TEST=store.cjs tests/e2e/save-prompt.sh (yt-dlp PATH'te olmalı)
set -e
T=$(cd "$(dirname "$0")"; pwd); ROOT=$(cd "$T/../.."; pwd)
export WORK=${WORK:-$(mktemp -d)} ROOT T
export HOME=$WORK/home XDG_CONFIG_HOME=$WORK/home/.config XDG_DATA_HOME=$WORK/home/.local/share DISPLAY=:${D:-93} no_proxy=127.0.0.1 LC_ALL=C.UTF-8 NO_AT_BRIDGE=1
mkdir -p "$HOME/Downloads" "$HOME/.config/internet-download-center" "$HOME/.config/chromium/NativeMessagingHosts"
cat > "$HOME/.config/internet-download-center/settings.json" <<JSON
{"firstRunDone": true, "language": "tr", "defaultSaveDir": "$HOME/Downloads", "general": {"checkUpdates": false}, "media": {"autoUpdateTools": false},
 "downloads": {"showFileInfoDialog": false, "progressDialog": "none", "showCompleteDialog": false}}
JSON
cat > "$HOME/.config/chromium/NativeMessagingHosts/com.furkanyildirim.idc.json" <<JSON
{"name":"com.furkanyildirim.idc","description":"IDC","path":"$ROOT/target/debug/idc-host","type":"stdio","allowed_origins":["chrome-extension://khmbnekbmjoegchdepkfehmenkbfmbpd/"]}
JSON
node "$T/server.cjs" > "$WORK/server.log" 2>&1 & SRV=$!
Xvfb $DISPLAY -screen 0 1280x800x24 >/dev/null 2>&1 & XV=$!
trap 'kill $SRV $XV 2>/dev/null || true' EXIT
sleep 1
dbus-run-session -- bash -c '
  xfwm4 --compositor=off >/dev/null 2>&1 & WM=$!
  "$ROOT/target/debug/internet-download-center" --background > "$WORK/app.log" 2>&1 & APP=$!
  sleep 3; R=0
  if [ -n "$FIREFOX" ]; then python3 "$T/firefox-prompt.py" || R=$?; else node "$T/${TEST:-save-prompt.cjs}" || R=$?; fi
  kill $APP $WM 2>/dev/null; exit $R
' 2> "$WORK/oturum.log"
