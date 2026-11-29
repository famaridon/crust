#!/bin/bash
# Balayage des programmes four RFZ7970IN-E — start/lecture/stop par paire Selettore:Program
IP=192.168.2.11
KEY=0000000000000000
cd ~/four
TOOLS=tools/simplyfi.py

parse() { echo "$1" | python3 -c "
import sys,json
try:
    d=json.load(sys.stdin)['statusForno']
    print(f\"SS={d['StartStop']} Sel={d['Selettore']} Prog={d['Program']} TempSet={d['TempSet']} TempRead={d['TempRead']}\")
except Exception as e:
    print('ERR',e)
"; }

read_status() {
  for i in 1 2 3; do
    out=$(python3 $TOOLS $IP read $KEY 2>/dev/null)
    if [ -n "$out" ]; then parse "$out"; return 0; fi
    sleep 20
  done
  echo "ERR-no-read"
}

send() { python3 $TOOLS $IP write $KEY "$1" >/dev/null 2>&1; }

for pair in 1:2 2:3 4:10 4:17 5:5 6:6 7:8 8:18; do
  S=${pair%%:*}; P=${pair##*:}
  send "Write=1&Selettore=$S&Program=$P&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1"
  sleep 15
  st=$(read_status)
  echo "S$S/P$P -> $st"
  case "$st" in
    "SS=1 "*) send "Write=1&StartStop=0"; sleep 15; echo "   stopped -> $(read_status)";;
  esac
done
echo "SWEEP DONE"
sleep 10
echo "final: $(read_status)"
