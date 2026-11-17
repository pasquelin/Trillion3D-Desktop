# Demande de bancs préparatoires — design `docs/design/reglages.md` (P1)

Demandeur : architecte de `reglages.md`, le 2026-11-17 ; **mise à jour de la seconde passe** (même jour) : les fichiers de réglages se lisent par un analyseur de syntaxe qui garde la position de chaque valeur, puis par le lecteur de valeurs piloté par la réflexion (`ecs.md` §3.14, voie (a)) ; plus aucune dérivation `serde` sur nos types. **Dernier alignement** : le lecteur de valeurs est `ReflectReader` (à événements, sans `serde`) ; `toml_edit` se mesure sans son option `serde`. Destinataire : un agent de
mesures (`opus` pour écrire le banc). Règle : `docs/regles/03-techniques-de-pointe.md`,
« Mesurer avant la porte ». Ces bancs ne portent que sur des bibliothèques tierces : ils
ne contiennent aucune logique du moteur, n'entrent dans aucune crate, et passent la
relecture complète et la conformité avant leur mesure réelle, seuls sur la machine.

Un seul banc est demandé, en quatre parties. Il tranche les choix marqués
`[à mesurer : banc préparatoire prep-reglages-formats]` dans le design (§3.11, §10).

## `bench/prep-reglages-formats/`

Projet Cargo autonome, hors du workspace, toolchain 1.99.1, édition 2024,
`unsafe_code = "forbid"`, profil `release` du dépôt (copié), machine de référence au
repos, sur secteur. Chaque mesure : médiane et p95 de 30 essais après 5 d'échauffement,
avec la machine, la commande et le commit, au format JSON des bancs du dépôt.

### Candidates et versions (résolues le 2026-11-17, licences contrôlées par `cargo deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses ok, sources ok`)

| Candidate | Version | Options | Rôle visé |
|-----------|---------|---------|-----------|
| `toml_edit` | 0.25.19+spec-1.1.0 | sans défaut ; `parse`, `display` (**sans** `serde`) ; **et `toml_parser` avec son option `simd`** (donc `winnow/simd` et `memchr` 2.8.3), la chaîne réelle de `t3dd_settings` : `scene.md` prend `simd` (règle 7 de `prep-scene-formats`) et Cargo unit les options d'une crate partagée (amendement du 2026-11-17, ci-dessous) | **la candidate retenue** (même `toml_parser` 1.1.5 que la scène, accord final du 2026-11-17) : lire (arbre de valeurs avec positions), écrire, éditer sans perdre commentaires ni ordre, dans le jeu livré et dans les outils |
| `toml` | 1.2.1+spec-1.1.0 | sans défaut ; `std`, `parse`, `serde`, `display` | **témoin** : la lecture par `serde` qu'on n'emploie plus, pour chiffrer ce que coûte le passage par un arbre |
| `serde_json` | 1.0.154 | défaut | témoin : déjà lié par `t3dd_command` dans chaque hôte |
| `ron` | 0.12.3 | défaut | candidate écartée sur le papier (pas d'édition qui garde la forme) : mesurée pour que l'écart soit chiffré |
| `kdl` | 6.7.1 | sans défaut, puis avec `span` | candidate qui garde la forme et les positions, mesurée en face de `toml_edit` |
| `serde` | 1.0.229 | `derive` | commun |

YAML n'est pas mesuré : `serde_yaml` 0.9.34 est déclaré obsolète par son auteur,
`serde_yml` aussi, et le typage implicite du format (« no », « on » lus comme booléens)
est le défaut même que le design doit éviter (`AUT-F21`).

### Charges

Fichiers générés par le banc, avec une graine écrite dans le banc :

- **C1** : un fichier de réglages « plat » de 100, 1 000 et 10 000 clés pointées
  (`"domaine.groupe.nom" = valeur`), un tiers d'entiers, un tiers de flottants, un
  sixième de booléens, un sixième de textes courts (≤ 32 octets), un commentaire toutes
  les dix lignes ;
- **C2** : un fichier de profils : 50 profils de 200 clés chacun, dans des tables
  `[profiles.<sélecteur>.<nom>]`, avec une clé `extends` ;
- **C3** : un fichier utilisateur de 200 clés ;
- **C4** : un fichier C1 de 1 000 clés où une clé change de valeur.

### Mesures

**Amendement du 2026-11-17 (après la mesure de `prep-scene-formats`).** F1 à F6 mesurent la
chaîne réelle de `t3dd_settings` : `toml_edit` avec `toml_parser/simd` (donc `winnow/simd` et
`memchr`), puisque `scene.md` prend l'option `simd` et que Cargo unit les options du
`toml_parser` partagé. F5 (temps de build) et F6 (poids) **se lisent sur cette chaîne** : c'est
elle que les règles de décision ci-dessous comparent à leurs seuils. La variante **sans `simd`**
est mesurée et publiée à côté, **sans verdict** (aucune règle ne la lit). Les autres candidates
(`toml`, `kdl`…) sont mesurées comme avant ; `toml`, qui tire le même `toml_parser`, le prend avec
`simd` dans la mesure principale, comme `toml_edit`.

| Id | Mesure | Ce qu'elle tranche |
|----|--------|--------------------|
| F1 | lecture de C1 (100, 1 000, 10 000 clés) jusqu'à une liste `(clé, valeur typée par le format, ligne, colonne)` obtenue en parcourant l'arbre de l'analyseur (`toml_edit::Document`, chaque valeur passée avec la position de son `span()` à un lecteur strict d'essai — la forme de `ReflectReader`, sans `serde` ; `kdl` avec `span`) ; pour `toml`, `serde_json` et `ron`, jusqu'à une table `clé → valeur` par `serde` (sans positions), comme témoins. Le banc ne contient pas notre lecteur de valeurs : il mesure l'analyse et le parcours, seuls | le temps de lecture des fichiers au démarrage et au rechargement (budget du design : 1 000 clés ≤ 2 ms, 10 000 ≤ 20 ms, hors de toute frame) |
| F2 | lecture de C2 jusqu'à une table de profils | idem, pour les profils |
| F3 | écriture complète de C3 (texte produit depuis la table) | l'enregistrement du fichier utilisateur dans un jeu livré |
| F4 | sur C4 : changer une clé dans un fichier de 1 000 lignes en gardant commentaires, ordre et mise en forme, puis produire le texte ; vérifier que le diff du texte ne touche qu'une ligne | l'éditeur et l'outil écrivent dans un fichier que l'auteur écrit aussi à la main (fusion dans un outil de versions) ; `toml_edit` contre `kdl` seulement, les autres ne gardent pas la forme |
| F5 | temps de build à froid et incrémental (une ligne changée dans le fichier qui appelle l'analyseur) d'une crate minimale qui lit C3 avec chaque candidate | le coût de build (D14) |
| F6 | taille de l'exécutable `release` d'un programme minimal qui lit et écrit C3 avec `serde_json` seul, puis avec `serde_json` et `toml_edit` (`parse`, `display`, sans `serde`), puis avec `serde_json` et `kdl` | le poids ajouté à chaque jeu livré (le jeu lit et écrit le fichier utilisateur) |
| F7 | qualité des erreurs (relevé, pas un chiffre) : pour cinq fichiers fautifs (clé en double, valeur `abc` pour un entier, `2.7` pour un entier, `"On"` pour un booléen, guillemet non fermé), l'analyseur rend-il la position de l'erreur de syntaxe, et la position de chaque valeur pour que notre lecteur nomme la ligne d'une erreur de type ? le genre de la valeur (texte, entier, flottant, booléen) est-il distingué ? | `AUT-F21` : rien n'est converti en silence ; EX-18 : une erreur nomme sa ligne |

### Règle de décision

1. Format des fichiers écrits par l'auteur (projet, plateformes, profils) : **TOML par
   `toml_edit`**, sauf si F4 montre que `toml_edit` touche plus d'une ligne pour une clé
   changée, si F7 montre qu'il ne rend pas la position d'une valeur, ou si F1 dépasse le
   budget à 1 000 clés ; alors KDL si `kdl` tient F1, F4 et F7 ; sinon le design est amendé.
2. Fichier utilisateur du jeu livré : TOML par `toml_edit` si F6 ajoute **≤ 150 Kio** à
   l'exécutable par rapport à `serde_json` seul et si F3 tient en ≤ 1 ms pour 200 clés ;
   sinon JSON, lu par un analyseur qui garde les positions (à choisir alors), avec le même
   lecteur de valeurs et les mêmes contrôles.
3. L'écart entre `toml_edit` et le témoin `toml` en F1 est publié : il dit ce que coûte
   de lire par un arbre à positions plutôt que par `serde` ; il ne change pas le choix
   tant que le budget de F1 tient.
4. Un écart dans le bruit du banc ne départage rien : on garde la candidate déjà la plus
   capable (critère 1 de DEC-102).

### Ce que le banc ne mesure pas

Notre lecteur de valeurs piloté par la réflexion (c'est du code du moteur, mesuré après
l'implémentation), ni rien d'autre du moteur : la résolution des sources, l'écriture à la frontière de frame, la
lecture dans un système et le coût d'une bascule de profil se mesurent sur le banc
annoncé `bench/reglages`, après l'implémentation (design, §12).
