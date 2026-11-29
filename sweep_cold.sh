#!/bin/bash
# Sweep froid : attendre TempRead < 45 C puis tester les paires Candy-ref + APK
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
  for i in 1 2; do
    out=$(python3 $TOOLS $IP read $KEY 2>/dev/null)
    if [ -n "$out" ]; then parse "$out"; return 0; fi
    sleep 15
  done
  echo "ERR-no-read"
}

send() { python3 $TOOLS $IP write $KEY "$1" >/dev/null 2>&1; }

# --- attente refroidissement ---
while true; do
  st=$(read_status)
  echo "wait: $st"
  t=$(echo "$st" | grep -o 'TempRead=[0-9]*' | cut -d= -f2)
  if [ -n "$t" ] && [ "$t" -lt 450 ]; then break; fi
  sleep 120
done
echo "=== FOUR FROID, DEBUT SWEEP4 ==="

for pair in 1:2 2:3 4:17 5:5 6:6 7:8 8:18 2:9 3:14 4:4 5:6 6:3 7:11 8:13; do
  S=${pair%%:*}; P=${pair##*:}
  send "Write=1&Selettore=$S&Program=$P&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1"
  sleep 15
  st=$(read_status)
  echo "S$S/P$P -> $st"
  case "$st" in
    "SS=1 "*) send "Write=1&StartStop=0"; sleep 15; echo "   stopped -> $(read_status)";;
  esac
done
echo "SWEEP4 DONE"
sleep 10
echo "final: $(read_status)"
