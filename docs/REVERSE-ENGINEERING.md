# Reverse engineering d'un four Candy / Rosières simply-Fi — méthodologie

> Comment on est arrivé au contrôle full local du four **Rosières RFZ7970IN-E** (2025-2026),
> et comment reproduire la démarche sur un autre appareil simply-Fi (Candy, Hoover, Rosières).
> Résultats et référence technique : voir `protocol.md` et `notes-four-rosieres.md`.

## 0. Postulat de départ

- L'app mobile est un rebrand (Rosières E-Picurien = stack Candy simply-Fi, groupe Haier Europe).
- Le module Wi-Fi (ici **HF-LPB100**, Shanghai High-Flying) expose une **API HTTP locale**
  sur le port 80 : `/http-read.json` (télémétrie) et `/http-write.json` (commandes).
- Le chiffrement est un simple **XOR avec une clé de 16 caractères** — pas d'authentification,
  pas de TLS : tout est attaquable sans toucher au cloud.
- Les intégrations Home Assistant existantes sont **lecture seule pour les fours** :
  tout le contrôle doit être découvert soi-même.

## 1. Phase 1 — Reconnexion Wi-Fi sans l'app (voir protocol.md § 3)

1. Mode appairage au bandeau (EXTRA → RESET → SELECT) → SoftAP ouvert `WIFIOVEN-xxxx`.
2. La clé XOR de la trame de config = **8 derniers caractères du SSID SoftAP répétés ×2**
   (découvert dans le code décompilé de l'APK, `CandySecurityUtility.calculateEncriptionKeyForConf`).
3. Push de `NTW_MODE=3&SSID=...&PASSWORD=...&ENCRYPT_KEY=0000000000000000` chiffré sur
   `http://192.168.0.1/http-config.json`.
4. **Astuce clé : `ENCRYPT_KEY=0000000000000000`** → toutes les réponses futures sont XOR 0x30,
   trivialement décodables, et on supprime le problème de gestion de clé aléatoire.

## 2. Phase 2 — Observation passive (lecture)

- Poll `http-read.json` (jamais plus d'une requête / 15-25 s : le module plante sinon).
- Identifier la sémantique des champs : `TempRead`/`TempSet` en dixièmes de °C,
  `StartStop`, `Selettore`/`Program`, `RemainingTimeProgr=65535`=idle, etc.
- Croiser avec les dumps publics (issues ofalvai #9/#35/#309, discussion #279) pour les
  valeurs d'autres firmwares — utile mais **jamais décisif** : chaque modèle diffère.

## 3. Phase 3 — Écriture : méthode générale

1. Partir des trames publiées par la communauté (thread HA 136543, posts #195/#266) comme
   **grammaire candidate**, pas comme vérité : `Write=1&Selettore=<S>&Program=<P>&TimeProgr=<min>&RecipeId=NULL&RecipeStep=0&StartStop=1`.
2. Tester **en chiffré uniquement** (`encrypted=1&data=<hex XOR>` ; le clair renvoie BAD REQUEST).
3. Règle d'or : **`{"response":"SUCCESS"} ne prouve rien** — le firmware acquitte tout puis
   ignore silencieusement. Toujours relire le status après chaque write.
4. Les trames de plus de ~120 caractères sont rejetées (limite d'URL du serveur embarqué).
5. Tester les paramètres un par un pour isoler ce qui « latch » (ici `TempSet` latchait
   en idle alors que `Program`/`StartStop` seuls étaient ignorés).

### Découverte du TempSet (pensé impossible par la communauté)
- Échec documenté public : TempSet dans une trame **invalide** → SUCCESS mais rien.
- Ce qui marchait : TempSet **dans une trame de start valide**, ou seul **pendant** une
  cuisson, ou latché en idle avant un start. Leçon : **tester chaque paramètre en le
  combinant avec une trame déjà validée**, pas seul.

## 4. Phase 4 — Retrouver la liste des programmes (la procédure reproductible)

### 4.1 Sources à épuiser d'abord (rapides, mais souvent fausses pour votre modèle)
1. **Trames sniffées par la communauté** (forum HA, GitHub) — valider une seule paire d'abord ;
   si elle passe, tester les autres. Sur RFZ7970IN-E, une seule correspondait (et encore :
   c'était un programme « aliment », pas une convection).
2. **APK de l'app** (miroirs APKPure/APKFab) :
   - `assets/candy_database.sql` (SQLite malgré l'extension) → tables `programs`,
     `parameters`, `parameters_for_programs` → codes `program_number` / `selector_position`,
     températures par défaut et plages.
   - `baksmali`/`apktool` sur `classes.dex` → classes `CandyOvenStatus`, `CandyOvenCommand`
     : noms exacts des champs d'écriture.
   - ⚠️ Limite constatée : la vraie liste des programmes est **téléchargée du cloud à
     l'appairage** ; la base locale est un fallback qui ne correspond pas forcément
     (2 numérotations sur 3 étaient fausses pour ce four).

### 4.2 Méthode décisive : capture au bandeau (0 risque, 15 min, vérité terrain)

Principe : **les vrais codes sont dans `statusForno` quand une cuisson tourne réellement**.
On fait démarrer chaque mode par le bandeau pendant qu'une sonde logue le status.

1. Basculer le four en mode **Read** (menu EXTRA → icône Wi-Fi → Read → SELECT) :
   le bandeau redevient maître, et la lecture à distance continue de fonctionner.
2. Lancer la sonde (script `docs/scripts/sel_probe.sh` : poll `http-read.json` toutes les ~18 s,
   log horodaté des seuls changements) :
   ```bash
   bash docs/scripts/sel_probe.sh   # log : /tmp/sel_probe.log
   ```
3. Au bandeau, **démarrer chaque mode ~20-30 s puis annuler**, dans l'ordre de la plaque
   du bandeau. Noter la liste des noms dans l'ordre (photographier la plaque !).
4. Corréler le log horodaté avec l'ordre des modes : chaque plage `SS=1 Sel=X Prog=Y
   TempSet=Z` = le code du mode correspondant.
5. **Ne pas tester la pyrolyse / nettoyage** (verrouillage de porte) — son code peut
   rester inconnu ou être déduit d'un test unique très court une fois le four froid.
6. Repasser le four en mode **On** pour rendre les writes possibles.

### 4.3 Validation remote des codes trouvés

Pour chaque paire (S, P) capturée :
```
Start  : Write=1&Selettore=<S>&Program=<P>&TimeProgr=30&RecipeId=NULL&RecipeStep=0&StartStop=1
Stop   : Write=1&StartStop=0
```
- Attendre ≥ 15-25 s entre requêtes ; relire le status après chaque write.
- Faire confirmer l'affichage du bandeau par une personne devant le four (le status
  du module seul ne dit pas ce que le four exécute vraiment — cf. SUCCESS ≠ appliqué).

### 4.4 Si certains modes refusent de démarrer
- Vérifier que le four est en mode **On** (icône fixe) : en Read, les writes sont refusés.
- Certains programmes peuvent être bloqués cavité chaude (à re-tester à froid — cf.
  `docs/scripts/sweep_cold.sh` qui attend `TempRead < 45 °C` avant de balayer).
- `Program=1` = « relancer le dernier programme » sur ce firmware.
- Le balayage exhaustif (`sweep_programs*.sh`) reste utile en dernier recours, mais il
  est bruyant (démarre vraiment les fours) : la capture au bandeau est toujours préférable.

## 5. Outils

| Fichier | Rôle |
|---|---|
| `tools/simplyfi.py` | read/write/stats (bigmoby v2.1.0, copié ici pour survivre à /tmp) |
| `docs/scripts/sel_probe.sh` | sonde de mapping (poll horodaté des changements de status) |
| `docs/scripts/sweep_programs.sh` / `2` / `3` | balayages de paires (Selettore:Program) avec stop auto |
| `docs/scripts/sweep_cold.sh` | balayage après refroidissement (< 45 °C) |
| `capture_mapping.log` | log réel de la capture du mapping RFZ7970IN-E |
| `/tmp/apkdig/` (session) | APK Rosières 2.9.1 + `candy_database.sql` + décompilation smali |

## 6. Bilan (ce que cette méthode a rendu possible)

- Reconnexion Wi-Fi 100 % locale, sans app ni cloud ✅
- Lecture télémétrie complète ✅
- Start/stop à distance ✅ (jamais démontré publiquement pour un four à cette date)
- Sélection des 11 modes de cuisson à distance ✅
- **Température personnalisée à distance ✅** (pensée impossible par la communauté)
- Reste : départ différé (DelayStart), TimeProgr, pyrolyse — à explorer avec les mêmes méthodes.
