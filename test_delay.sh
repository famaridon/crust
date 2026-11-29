#!/bin/bash
# Test DelayStart : armer avec DelayStart=5 et chronométrer le passage SS=1
IP=192.168.2.11
KEY=0000000000000000
cd ~/four
T0=$(date +%s)
python3 tools/simplyfi.py $IP write $KEY 'Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=30&DelayStart=5&RecipeId=NULL&RecipeStep=0&StartStop=1' >/dev/null 2>&1
echo "T0 armé DelayStart=5 à $(date +%H:%M:%S)"
for i in $(seq 1 30); do
  sleep 25
  out=$(python3 tools/simplyfi.py $IP read $KEY 2>/dev/null)
  if [ -n "$out" ]; then
    line=$(echo "$out" | python3 -c "
import sys,json
try:
    d=json.load(sys.stdin)['statusForno']
    print(f\"SS={d['StartStop']} Delay={d['DelayStart']} Remaining={d['RemainingTimeProgr']} TempRead={d['TempRead']}\")
except: print('ERR')
")
    echo "$(date +%H:%M:%S) +$(( $(date +%s) - T0 ))s $line"
    case "$line" in "SS=1"*) echo "DEMARRAGE apres $(( $(date +%s) - T0 ))s"; break;; esac
  fi
done
echo "TEST DELAY DONE"
