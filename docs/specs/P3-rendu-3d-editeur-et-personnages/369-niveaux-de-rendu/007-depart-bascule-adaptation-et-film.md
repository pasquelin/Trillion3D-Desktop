# Niveaux de rendu — 3.9 à 3.16 : départ, raisons, réévaluation, bascule, adaptation, énergie, proposition, film, aperçu, web

Index : [Sommaire et validation](004-niveaux-de-rendu-sommaire-et-validation.md)

### 3.9 Le départ : faits lus et table de politique (DEC-363)

**Ce qui décide.** Le sélecteur global `render.level` et les quinze sélecteurs de groupe ont pour défaut
une **règle dérivée** (`163` §3.3) :

```rust
#[setting(default = derived(start_level_rule, reads = [
    "render.levels.policy_class", "device.class", "host.kind", "power.on_battery"]),
    origin = "fact: render.levels.policy_class (369 §3.9); decision: DEC-363",
    scope = track, sources = "project, platform, scene, user, session", writer = player)]
pub level: RenderLevel,
```

La règle est une fonction pure. Elle ne mesure rien, n'ouvre aucun fichier, ne bloque rien. Elle s'évalue
au gel, avant la première image (EX-3), et à chaque changement de ce qu'elle lit (§3.10).

**La classe de politique.** Un **fait dérivé** publié par ce module (`163` §3.6) :
`render.levels.policy_class`. Le fournisseur lit les faits, cherche la **première ligne** de la table de
politique dont toutes les conditions tiennent, et publie l'identifiant de la ligne, ou `unknown`.

**La table de politique.** Une **donnée** livrée avec le moteur, versionnée, mesurée avant la livraison
(DEC-363). Un projet peut la remplacer ou la compléter par la sienne (ses lignes passent avant celles du
moteur). Format (TOML 1.1, lu par le lecteur de `163`) :

```toml
format = "t3dd.render_levels.policy.v1"
version = 3                                  # monte à chaque nouvelle mesure ; entre dans la raison

[[class]]
id = "discrete-large"
when = { "device.class" = ["desktop", "laptop"], "gpu.unified_memory" = false,
         "gpu.memory.budget_bytes" = { min = 10_737_418_240 },
         "gpu.rays" = "native", "cpu.available_total" = { min = 8 } }
start = "high"                               # niveau global de départ
groups = { simulation = "medium" }           # écarts par groupe (EX-5)
measured = { bench = "bench/niveaux-politique", commit = "…", machines = 4, date = "…" }

[[class]]
id = "small-memory"
when = { "gpu.memory.budget_bytes" = { max = 1_610_612_736 } }
start = "minimal"
measured = { bench = "bench/niveaux-politique", commit = "…", machines = 2, date = "…" }
```

| Règle | Ce qu'elle garantit |
|---|---|
| Une condition nomme un fait connu, avec une égalité, une liste ou des bornes ; un fait inconnu est refusé au chargement de la table, avec son nom | aucune ligne muette (`NDR-F11`) |
| Aucune condition sur un nom de modèle d'appareil ou de carte ; seulement des familles (`gpu.family`), des capacités, des grandeurs | aucun appareil neuf oublié (`NDR-F14`) |
| Une ligne peut tenir compte de `power.on_battery` (une ligne « sur batterie » et une ligne « sur secteur » pour la même classe) ; mesurée sur batterie, au minimum de cadence (`003` R1) | un portable débranché démarre au niveau qu'il tient sur batterie |
| Une ligne sans `measured` est refusée dans une sortie « production » | une table livrée est mesurée (DEC-363, EX-17) |
| `start` ne dépasse pas `render.levels.auto_start_max` (défaut `high`) ; au-delà, la ligne est bornée et le chargement le dit | jamais `sans plafond` au départ sans décision du projet |
| Ordre : lignes du projet, puis lignes du moteur, chacune dans l'ordre écrit ; la première qui tient gagne | préséance écrite, jamais tirée de l'ordre d'arrivée |
| Aucune ligne ne tient : `render.levels.unknown_machine_level` (défaut `medium`, DEC-363) | Q-2 |
| `device.class = browser` : borne `render.levels.web_start_max` (défaut `medium`) | Q-11 |

**Ce que la règle rend, groupe par groupe.**

```text
niveau(groupe) = min( ligne.groups[groupe] sinon ligne.start ,
                      plafond_web si navigateur ,
                      render.levels.auto_start_max )
```

Puis deux corrections qui **ne changent pas** le niveau mais ses effets : l'enveloppe de mémoire (§3.7)
et le chemin bloqué d'une capacité absente (DEC-142 : une valeur qui demande le lancer de rayons sur une
carte qui ne l'a pas prend le repli du module, dit par le module).

**La mesure de la table, avant la livraison.** L'outil `render.levels.policy.measure` (§9.4, seulement
dans un hôte de banc) joue la scène de référence de chaque niveau sur une machine, relève la part des
images hors budget à la cadence de l'écran, au **minimum de cadence** et non à la moyenne (`003` R1), et
écrit une ligne candidate avec ses faits. Une personne relit et range les lignes ; l'outil n'écrit jamais
la table livrée lui-même. Le banc `bench/niveaux-politique` (§12) dit combien de machines par classe.

**`machine.index`.** `163` §3.6 prévoit un fait `machine.index` « mesure de la machine, P3 ». DEC-363
supprime la mesure chez le joueur : ce fait **est** `render.levels.policy_class` (R-NDR-1, point 4).

### 3.10 Les raisons, la réévaluation, le choix du joueur

**Les raisons (EX-6).** `render.level.why {group?}` rend, pour chaque groupe :

| Champ | Exemple |
|---|---|
| `level` | `low` |
| `source` | `default` (la règle), `project`, `platform`, `scene`, `user`, `session` (`163` §3.7) |
| `rule` | `policy_class = "laptop-integrated"` ; ou `unknown_machine` ; ou `web_cap` |
| `facts` | les faits que la ligne a lus, avec leur valeur sur cette machine |
| `table_version` | `3` |
| `adjusted` | `memory_envelope` (réserves rognées) ; `capability_blocked` (repli d'un module) ; `power_layer` (bornes abaissées) |
| `masked` | réglages du groupe dont la valeur effective ne vient pas du profil, avec la source qui la masque |

**Le coût affiché (Q-12, EX-17).** `render.level.cost {level, group?}` rend le coût publié pour la classe
de la machine : temps de carte par groupe à la cadence de la ligne, mémoire demandée, et `not_measured`
pour une classe sans mesure. Les chiffres viennent du bloc `measured` de la ligne et des résultats de
`bench/niveaux-cout` rangés avec la table. Jamais un chiffre inventé.

**La réévaluation (EX-8, Q-6).** La règle est pure : son résultat ne change que si un fait qu'elle lit
change, ou si la table change de version. `163` §3.10 suit déjà un défaut dérivé : un fait qui change
réévalue le défaut. Ce design fixe la **prise d'effet** :

| Cas | Effet |
|---|---|
| le joueur a choisi un niveau (source utilisateur ou session) | aucun : la règle reste au rang du défaut, sous le choix (`163` §3.4) |
| le défaut change pendant une partie (écran débranché, carte changée, nouvelle table) | le nouveau niveau attend le prochain **point de chargement** (`render.levels.rechoose_at = next_load`) ; l'événement `render.level.rechosen` le dit, avec les deux raisons |
| le mode d'énergie change (portable ou console portable branché ou débranché, fait `power.on_battery`) | la règle se réévalue (`render.levels.rechoose_on_power`, défaut vrai ; `003` R1 : réglages propres au matériel sur batterie). Hors partie : bascule normale. En partie : prise d'effet au prochain point de chargement ou à la prochaine pause du jeu ; en attendant, la couche d'énergie (§3.13) abaisse déjà les bornes. Événement `render.level.rechosen` avec la cause `power_source` |
| le défaut change hors de toute partie (menu, éditeur au repos) | bascule normale (§3.11) |
| `render.levels.rechoose_at = never` (choix du projet) | la règle n'est évaluée qu'au premier lancement ; le résultat s'écrit dans la source utilisateur, avec sa raison |

Le choix du joueur ne s'écrase jamais (EX-8). Un joueur peut revenir à la règle : `setting.clear` de son
entrée (`163`).

**Choisir au-dessus du conseil (Q-12).** Permis. Avant d'écrire, l'interface lit `render.level.cost` et
affiche le coût et la raison. Une seule chose se refuse : un niveau dont les réserves **fixes** dépassent
l'enveloppe (`render_level.memory_fixed_over`, avec le réglage et les deux tailles).

### 3.11 La bascule sans saccade (EX-11, Q-10)

**Avant.** Au gel, ce module donne à `013` la liste des valeurs que chaque niveau déclaré fait prendre aux
réglages qui changent une variante de pipeline (réglages marqués `rebuilds = pipelines`, `163` §3.3).
`013` les met à son inventaire et les prépare comme le reste (§3.6 de `013`, « toutes les valeurs que les
niveaux de rendu atteignent »). Un profil du projet chargé plus tard ajoute ses valeurs à l'inventaire
par la même voie.

**Pendant.**

1. Une écriture de `render.level` ou de `render.level.<groupe>` arrive (joueur, commande, réévaluation).
2. Ce module calcule les groupes dont le profil change. Les autres ne bougent pas (`NDR-F10`).
3. Il demande à `013` si les variantes des nouvelles valeurs sont prêtes.
4. Si oui : les valeurs des groupes changés s'écrivent ensemble à la frontière d'image suivante
   (`163` : écritures groupées, une notification par réglage changé).
5. Sinon : l'ancien niveau reste actif ; `render.level.status` dit `pending` avec le nombre de variantes
   en préparation ; l'événement `render.level.pending` part une fois ; l'écriture se fait dès « prêt ».
   La préparation passe en priorité haute (`013`).
6. Les réglages à prise d'effet `reload` se refont **hors de l'image** par leur module (`024` : « aucune
   image perdue ») ; un réglage `reload(host)` n'est jamais dans un profil de niveau (refusé au gel).
7. L'événement `render.level.changed {groups, from, to, cause}` part après l'écriture.

**Garanties.** Aucune image perdue, aucune compilation dans une image (C-3 de `013`), aucune recréation
globale. Un changement de niveau qui ne change aucune valeur effective n'écrit rien et n'émet rien (INV-3
de `001`).

**Fondu.** Un changement visible (ombres plus fines d'un coup) peut se fondre sur quelques images par le
module qui le veut ; ce design ne l'impose pas. C'est un pari à mesurer (`002` Q-10) : aucun fondu par
défaut.

### 3.12 L'adaptation par petits pas (T-REG-2, EX-9)

Trois étages, du plus fin au plus lourd :

| Étage | Quoi | Cadence | Qui |
|---|---|---|---|
| 1 | fraction de résolution | image par image | `032` §3.38 |
| 2 | réglages **adaptables** des groupes, dans la bande entre le niveau choisi et le niveau d'en dessous | une décision par `render.levels.adapt.period_ms` (1 000 ms) au plus | ce design |
| 3 | proposition d'un niveau plus bas | quand l'étage 2 est au fond de sa bande | ce design (§3.14) |

**La bande.** Pour un groupe au niveau `n`, chaque réglage adaptable (`adapt(step = …)`, §3.5) a une
**position** `p` entre 0 et `render.levels.adapt.steps` (défaut 4). À `p = 0`, la valeur est celle du
niveau `n` ; à `p = steps`, celle du niveau `n − 1` (au niveau `minimal`, la bande est vide). Les valeurs
intermédiaires s'interpolent, arrondies au pas déclaré. La valeur ne sort **jamais** de la bande : une
distance de vue ne tombe jamais sous celle du niveau d'en dessous (`003` R4).

**Quand agir.** Le régulateur lit, une fois par période, les mesures publiées par image (R-NDR-5) :

| Signal | Source | Sens |
|---|---|---|
| fraction bloquée en bas | `fraction_pinned_low_ms` de `032` | la carte manque, l'étage 1 est au bout |
| temps de carte par image contre le budget | mesures de `032` §3.39 | marge ou dépassement de la carte |
| temps du processeur par pas et par image contre la période | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | goulot du processeur |
| bornes abaissées | couche d'énergie (§3.13) | descendre même sans dépassement |

| Décision | Condition | Action |
|---|---|---|
| descendre côté carte | fraction bloquée en bas plus de `render.levels.adapt.down_after_ms` (500 ms) dans la période | un pas vers le bas sur le groupe « carte » adaptable de **plus petit rang d'impact** qui n'est pas au fond |
| descendre côté processeur | temps du processeur au-dessus de la période × (1 − `render.levels.adapt.headroom`) pendant `down_after_ms` | un pas sur le groupe « processeur » adaptable de plus petit rang |
| remonter | marge tenue pendant `render.levels.adapt.up_after_ms` (5 000 ms) et fraction revenue au-dessus de sa valeur d'équilibre | un pas vers le haut sur le groupe le **plus visible** qui n'est pas à `p = 0` |
| ne rien faire | sinon | rien n'est écrit |

Un seul pas par période. Après un pas, une tenue de `up_after_ms` avant tout pas dans l'autre sens :
aucune oscillation (B11 de `032` et `bench/niveaux-adaptation`).

**Où s'écrit un pas.** Dans la source session, comme **entrée passagère** marquée `adapt` : jamais sauvée
par `setting.save`, retirée exactement quand la position revient à 0, quand l'adaptation s'éteint ou à la
fermeture (R-NDR-2). Un réglage dont la valeur effective vient du joueur (utilisateur) ou d'une commande
(session non passagère) **n'est jamais touché** : le choix explicite l'emporte.

**Ce qui ne s'adapte jamais.** Un réglage marqué `simulation` (rejeu, réseau : D12) ; un réglage
`reload` ou `build` ; une réserve de mémoire `fixed` ; le sélecteur de niveau lui-même (brief de P3 :
« en cours de jeu, les niveaux ne changent pas »).

**Quand le régulateur dort.** Adaptation éteinte ; vue figée (`032` §3.19) ; film et bancs
(`render.levels.adapt.enabled` posé à faux par leur étage) ; mode `fixed` de la fraction ; mesure du temps
absente (dit `blocked: no_timing`).

**Événement.** `render.level.adapted {group, setting_count, from_position, to_position, signal}` à chaque
pas ; `render.level.adapt.history` rend les `render.levels.adapt.history_len` derniers (défaut 64).

**Option du joueur.** `render.levels.adapt.enabled` est `writer = player` (`003` R4). Défaut : vrai en jeu,
vrai dans la vue de l'éditeur (avec son budget propre, `032` §3.43), faux pour le film et les bancs.

### 3.13 La couche d'énergie et de chaleur (EX-18, Q-13)

| Fait (`163` §3.6) | Effet, réglable |
|---|---|
| `power.thermal_state = warm` | rien (défaut `render.levels.power.warm_bands = 0`) |
| `power.thermal_state = hot` | la bande de chaque groupe s'étend d'un niveau de plus vers le bas (`render.levels.power.hot_bands = 1`) ; l'étage 2 descend d'un pas même sans dépassement, une fois par période, jusqu'à la nouvelle borne |
| `power.thermal_state = overheat` | `render.levels.power.overheat_bands = 2` ; `upscale.fraction.max` posé à la valeur `minimal` de `032` en entrée passagère |
| `power.low_power_mode = true` | `render.levels.power.low_power_bands = 1` ; et le plafond de cadence `present.cap_hz` n'est **pas** touché (choix de `011`) |

La couche ne change pas le sélecteur. Elle écrit seulement des entrées passagères (R-NDR-2). Elle se
retire **exactement** quand le fait revient (INV-6 de `001`), avec une tenue de
`render.levels.power.release_ms` (30 000 ms) pour ne pas osciller avec la chaleur. Un choix du joueur
pendant la couche s'écrit dans sa source et vaut tout de suite (contrairement à Unreal, CL-7).

Là où la plateforme ne donne aucun signal (Linux, consoles, navigateur), la couche est **inactive** et
`render.level.status` le dit (`power_layer: unavailable`).

### 3.14 La proposition d'un niveau plus bas

Quand l'étage 2 est au fond de la bande d'un groupe et que le signal de ce groupe dure plus de
`render.levels.propose.after_ms` (10 000 ms) sur une fenêtre de `render.levels.propose.window_ms`
(60 000 ms), le module émet `render.level.proposal {id, group, from, to, reason, measured}`.

- Elle n'est **jamais appliquée seule** (`032` §3.42 : « jamais en pleine partie »).
- Le jeu ou l'éditeur l'affiche ; accepter = `setting.set` du sélecteur du groupe, source utilisateur ;
  écarter = `render.level.proposal.dismiss {id}`, qui la tait pour `render.levels.propose.dismiss_ms`.
- Elle ne propose jamais plus haut que le choix du joueur, et jamais plus bas que `minimal`.
- Dans l'éditeur, elle tient lieu du moniteur de performance d'Unreal, sans fenêtre à part.

### 3.15 Le film

Le travail de film rend son monde isolé, dans son processus `film`, avec ses réglages à la portée de son
étage de sortie (`367` §3.10). Il pose `render.level = unbounded` (réglage `render.levels.film_level`,
défaut `unbounded`), `upscale.fraction.mode = fixed` (DEC-336) et `render.levels.adapt.enabled = false`.
L'éditeur n'est pas touché ; rien ne se restaure (EX-20). Deux films peuvent tourner à deux niveaux
différents. Un film « brouillon » peut choisir un autre niveau par son travail.

Le rendu d'un film ne dépend pas de la machine qui l'affiche : la règle de départ ne s'applique pas à
l'étage du film (valeur posée par le travail, rang session de son étage) ; l'enveloppe de mémoire
s'applique toujours (une carte trop petite refuse avec le réglage en cause, à l'essai à blanc de `367`).

### 3.16 L'aperçu d'une autre machine, le contenu qui lit le niveau, l'export web

**Aperçu (Unreal : aperçu d'une autre plateforme).** `render.level.explain {facts: <fichier de faits>}`
joue la règle de départ et le plan de mémoire sur des faits donnés, au format des machines synthétiques
de `163` §3.6, sans rien appliquer. Il rend le niveau par groupe, les raisons et les plafonds. Pour **voir**
l'image, l'éditeur pose ensuite le niveau trouvé dans le monde du mode Play (`render.level@piste`, portée
`track`) : le monde d'édition ne change pas.

**Le contenu qui lit le niveau.** La ressource `RenderLevels` (§4) est lisible par le code de jeu et par
une condition de séquence (`367`, R-NDR-6) : « afficher cette foule dense seulement si `effects` est au
moins `high` ». Elle donne le niveau **effectif** de chaque groupe et la position d'adaptation.

**Export web.** Mêmes profils et mêmes groupes ; départ plafonné à `web_start_max` ; budget de mémoire tiré
des limites de WebGPU ; couche d'énergie inactive ; une valeur que le navigateur ne porte pas prend le
chemin bloqué de son module, dit. Le moteur natif n'est jamais bridé par l'export.
