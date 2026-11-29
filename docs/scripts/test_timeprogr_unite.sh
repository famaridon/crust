#!/bin/bash
# Test unité TimeProgr : 120 (=2 min si secondes) puis 300 (=5 min si secondes)
IP=192.168.2.11
KEY=0000000000000000
cd ~/four

poll_until_stop() { # $1=timeout_iterations
  local T0=$(date +%s)
  for i in $(seq 1 $1); do
    sleep 25
    out=$(python3 tools/simplyfi.py $IP read $KEY 2>/dev/null)
    if [ -n "$out" ]; then
      line=$(echo "$out" | python3 -c "
import sys,json
try:
    d=json.load(sys.stdin)['statusForno']
    print(f\"SS={d['StartStop']} TimeProgr={d['TimeProgr']} Remaining={d['RemainingTimeProgr']} TempRead={d['TempRead']}\")
except: print('ERR')
")
      echo "$(date +%H:%M:%S) +$(( $(date +%s) - T0 ))s $line"
      case "$line" in "SS=0"*) echo "ARRET SPONTANE apres $(( $(date +%s) - T0 ))s"; return 0;; esac
    fi
  done
  return 1
}

echo "=== TEST A : TimeProgr=120 (2 min si unité secondes) ==="
python3 tools/simplyfi.py $IP write $KEY 'Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=120&RecipeId=NULL&RecipeStep=0&StartStop=1' >/dev/null 2>&1
echo "T0 $(date +%H:%M:%S)"
if ! poll_until_stop 12; then
  echo "pas d'arret en 5 min -> stop manuel"
  python3 tools/simplyfi.py $IP write $KEY 'Write=1&StartStop=0' >/dev/null 2>&1
  sleep 20
  echo "=== TEST B : TimeProgr=300 (5 min si unité secondes) ==="
  python3 tools/simplyfi.py $IP write $KEY 'Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=300&RecipeId=NULL&RecipeStep=0&StartStop=1' >/dev/null 2>&1
  echo "T0 $(date +%H:%M:%S)"
  if ! poll_until_stop 19; then
    echo "pas d'arret en 8 min -> stop manuel"
    python3 tools/simplyfi.py $IP write $KEY 'Write=1&StartStop=0' >/dev/null 2>&1
    echo "CONCLUSION : TimeProgr ignoré quelle que soit l'unité"
  fi
fi
echo "TEST TIMEPROGR DONE"
sleep 15
echo "final: $(python3 tools/simplyfi.py $IP read $KEY 2>/dev/null | grep -E 'StartStop|TempRead')"
