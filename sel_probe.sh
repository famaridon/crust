#!/bin/bash
# Sonde : poll statusForno toutes les ~18 s, log horodaté des changements Sel/Prog/TempSet/SS
IP=192.168.2.11
KEY=0000000000000000
cd ~/four
LOG=/tmp/sel_probe.log
: > $LOG
last=""
for i in $(seq 1 130); do
  out=$(python3 tools/simplyfi.py $IP read $KEY 2>/dev/null)
  if [ -n "$out" ]; then
    cur=$(echo "$out" | python3 -c "
import sys,json
try:
    d=json.load(sys.stdin)['statusForno']
    print(f\"SS={d['StartStop']} Sel={d['Selettore']} Prog={d['Program']} TempSet={d['TempSet']} TempRead={d['TempRead']}\")
except Exception as e:
    print('ERR')
")
    if [ "$cur" != "$last" ]; then
      echo "$(date +%H:%M:%S) $cur" >> $LOG
      last="$cur"
    fi
  fi
  sleep 18
done
echo "PROBE DONE" >> $LOG
