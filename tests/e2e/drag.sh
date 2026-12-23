#!/bin/bash
# "İndirme tamamlandı" penceresinden dosya yöneticisine sürükleyerek taşıma testi (Linux, X11).
# Gerekenler: Xvfb, xfwm4, thunar, xdotool ve custom-protocol ile derlenmiş uygulama.
#   tests/e2e/drag.sh            → Türkçe adlı dosya indirilir, Thunar penceresine sürüklenir
set -e
ROOT=$(cd "$(dirname "$0")/../.."; pwd)
WORK=${WORK:-$(mktemp -d)}
D=${D:-92}
export HOME=$WORK/home XDG_CONFIG_HOME=$WORK/home/.config XDG_DATA_HOME=$WORK/home/.local/share XDG_CACHE_HOME=$WORK/home/.cache
export DISPLAY=:$D GDK_BACKEND=x11 LC_ALL=C.UTF-8 no_proxy=127.0.0.1 NO_AT_BRIDGE=1
mkdir -p "$HOME/Downloads" "$HOME/hedef" "$WORK/srv" "$XDG_CONFIG_HOME/internet-download-center"
cat > "$XDG_CONFIG_HOME/internet-download-center/settings.json" <<JSON
{"firstRunDone": true, "defaultSaveDir": "$HOME/Downloads", "language": "tr", "general": {"checkUpdates": false},
 "media": {"autoUpdateTools": false},
 "downloads": {"showFileInfoDialog": false, "progressDialog": "none", "showCompleteDialog": true}}
JSON
NAME="Türkçe dosya ğüş.zip"
head -c 300000 /dev/urandom > "$WORK/srv/$NAME"
PIDS=()
trap 'kill "${PIDS[@]}" 2>/dev/null || true' EXIT
python3 -m http.server 8799 --bind 127.0.0.1 -d "$WORK/srv" >/dev/null 2>&1 & PIDS+=($!)
Xvfb :$D -screen 0 1280x800x24 >/dev/null 2>&1 & PIDS+=($!)
sleep 1
cat > "$WORK/ic.sh" <<'IN'
xfwm4 --compositor=off >/dev/null 2>&1 & A=$!
sleep 1
thunar "$HOME/hedef" >/dev/null 2>&1 & B=$!
"$ROOT/target/debug/internet-download-center" "http://127.0.0.1:8799/T%C3%BCrk%C3%A7e%20dosya%20%C4%9F%C3%BC%C5%9F.zip" > "$WORK/app.log" 2>&1 & C=$!
# Dosya bilgisi penceresinde Enter: indirmeyi başlat.
for i in $(seq 40); do F=$(xdotool search --onlyvisible --name "bilgi" 2>/dev/null | tail -1); [ -n "$F" ] && break; sleep 0.5; done
sleep 1.5; xdotool windowactivate --sync $F key Return
for i in $(seq 40); do W=$(xdotool search --onlyvisible --name "İndirme tamamlandı" 2>/dev/null | tail -1); [ -n "$W" ] && break; sleep 0.5; done
T=$(xdotool search --onlyvisible --class thunar | tail -1)
[ -n "$W" ] && [ -n "$T" ] || { echo "pencere açılmadı"; xwininfo -root -tree | grep '"' ; kill $A $B $C; exit 1; }
xdotool windowmove $W 20 40; xdotool windowmove $T 560 200; xdotool windowsize $T 640 480; sleep 1.5
[ -n "$(which import)" ] && import -window root "$WORK/1-once.png"
eval $(xdotool getwindowgeometry --shell $W); X0=$((X+45)); Y0=$((Y+45))
eval $(xdotool getwindowgeometry --shell $T); X1=$((X+WIDTH*2/3)); Y1=$((Y+HEIGHT*2/3))
# Önce yarıda bırakılan sürükleme (Esc): dosya yerinde kalmalı, pencere çalışmaya devam etmeli.
xdotool mousemove $X0 $Y0; sleep 0.3; xdotool mousedown 1; sleep 0.2
for i in $(seq 1 10); do xdotool mousemove $((X0+i*12)) $((Y0+i*3)); sleep 0.04; done
xdotool key Escape; sleep 0.3; xdotool mouseup 1; sleep 1
[ -n "$(ls "$HOME/hedef")" ] && echo "HATA: vazgeçilen sürükleme dosyayı taşıdı"
# Kendi penceresine bırakma: hiçbir şey olmamalı.
xdotool mousemove $X0 $Y0; sleep 0.3; xdotool mousedown 1; sleep 0.2
for i in $(seq 1 10); do xdotool mousemove $((X0+i*20)) $((Y0+i*12)); sleep 0.04; done
sleep 0.3; xdotool mouseup 1; sleep 1
[ -n "$(which import)" ] && import -window root "$WORK/1b-kendine.png"
xdotool windowactivate $T; sleep 0.5
xdotool mousemove $X0 $Y0; sleep 0.3; xdotool mousedown 1; sleep 0.2
for i in $(seq 1 25); do xdotool mousemove $((X0+(X1-X0)*i/25)) $((Y0+(Y1-Y0)*i/25)); sleep 0.04; done
sleep 0.4
[ -n "$(which import)" ] && import -window root "$WORK/2-surukleme.png"
xdotool mouseup 1; sleep 2.5
[ -n "$(which import)" ] && import -window root "$WORK/3-sonra.png"
# Sürüklemeden sonra düğmeler hâlâ basılabiliyor mu (Kapat).
xdotool mousemove $(($(xwininfo -id $W | awk '/Absolute upper-left X/{print $4}')+430)) $(($(xwininfo -id $W | awk '/Absolute upper-left Y/{print $4}')+241)); sleep 0.2; xdotool click 1; sleep 1
xdotool search --onlyvisible --name "İndirme tamamlandı" >/dev/null 2>&1 && echo "HATA: Kapat düğmesi çalışmadı" || echo "pencere kapandı"
kill $A $B $C 2>/dev/null
IN
export ROOT WORK
dbus-run-session -- bash "$WORK/ic.sh" 2>"$WORK/oturum.log"
echo "--- İndirilenler:"; ls "$HOME/Downloads"; echo "--- hedef:"; ls "$HOME/hedef"
cmp "$WORK/srv/$NAME" "$HOME/hedef/$NAME" && [ ! -e "$HOME/Downloads/$NAME" ] && grep -q '"saveDir": *"'"$HOME/hedef"'"' "$XDG_CONFIG_HOME/internet-download-center/downloads.json" && echo "GEÇTİ: dosya taşındı, kayıt yeni yeri gösteriyor"
