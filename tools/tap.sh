#!/bin/bash
S="${S:-127.0.0.1:5565}"
A="timeout 30 adb -s $S"
$A shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1
sleep 1
b=$($A shell cat /sdcard/ui.xml | grep -oE "text=\"$1\"[^>]*bounds=\"\[[0-9]+,[0-9]+\]\[[0-9]+,[0-9]+\]\"" | head -1 | grep -oE '\[[0-9]+,[0-9]+\]\[[0-9]+,[0-9]+\]')
[ -z "$b" ] && { echo "not found: $1"; exit 1; }
read x1 y1 x2 y2 <<< $(echo "$b" | tr -d '[]' | tr ',' ' ')
$A shell input tap $(( (x1 + x2) / 2 )) $(( (y1 + y2) / 2 ))
echo "tapped $1"
