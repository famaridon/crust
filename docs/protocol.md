# Protocole Candy / Rosières simply-Fi — API locale des fours (E-Picurien)

> Document de travail — observations validées sur **Rosières RFZ7970IN-E** (four pyrolyse 68 L, ~2017,
> bandeau 100 % tactile, génération E-Picurien) + ce qui est documenté publiquement pour la famille
> simply-Fi (Candy / Hoover / Rosières, groupe Haier Europe).
>
> Module Wi-Fi : **HF-LPB100** (Shanghai High-Flying Electronics) — *pas* un ESP32.
> MAC observée : `F0:FE:6B:43:57:60` (STA) / `F0:FE:6B:43:57:61` (SoftAP).

---

## 1. Vue d'ensemble

Le module Wi-Fi expose un serveur HTTP sur le port **80** de son IP LAN (donnée par DHCP de la box).
Toute l'API est en **GET**. Deux endpoints principaux :

| Endpoint | Rôle |
|---|---|
| `/http-read.json` | Télémétrie (état de l'appareil) |
| `/http-write.json` | Commandes (start/stop/programme…) |

Paramètre transversal `encrypted` :
- `encrypted=0` : payload en clair dans l'URL (lecture OK ; **écriture → `BAD REQUEST` sur ce four**)
- `encrypted=1` : payload chiffré, passé en `data=<hex majuscule>`

⚠️ Ce module est **capricieux** : espacer les requêtes de 15–25 s, ne jamais spammer.
En cas de blocage (connection refused / réponse vide) : couper le courant 30 s.

---

## 2. Chiffrement XOR

- Clé : **16 caractères alphanumériques**, stockée dans le module à l'appairage.
- `data` = hex (MAJUSCULES) de la chaîne de requête XORée avec la clé répétée :
  ```python
  def xor_hex(msg: str, key: str) -> str:
      return bytes(b ^ ord(key[i % len(key)]) for i, b in enumerate(msg.encode())).hex().upper()
  ```
- Les **réponses** `encrypted=1` reviennent en hex XOR avec la **même clé** :
  `4B12425543405F5E4355120A1263657373756363124D` = `{"response":"SUCCESS"}` avec clé `0000000000000000`
  (car `'0'` = 0x30).
- **Astuce de configuration** : programmer `ENCRYPT_KEY=0000000000000000` à l'appairage
  → toutes les réponses sont trivialement décodables (XOR avec 0x30), sans gestion de clé aléatoire.
- Récupération de clé inconnue : attaque à texte clair connu `{"status` (outil `MelvinGr/CandySimplyFi-tool`).

---

## 3. Appairage / provisionnement Wi-Fi (full local, sans app ni cloud)

1. Four en mode appairage : **EXTRA** (appui long) → **RESET** avec `<`/`>` → **SELECT**.
   → le module ouvre un SoftAP ouvert `WIFIOVEN-<xxxx>` (canal 2,4 GHz ; fenêtre ~5 min).
2. Se connecter au SoftAP (le module est en `192.168.0.1`, le client reçoit `192.168.0.2`).
3. Attendre ~15 s (démarrage du serveur HTTP), puis **un seul** GET :

   ```
   http://192.168.0.1/http-config.json?encrypted=1&data=<hex XOR>
   ```
   payload clair : `NTW_MODE=3&SSID=<ssid>&PASSWORD=<mdp>&ENCRYPT_KEY=<16 car>`
   (`NTW_MODE` : 3 = WPA/WPA2, 2 = WEP, 0 = ouvert ; SSID 2,4 GHz uniquement)
   - clé XOR du payload : **8 derniers caractères du SSID SoftAP répétés ×2**
     (ex. `WIFIOVEN-5760` → `VEN-5760VEN-5760`) — cf. `CandySecurityUtility.calculateEncriptionKeyForConf`.
4. Réponse : `{"response":"SUCCESS"}` **ou socket fermé immédiatement** (= accepté, le module
   redémarre en mode Station) ; il rejoint le réseau en ~40 s.

### Ce qui ne marche PAS (testé)
- `http-config.json?encrypted=0&...` en clair : socket fermé, résultat non confirmé.
- Interface web d'admin du module (port **8080**, `admin`/`admin`, firmware HF-LPB100) :
  les POST affichent « Saved Successfully » mais **ne persistent pas** après reboot —
  le firmware Candy écrase la config HF. Ne pas utiliser.

### Points de vigilance box
- 2,4 GHz uniquement ; WPA2 ; canal ≤ 11 conseillé (vieux modules IoT) ;
  pas de Smart Connect (SSID unique 2,4/5 GHz).

---

## 4. Lecture — `/http-read.json`

```
GET http://<ip>/http-read.json?encrypted=1   →  hex XOR  →  JSON
```

Exemple décodé (four au repos) :
```json
{ "statusForno": {
    "StatoWiFi": "1",            // 1 = connecté (et télécommande active)
    "CodiceErrore": "0",         // code erreur
    "RecipeId": "NULL", "RecipeStep": "0",
    "StartStop": "0",            // 0 = arrêt, 1 = cuisson en cours
    "Pausa": "1",
    "SicurezzaBambini": "0",
    "Selettore": "1", "Program": "1",
    "TempSet": "0",              // consigne, dixièmes de °C (2200 = 220 °C)
    "TempSetRaggiunta": "0",
    "TempRead": "240",           // sonde cavité, dixièmes de °C (garde la dernière valeur à l'arrêt)
    "DelayStart": "0", "TimeProgr": "0", "RemainingTimeProgr": "0",
    "ora": "16", "min": "48", "sec": "0",   // horloge du four
    "FWver": "0", "DoorLock": "0",
    "MeatProbe": "0", "MeatProbeTempSet": "0", "MeatProbeTempRead": "0"
} }
```
- `RemainingTimeProgr = 65535` = idle (observé sur d'autres fours simply-Fi).
- Selon firmware, `Program`/`Selettore` arrivent avec préfixes (`"P1"`/`"S0"`) ou entiers nus — parser défensivement.

---

## 5. Écriture — `/http-write.json`

```
GET http://<ip>/http-write.json?encrypted=1&data=<hex XOR de la trame claire>
```

### Trames validées sur RFZ7970IN-E

| Action | Trame claire |
|---|---|
| **Start cuisson** (convection, 220 °C par défaut) | `Write=1&Selettore=3&Program=7&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1` |
| **Start cuisson à T° custom** (convection 180 °C) ✅ | `Write=1&Selettore=3&Program=7&TempSet=1800&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1` |
| **Start différé** (T+5 min, minutes) ✅ | même trame + `&DelayStart=5` (unité : minute, compte à rebours dans le status) |
| **Durée de cuisson** (2 min) ✅ | `TimeProgr=120` dans la trame de start (unité : **seconde** ; auto-stop vérifié, RemainingTimeProgr reporté) |
| **Changer la T° en pleine cuisson** ✅ | `Write=1&TempSet=2000` (trame courte, TempSet seul) |
| **Pré-régler la T° en idle** (appliquée au prochain start) ✅ | `Write=1&TempSet=1800` puis trame de start **sans** TempSet |
| **Stop** | `Write=1&StartStop=0` |

### TempSet custom — ✅ RÉSOLU (29/11, première démontrée publiquement)

`TempSet` s'écrit en **dixièmes de °C** (`TempSet=1800` = 180 °C) et fonctionne selon 3 modes testés :
1. **Dans la trame de start** (94 caractères, sous la limite d'URL) → le four démarre directement
   à la consigne (vérifié : TempSet=1800 persiste au status, TempRead monte réellement).
2. **Pendant une cuisson**, trame courte `Write=1&TempSet=<val>` seule → la consigne change à chaud.
3. **En idle** : l'écriture est **invisible en lecture** (status affiche `TempSet=0`) mais le latch
   persiste dans le firmware — au prochain start **sans** TempSet dans la trame, le four utilise
   la valeur latchée (1800 au lieu des 2200 par défaut de la convection).
   ⚠️ conséquence : toujours envoyer TempSet explicitement dans la trame de start pour un
   comportement déterministe, sinon une vieille valeur latchée peut ressortir.
- Au **stop**, `TempSet` retombe à 0 en lecture.
- `TempSetRaggiunta` passe à 1 quand la consigne est atteinte (à confirmer sur montée complète).

Détails validés expérimentalement :
- **`encrypted=0` en clair → toujours `{"response":"BAD REQUEST"}`** : écrire uniquement en chiffré.
- **`{"response":"SUCCESS"}` ne prouve rien** : le firmware acquitte tout puis ignore silencieusement
  ce qu'il ne reconnaît pas. → **toujours relire** `/http-read.json` après chaque write.
- **Trames longues (~≥ 120 caractères) → connexion refusée / réponse vide** :
  garder les trames courtes (le serveur HTTP embarqué a une limite d'URL).
- En idle, seuls `TempSet` (invisible mais latché, cf. ci-dessus) sont acceptés ;
  jamais `StartStop`/`TimeProgr`/`Program` seuls : le start n'est accepté que dans une
  **trame complète et reconnue**.

### Mapping programmes (modèle RFZ7970IN-E — ✅ COMPLET, capturé 29/11)

Méthode : modes démarrés manuellement au bandeau (four en mode Read) pendant que la sonde
pollait `statusForno` (log horodaté, copié dans `capture_mapping.log`) — les codes ci-dessous sont la
**vérité terrain de CE firmware** (la table APK Rosières et la référence Candy FCP602XE0
ne correspondent PAS à ce modèle ; ses programmes « par aliment » viennent du cloud).

| Selettore | Picto | Program | Mode (plaque bandeau) | TempSet départ | Remarques |
|---|---|---|---|---|---|
| 2 | <img src="icons/01-eclairage.svg" width="24"> | 2 | Éclairage | — | lampe ; ne met pas StartStop à 1 |
| 3 | <img src="icons/02-viandes-rouges.svg" width="24"> | 7 | Viandes rouges gibiers | 2200 | ✅ validé aussi en remote (start/stop/TempSet custom) |
| 4 | <img src="icons/03-viandes-blanches.svg" width="24"> | 9 | Viandes blanches poissons | 2100 | ✅ validé en remote (start + stop) |
| 5 | <img src="icons/04-patisserie-legumes.svg" width="24"> | 24 | Pâtisserie légumes | 1800 | ✅ validé en remote (start + stop) |
| 6 | <img src="icons/05-tartes-quiches.svg" width="24"> | 5 | Tartes quiches | 2100 | |
| 7 | <img src="icons/06-grill.svg" width="24"> | 16 | Grill | 30 | TempSet = **NIVEAU ×10** (30 = niveau 3 ; tester 10/20/40/50) — confirmé par l'APK (`temperatureSteps` + ×10 dans `getParameterString`) |
| 8 | <img src="icons/07-grillees-epaisses.svg" width="24"> | 18 | Pièces grillées épaisses | 2000 | |
| 9 | <img src="icons/08-broche.svg" width="24"> | 19 | Pièces à la broche | 50 | TempSet = **NIVEAU ×10** (50 = niveau 5 ; les 5 variantes tournebroche d'un modèle APK partagent le même P, seule la « température »=niveau change) |
| 10 | <img src="icons/09-volumineuses.svg" width="24"> | 20 | Pièces volumineuses | 2200 | |
| 11 | <img src="icons/10-nettoyage.svg" width="24"> | 23 | Nettoyage (pyrolyse) | 4300 | T° fixe 430 °C ; **⚠️ démarre dès la sélection au bandeau** (StartStop=1 immédiat) — ne pas sélectionner à la légère ; stop remote OK tant que DoorLock=0 |
| 12 | <img src="icons/11-decongelation.svg" width="24"> | 11 | Décongélation | 400 | 40 °C |

Comportements annexes :
- `Program=1` avec `Selettore=3` → relance le dernier programme (Prog=7) : Program=1 = « start dernier contexte ».
- Toute autre paire (Selettore, Program) est **rejetée silencieusement** (SUCCESS mais rien).
- À l'idle le status revient à Sel=1 Prog=1 (off) ; après lampe : Sel=2 Prog=2.

Références NON applicables à ce modèle (gardées pour comparaison) :
- Candy FCP602XE0 : P1/S0=Idle, P2/S1=Lampe, P3/S2=Décongélation, P7/S3=Convection,
  P17/S4=Cook Light, P5/S5=Sole, P6/S6=Conventionnel, P8/S7=Grill, P18/S8=Pizza.
- Table APK Rosières v2.9.1 (`/tmp/apkdig/`) : S2/P9 décong., S3/P14 maintien, S4/P4 conv. nat.,
  S5/P6 pulsée, S6/P3 sole+vent., S7/P11 grill, S8/P13 tournebroche, S9/P10 pyro — rejetées par ce firmware.

### Champs d'écriture — liste close (vérifiée dans le smali de l'APK, `getParameterString`)
`Selettore`, `Program`, `TempSet` (×10 ; **ou NIVEAU ×10** pour les modes à niveaux : grill,
tournebroche), `TimeProgr` (secondes chez nous), `DelayStart` (minutes), `RecipeId`,
`RecipeStep`, `StartStop` — + `ora`/`min`/`sec` (horloge) envoyés seulement si `DelayStart>0`.
Stop = `StartStop=0` (ajouter `&RecipeId=NULL&RecipeStep=0` pour une recette).
Tout le reste (`MeatProbe*`, `Pausa`, `DoorLock`, `SicurezzaBambini`…) est en **lecture seule**.
Les champs `PrL`/`StL`/`TL`/`TmpLow`/`SL`/`DSL` sont les alias du double-cavité — hors sujet ici.

### Programmes cachés
Le catalogue complet (ECO, PIZZA, MEAT, FISH, VEGETABLES, PAELLA, MASTERBAKE, MULTILEVEL,
SUPERGRILL, HYDROEASY, LEAVENING, LOW_TEMPERATURE_COOKING, COOK_LIGHT, tournebroche 1-5,
et un mode diagnostic `OV_PROG_CALIBRATION`) est **téléchargé du cloud à l'appairage** —
le code `Program` est propre à chaque modèle et introuvable dans l'APK. Cloud mort =
les seuls modes accessibles sont ceux de la plaque du bandeau (les 11 ci-dessus).
`Selettore` = position physique (cohérente inter-modèles) ; `Program` = code interne cloud.

### Non résolu (à ce jour, par personne dans la communauté)
- ~~Départ différé~~ → **RÉSOLU 29/11** : `DelayStart=<minutes>` (unité = **minute**,
  vérifié : DelayStart=5 → démarrage à T+279 s, compte à rebours visible dans le champ
  `DelayStart` du status 5→4→3→2→1, puis `StartStop=1` et `DelayStart` retombe à 0).
  À inclure dans la trame de start ; annulable par `Write=1&StartStop=0`.
- ~~Durée de cuisson~~ → **RÉSOLU 29/11 : `TimeProgr` en SECONDES** (l'unité dépend du
  firmware selon l'APK — `FWver=0` chez nous = branche « secondes »). Vérifié :
  `TimeProgr=120` → auto-stop spontané à T+83 s, `TimeProgr`/`RemainingTimeProgr`
  correctement reportés en lecture (120/60) pendant la cuisson.
  ⚠️ Les valeurs courtes (< ~60 s ?) sont ignorées silencieusement (TimeProgr=30 et 2
  n'ont jamais déclenché d'auto-stop). Pendant la cuisson lancée en « minutes », les
  champs restaient à 0 : la durée n'était simplement pas acceptée.
  Source : `CandyOvenCommand.getParameterString()` dans l'APK — `TimeProgr` envoyé
  toujours (durée 0 → défaut 18000 s = 5 h) ; branche minutes seulement pour
  interfaceType `el0` avec FWver ≥ `004A` / `tad*` / `preco*` / `tft*`.
  `RemainingTimeProgr=65535` (NO_TIME_SET) sur d'autres firmwares.
- Piste décisive : **capturer les trames de l'app officielle** (Rosières E-Picurien / Candy simply-Fi) —
  MITM (le trafic est XORé avec la clé que nous connaissons) ou `adb logcat`.

---

## 6. Modes du bandeau (menu EXTRA → `<`/`>`)

| Mode | Comportement | Icône Wi-Fi |
|---|---|---|
| **Off** | Aucun contrôle app | éteinte |
| **On** | Wi-Fi activé, **l'app contrôle tout** (cuisson impossible au bandeau) ; allumage uniquement par l'app | **fixe** |
| **Reset** | Appairage (5 min) | clignote |
| **Read** | Statuts seulement, aucun contrôle | 1 s on / 3 s off |

Détails notice : après connexion, durée de cuisson par défaut = 5 h (modifiable).
En mode On, on peut éteindre au bandeau mais pas rallumer.

---

## 7. Outils & références

- `auanasgheps/home-assistant-candy` (branche `appliance-manager`) → `tools/appliance_manager.py`
  : provision-softap (chiffré, protocole APK décompilé), wizard, cloud-list/add/remove.
- `bigmoby/home-assistant-candy` → intégration HA + `tools/simplyfi.py`
  (`read/getkey/inspect/remote/stats/write`, clé XOR en argument).
- `ofalvai/home-assistant-candy` → lecture seule (fours supportés ; gère les JSON en clair
  malgré `encrypted=1`, cf. issue #35).
- `dandwhelan/candy-hoover-local` → `PROTOCOL.md` (noms de champs par famille) + `extract_programs.py`.
- Fil HA community « Dishwasher - Candy simply FI - CDI 6015 WiFi » (id 136543),
  posts #112 (méthode dzamlo), #114/#118 (échecs TempSet), #139, #195/#266 (trames four sniffées Craig_McGowan).
- Manuel HF-LPB100 (hi-flying.com) : AT commands, interface web, modes STA/AP.
