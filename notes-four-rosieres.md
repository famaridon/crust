# Four Rosières RFZ7970IN-E — reconnexion WiFi full local : ✅ RÉSOLU

> Consigné le 29/11 (session Vibe). Four reconnecté au WiFi NIGHTHAWK sans l'app ni le cloud.

## Résultat final
- Four reconnecté à NIGHTHAWK, IP DHCP **192.168.2.11**, MAC STA **F0:FE:6B:43:57:60** (AP SoftAP: 43:57:61)
- Push chiffré (protocole APK simply-Fi) via `appliance_manager.py` → `{"response":"SUCCESS"}`
- Télémétrie locale lue : `python3 ~/four/tools/simplyfi.py 192.168.2.11 read 0000000000000000`
  → `statusForno` complet (StatoWiFi=1, TempRead, horloge, programmes…)
- Clé XOR programmée dans le module : `0000000000000000` → télémétrie en clair effectif (XOR 0x30)

## Matériel & environnement
- Machine : laptop, WiFi `wlp1s0` (NIGHTHAWK-5G), LAN 192.168.2.0/24, GW 192.168.2.1
- Clé USB WiFi : Edimax EW-7811Un (RTL8188CUS) = `wlx74da385dff67`, pilotée par nmcli sans sudo
- Module four : **HF-LPB100** (Shanghai High-Flying), AP SoftAP `WIFIOVEN-5760` (ouvert, ch 11), IP 192.168.0.1, DHCP client reçoit 192.168.0.2
- Box : Netgear Nighthawk, SSID 2,4 GHz `NIGHTHAWK` (ch 13, WPA1/WPA2), PSK `<REDACTED>`

## Ce qui marche / ce qui ne marche pas
- ✅ `provision-softap` chiffré : `http://192.168.0.1/http-config.json?encrypted=1&data=<hex XOR>`
  - clé XOR = 8 derniers caractères du SSID SoftAP répétés ×2 → `VEN-5760VEN-5760`
  - payload : `NTW_MODE=3&SSID=NIGHTHAWK&PASSWORD=<REDACTED>&ENCRYPT_KEY=0000000000000000`
  - socket fermé immédiatement = config acceptée, module redémarre en STA (≈40 s pour rejoindre le LAN)
- ❌ `http-config.json` en clair (encrypted=0) : socket fermé, résultat ambigu, jamais confirmé
- ❌ Interface web admin du module (port 8080, `admin`/`admin`) : les POST renvoient "Saved Successfully"
  mais **rien ne persiste** après reboot (le firmware Candy écrase) → voie morte, ne pas réutiliser
- ⚠️ Module capricieux : HTTP intermittent (connection refused / timeout entre requêtes), ping OK en continu.
  Ne pas spammer ; attendre 20–60 s entre appels. Remède si blocage : couper courant 30 s.

## Procédure complète (rejouable)
1. Four : **EXTRA** (appui long) → **RESET** avec `<`/`>` → **SELECT** (mode appairage, fenêtre ~5 min)
2. Clé USB : `nmcli device wifi connect WIFIOVEN-5760 ifname wlx74da385dff67` puis attendre 15 s
3. Push (outil clone de la branche `appliance-manager` de auanasgheps/home-assistant-candy) :
   ```
   python3 tools/appliance_manager.py provision-softap \
     --softap-ssid WIFIOVEN-5760 --target-ssid NIGHTHAWK \
     --target-password <REDACTED> --security 3 --key 0000000000000000
   ```
4. Surveillance LAN : ping sweep puis `ip neigh | grep -i f0:fe:6b` → le four apparaît sous 192.168.2.x
5. Vérif : `curl http://<ip>/http-read.json?encrypted=1` (hex XOR avec la clé) puis
   `python3 tools/simplyfi.py <ip> read 0000000000000000`

## Full Control : ✅ DÉMONTRÉ (start/stop + programme à distance)

### Trames validées sur CE four (chiffré `encrypted=1`, clé `0000000000000000`)
- **Start convection** (220 °C par défaut, vérifié en télémétrie TempSet=2200, montée en temp observée 28→38 °C) :
  `Write=1&Selettore=3&Program=7&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1`
- **Stop** : `Write=1&StartStop=0` → StartStop retombe à 0 ✅
- Envoi via : `python3 simplyfi.py <ip> write 0000000000000000 '<query>'` (GET `/http-write.json?encrypted=1&data=<hex XOR>`)

### Contraintes découvertes
- **`encrypted=0` (clair) → toujours `{"response":"BAD REQUEST"}`** : les writes DOIVENT être chiffrés
- **`SUCCESS` ≠ appliqué** : le firmware acquitte tout et ignore silencieusement les trames non reconnues → toujours relire le status
- **Payloads longs (≥ ~120 car.) → connexion refusée / réponse vide** (limite d'URL du serveur embarqué) → garder les trames courtes
- `TempSet` en dixièmes de °C (TempRead=280 → 28,0 °C) ; seul champ qui latched en idle
- Espacer les requêtes ≥ 15-25 s (le module refuse/charge sinon)
- Mapping programme de CE modèle (diffère par modèle !) : **S3/P7 = convection ✅** ; S7/P8 (grill), S5/P5, S2/P3, S1/P2 testés sans effet
- Mode bandeau requis : menu EXTRA → **On** (icône WiFi fixe) — pas Read (lecture seule) ni Reset

### Pas encore maîtrisé
- Départ différé (DelayStart) : non testé
- TimeProgr reste à 0 en lecture même en cuisson (durée gérée autrement ?)

## TempSet custom : ✅ RÉSOLU (29/11 — première démonstration, jamais faite publiquement)
- **TempSet s'écrit en dixièmes de °C** et marche 3 façons (tous testés sur le four) :
  1. Dans la trame de start : `Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1` → démarre à 180 °C (persiste au status, TempRead monte 58→68→77 °C observés)
  2. Pendant la cuisson, trame courte : `Write=1&TempSet=2000` → consigne changée à chaud ✅
  3. En idle : `Write=1&TempSet=1800` → invisible en lecture (status affiche 0) mais latch persistant ;
     au start SANS TempSet dans la trame, le four utilise la valeur latchée (1800, pas 2200)
- ⚠️ Toujours envoyer TempSet explicitement dans la trame de start (comportement déterministe)
- Au stop, TempSet retombe à 0. `TempSetRaggiunta` = consigne atteinte (à confirmer)
- Consigné dans `~/protocol.md` § 5

## Mapping programmes RFZ7970IN-E : ✅ COMPLET (29/11, capture bandeau mode Read + sonde log horodaté)
S2/P2 éclairage · S3/P7 viandes rouges gibiers 220° · S4/P9 viandes blanches poissons 210° ·
S5/P24 pâtisserie légumes 180° · S6/P5 tartes quiches 210° · S7/P16 grill (niveau 3 ?) ·
S8/P18 pièces grillées épaisses 200° · S9/P19 pièces à la broche (niv 5 ?) ·
S10/P20 pièces volumineuses 220° · S11/P23 pyrolyse 430° (⚠️ démarre dès la sélection au
bandeau, stop OK tant que DoorLock=0) · S12/P11 décongélation 40°
- Program=1 = « relancer dernier programme » ; toute autre paire inconnue = rejet silencieux (SUCCESS quand même)
- Détail complet : `~/protocol.md` § 5

## Programmation d'une cuisson : ✅ TOUT RÉSOLU (29/11)
- **Départ différé** : `DelayStart=<minutes>` dans la trame de start. Unité = MINUTE
  (DelayStart=5 → start à T+279 s ; compte à rebours lisible dans `DelayStart` du status).
  Annulation : `Write=1&StartStop=0`. Après démarrage effectif, DelayStart retombe à 0.
- **Durée** : `TimeProgr=<secondes>` ✅ (TimeProgr=120 → auto-stop spontané T+83 s,
  TimeProgr/RemainingTimeProgr reportés en lecture). Valeurs trop courtes (<60 s ?)
  ignorées silencieusement. Source : APK CandyOvenCommand (unité = secondes pour
  FWver=0 / branche défaut ; minutes seulement pour el0+FWver≥004A / tad*/preco*/tft*).
- Dépassement de consigne observé : ~200 °C pour TempSet=1800 (+20 °C).

## Reste à faire exploration
- ✅ S4/P9 et S5/P24 validés en remote (29/11)
- ✅ DelayStart (minutes) et TimeProgr (ignoré) tranchés (29/11)
- ✅ Pyrolyse S11/P23 capturée (29/11, 430 °C fixe) — mapping 11/11 COMPLET
- Intégration HA (bigmoby) + scripts start/stop avec ce mapping

## Sources
- auanasgheps/home-assistant-candy (branche appliance-manager) : protocole confirmé via APK décompilé
- bigmoby/home-assistant-candy : intégration HA + tools/simplyfi.py (getkey/read/diagnose)
- ofalvai/home-assistant-candy : API locale lecture seule, fours supportés
- Manuel HF-LPB100 (Shanghai High-Flying) : AT commands, interface web, modes STA/AP
