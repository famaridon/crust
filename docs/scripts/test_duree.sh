#!/bin/bash
# Test durée : start S3/P7 avec TimeProgr=2, poller jusqu'à arrêt spontané (SS=0)
IP=192.168.2.11
KEY=0000000000000000
cd ~/four
T0=$(date +%s)
python3 tools/simplyfi.py $IP write $KEY 'Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=2&RecipeId=NULL&RecipeStep=0&StartStop=1' >/dev/null 2>&1
echo "T0 start TimeProgr=2 à $(date +%H:%M:%S)"
for i in $(seq 1 40); do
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
    case "$line" in "SS=0"*) echo "ARRET spontane apres $(( $(date +%s) - T0 ))s"; break;; esac
  fi
done
echo "TEST DUREE DONE"
