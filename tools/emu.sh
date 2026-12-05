#!/bin/bash
set -uo pipefail
VER="${2:-14}"
NAME="kfil$VER"
PORT=$((5560 + VER - 9))
SERIAL="127.0.0.1:$PORT"
DATA="/data/redroid/$NAME"
case "${1:-}" in
  start)
    grep -q binder /proc/filesystems || sudo modprobe binder_linux devices="binder,hwbinder,vndbinder"
    if sudo docker inspect "$NAME" >/dev/null 2>&1; then
      sudo docker start "$NAME" >/dev/null
    else
      sudo mkdir -p "$DATA"
      sudo docker run -d --name "$NAME" --privileged --cpus=1 --memory=2g -v "$DATA":/data \
        -p 127.0.0.1:$PORT:5555 "redroid/redroid:$VER.0.0-latest" androidboot.redroid_gpu_mode=guest \
        androidboot.redroid_width=720 androidboot.redroid_height=1440 androidboot.redroid_dpi=320 androidboot.use_memfd=1 >/dev/null
    fi
    ok=0
    for _ in $(seq 90); do
      [ "$(sudo docker exec "$NAME" getprop sys.boot_completed 2>/dev/null)" = "1" ] && { ok=1; break; }
      sleep 2
    done
    for i in $(seq 30); do pgrep -x lmkd >/dev/null && break; sleep 1; done
    for p in $(pgrep -x lmkd); do sudo chrt -o -p 0 $p; done
    sudo sysctl -qw kernel.modprobe=/sbin/modprobe
    if [ $ok != 1 ]; then
      sudo docker kill "$NAME" >/dev/null
      echo "boot failed, killed"; exit 1
    fi
    timeout 10 adb connect "$SERIAL" >/dev/null
    timeout 10 adb -s "$SERIAL" root >/dev/null 2>&1; sleep 2; timeout 10 adb connect "$SERIAL" >/dev/null
    ps -eo pid,cls,comm | awk '$3=="lmkd"'
    echo "up $SERIAL"
    ;;
  stop)
    sudo docker stop -t 20 "$NAME" >/dev/null
    sudo sysctl -qw kernel.modprobe=/sbin/modprobe
    echo stopped
    ;;
  serial) echo "$SERIAL" ;;
  *) echo "emu.sh start|stop|serial [9..15]"; exit 2 ;;
esac
