# Séquenceur et film — 3.10 à 3.15 : le travail de film, le monde isolé, les régimes d'état, les échantillons, l'accumulation, la reprise (partie 3)
Index : [Sommaire et validation](006-sequenceur-et-film-sommaire-et-validation.md)

### 3.10 Le travail de film

**La règle (DEC-357).** L'image N d'un film est une fonction du document, de la recette et de N. Elle
ne dépend d'aucune image d'avant. Unreal rejoue le jeu : réchauffe de moteur, jusqu'à 32 images de rendu
jetées par plan, saut au début du plan, pas en avant seulement (`004` §4.2, `SEQ-F1`, CL-12). Nous
évaluons la séquence à l'instant, sur un monde isolé ; seuls les effets à état ont une histoire, et elle
leur est propre (§3.11).

**Un seul chemin (019 EX-44, `ANI-F27`, EX-16).** Toute sortie de film passe par un **travail** : une
commande longue de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`render.job.submit`), de phase `background`, `resumable = checkpoint`.
Le travail rend un `JobId` ; sa progression est `job.progress` (ratio, étape, numéro d'image) ; son
annulation est `job.cancel` ; sa pause et sa reprise sont `job.pause` et `job.resume`. Ce design n'écrit
**aucun** de ces verbes ; il donne au travail ses étapes et son point de reprise.

**Le processus.** Le travail tourne dans un ou plusieurs processus **hôtes `film`** : sans fenêtre, avec
les modules de la carte graphique (`core.md` §3.13 : « sans fenêtre ne veut pas dire sans carte
graphique »). Un plantage du film n'emporte pas l'éditeur (D11), comme le mode Play. L'éditeur, ou un
terminal, ou un agent, soumet ; l'hôte `film` rend.

**Le document non enregistré (`ANI-F28`).** La soumission envoie à l'hôte les **octets** des documents
ouverts (la séquence, sa scène de travail, les documents qu'elles nomment et qui ont des changements non
enregistrés), par le transport de processus du moteur (`t3dd_process_transport`), sans passer par le
disque. Les documents enregistrés se lisent sur le disque. L'empreinte (`ContentHash`) de chaque
document entre dans la recette (§3.13) : ce qui est rendu est ce que la personne voit.

**Les réglages du travail (EX-15, `SEQ-F2`).** Le travail porte ses réglages à la **portée `output`** de
son étage de sortie (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 5) : niveau de rendu du film, sans plafond (DEC-348) ;
résolution fixe (`upscale.fraction.mode = fixed`, DEC-336) ; mode `film` des effets (026) ; ordre stable
partout. Aucun réglage global n'est écrit. Deux travaux aux réglages différents tournent en même temps
sans se gêner. Essai `film_job_touches_no_global_setting`.

**Ce que dit un travail** (`render.job.submit`) :

| Argument | Sens | Défaut |
|----------|------|--------|
| `sequence` | l'`AssetId` de la séquence | — |
| `range` | images `[début, fin)` à la cadence de sortie, ou `shots` (noms de plans) | la frise entière |
| `rate` | `Rate` de sortie | la cadence de la frise |
| `view` | la vue rendue | la première vue (DEC-357) |
| `size` | définition de sortie, en pixels | réglage `film.output.size` |
| `samples` | `temporal` (échantillons d'obturateur), `spatial` (par instant) | `film.samples.temporal`, `film.samples.spatial` |
| `passes` | passes de composition (014 §3.19) | couleur seule |
| `outputs` | sorties d'image et vidéo (§3.16) | EXR ZIP (DEC-358) |
| `name` | modèle de nom à jetons : `{sequence}`, `{shot}`, `{take}`, `{view}`, `{pass}`, `{frame}`, `{version}` | `film.output.name_pattern` |
| `seed` | graine du travail | tirée de l'`AssetId` de la séquence |
| `processes` | nombre de processus `film` | `film.processes` (`auto` : un par carte) |
| `dry_run` | essai à blanc : vérifie tout, ne rend rien | faux |

**L'essai à blanc** (`render.job.plan`, ou `dry_run`) : il vérifie les régimes d'état (§3.11), les
liaisons, les encodeurs (§3.16), l'espace disque estimé, la cadence fille (§3.12), et rend la liste des
avertissements, lisibles. C'est la « validation avant lancement » qu'Unreal fait bien (`004` §13).

**Les étapes d'un travail**, chacune reprenable :

| Étape | Ce qu'elle fait | Où |
|-------|-----------------|----|
| `prepare` | projeter les documents dans le monde isolé, installer les modules, vérifier les régimes | chaque processus |
| `state` | passe d'état : avancer les seuls systèmes à état sur la plage et écrire les points de contrôle (§3.11) | un processus |
| `images` | rendre les images manquantes, en plages (§3.15) | tous les processus |
| `audio` | rendu son hors temps réel de la plage (020 §3.48) | un processus |
| `encode` | vidéo depuis les images écrites (§3.16) | un processus |
| `finish` | rapport, liste des fichiers, nettoyage des fichiers de travail (DEC-131) | le processus qui a soumis |

### 3.11 Le monde isolé et les régimes d'état

**Le monde isolé.** Chaque processus `film` fait naître **un** monde avec sa piste de simulation, en
mode `lockstep` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 2). Il y projette les documents. Aucun joueur, aucun réseau,
aucune entrée. La séquence y écrit par le même système qu'en jeu (§3.5), à l'instant que le film lui
donne (`sequence.evaluate_at`), et non à l'instant d'un pas.

**Les trois régimes d'état du film (la « classe d'état » de DEC-358).** Le film dit **régime** pour ne pas
confondre cette notion avec les classes A et B du réseau (019, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : `predicted`, `replicated`,
`cosmetic`). Tout module qui écrit, dans le monde, un état qui dépend des pas passés déclare le
**régime** de chacun de ses systèmes à état, à son `install`, dans le registre du film
(`FilmStateRegime`), avec la liste des composants qui portent cet état. Un système sans état (qui ne lit que l'instant et le document) est `pure` d'office.

| Régime | Définition | Ce que le film fait | Exemples |
|--------|------------|---------------------|----------|
| `pure` | sortie = f(document, instant, graine) | évaluer à l'instant ; rien d'autre | pistes de la séquence ; sections de squelette jouées par la séquence (019 §3.46) ; émetteurs sans état (026 §3.16) |
| `checkpointed` | état qui avance par pas, rangé dans le monde ou dans le module | passe d'état, points de contrôle toutes les K images, rejeu depuis le plus proche | physique (`SolverState`, 027) ; particules à état (026) ; systèmes d'autorité de l'animation (019 : `anim_authority`, `anim_combat_bones`, déformation de racine) ; systèmes `cosmetic` à état de l'animation (ci-dessous) ; météo (`WeatherState`, 024, **accordée**, point e) |
| `cached` | état lu dans un fichier cuit d'avance | lecture à l'instant | caches de particules et de volumes (026 §3.20) ; simulation cuite par un outil |

**Les systèmes `cosmetic` à état.** 019 range ses systèmes à état de classe B (ressorts, départs à
chaud, transitions) sous `cosmetic` (019, partie 020, réponse (c)). `cosmetic` est un marquage du
réseau : hors de la photo, jamais rejoué. Il n'est **pas** un régime du film. En film, un système
`cosmetic` qui garde un état prend le régime `checkpointed` : le film copie ses composants déclarés par
la réflexion (`World::read_reflected`) dans **son** point de contrôle, à côté de la photo complète qui ne
les contient pas ; il les relit par `insert_reflected`. La photo du réseau ne change pas. Ainsi l'image n
rendue seule a les mêmes ressorts et transitions que l'image n rendue dans l'ordre (essai
`cosmetic_state_restored_from_film_checkpoint`). Un système `cosmetic` sans état est `pure`. Un système
`cosmetic` à état qui ne déclare pas ses composants est refusé, comme tout système sans régime.

**Un système à état sans régime est refusé en film** (DEC-358) : l'essai à blanc et `prepare` rendent
`film.state_regime_missing {module, system}` et le travail ne part pas. Rien n'est rejoué depuis zéro en
silence.

**La passe d'état.** Avant toute image, un processus avance le monde, **sans rendre**, de
`début − film.state.preroll` jusqu'à la fin de la plage, en pas `lockstep`. Ne tournent que les systèmes
`checkpointed` et ceux dont ils dépendent ; les systèmes `pure` attendent l'image. Le préroulement est
l'**historique propre** des effets à état (EX-13) : il remplace la réchauffe du jeu entier d'Unreal.
Toutes les `film.state.checkpoint_every` images (K ; défaut : une seconde de film, Q-8 de `005`), la passe
écrit un **point de contrôle** :

- l'état rangé dans l'ECS, par la photo complète (`capture_full`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2) ;
- les composants des systèmes `cosmetic` à état, copiés par réflexion (ci-dessus) ;
- l'état propre d'un module (sur la carte, par exemple), par son implémentation de `FilmCheckpoint`
  (écrire, relire), dans le même fichier ; 026 l'a **accordée** : `EffectsFilmCheckpoint`,
  `EffectsGridFilmCheckpoint`, `EffectsFluidFilmCheckpoint` (026, partie 018 §4.2, partie 014 §3.21 bis) ;
- le fichier part par `persist` (§3.14), dans le dossier du travail.

**L'image n.** Le processus restaure le point de contrôle `c ≤ n` le plus proche, avance les seuls
systèmes `checkpointed` jusqu'au premier instant d'obturateur de l'image n, en gardant chaque pas
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 4) ; les instants entre deux pas se lisent par `sample_at`. Le rejeu coûte au
plus `K − 1` images de simulation, jamais de rendu. Une image n rendue seule donne les **mêmes octets**
que l'image n rendue après les images 0 à n−1 : essai `film_frame_n_alone_equals_frame_n_in_order`.

**Ce qui n'est pas permis en film.** Un système `pure` qui lirait l'horloge murale, un aléa hors de
`t3dd_math::draw`, ou l'ordre d'arrivée des fils : il n'est plus pur. La revue et l'essai
`film_run_twice_same_bits` le trouvent.

**Ce que coûte la passe d'état** : la simulation seule des effets à état, sur la plage plus le
préroulement. Banc `prep-film-points-de-controle` : octets et ms par point de contrôle selon K ; durée
d'un saut contre un rejeu depuis le début.

### 3.12 Les échantillons purs et l'accumulation

**La clé d'échantillon.** `SampleKey { image: n, sample: k }`. Tout ce qui varie d'un échantillon à
l'autre est une **fonction pure** de la clé et de la graine du travail : l'instant, le décalage sous le
pixel, le point de la pupille. Aucun compteur d'image du moteur n'entre (Unreal force l'indice d'image
pour aider le lissage temporel, `004` §4.2).

**L'instant d'un échantillon.** L'obturateur d'une caméra s'ouvre au décalage `o` et dure `s`, deux
fractions **rationnelles** de la durée d'une image (demande à 024 : `Shutter` en fraction rationnelle,
§13). Avec `T_n = n / cadence` :

`t(n, k) = T_n + (o + s × u_k) / cadence`, où `u_k` est le **retourné binaire** de `k` (suite de
van der Corput en base 2 : `u_0 = 0`, `u_1 = 1/2`, `u_2 = 1/4`, `u_3 = 3/4`, …).

`u_k` est une fraction dyadique **exacte**. Deux conséquences. (1) L'instant est un `RationalTime` exact,
à une **cadence fille** : `cadence × o.den × s.den × 2^b`, avec `2^b` la plus petite puissance de deux au
moins égale à `film.samples.max_temporal`. Exemple **[calcul]** : 23,976 images par seconde, obturateur
de 180° (`s = 1/2`) ouvert au début de l'image (`o = 0`), 256 échantillons au plus (`b = 8`) : cadence
fille `24000 × 2 × 256 / 1001 = 12 288 000 / 1001`, sous 2³² et au-dessus d'une nanoseconde par période.
La cadence fille se construit par `Rate::new` (`t3dd_base`) ; si elle déborde, l'essai à blanc refuse
(`film.sample_rate_overflow`) et dit le plus grand nombre d'échantillons admis. (2) Les premiers
échantillons ne bougent pas quand on en ajoute : la suite est **progressive**, ce qui permet l'affinage.

Un plan qui commence entre deux images ne change rien à cette règle : l'instant dépend de n et de k,
jamais du début du plan (défaut d'Unreal 5.7 : `005` §2.6, forum Epic du 2025-11-23).

**Le décalage sous le pixel appartient à 032.** La suite de gigue est celle de la vue
(`JitterSequence` : `Halton23` ou `R2`, 032 partie 014, API « jitter » ; 032 partie 009 §3.11). Le film
ne choisit aucune suite : le mode de référence de 014 prend, pour l'échantillon spatial `s` de la clé
`(n, k)`, le décalage `JitterPlan::offset_for_key(sequence, n, s × film.samples.max_temporal + k, seed)` (032, **accordée** :
forme pure, sans état ni compteur, essai `jitter_for_a_key_is_pure`). Les deux suites de 032 sont
progressives (un préfixe reste un préfixe), comme `u_k`, et l'indice ne dépend ni de K ni de S : ajouter
des échantillons temporels ou spatiaux ne déplace aucun des premiers, l'affinage reste exact.

**Le point de la pupille et l'instant d'obturateur dans 024.** `camera_effects` tire le point de pupille
de la même clé et de la graine, par le Philox du socle (024, **accordée**, point b, `R-OCI-16`).
Aucun compteur propre n'existe en film.

**Le profil d'obturateur.** Le poids d'un échantillon temporel vaut `w_k = P(u_k)`, où `P` est une
courbe de `t3dd_scene` sur `[0, 1]` (`ShutterProfile`, champ du travail ; défaut : constante 1). Unity le
propose (`005` §2.6) ; Unreal ne le lit pas.

**L'accumulateur (T-FILM-5).** Pour chaque passe qui se moyenne, deux plans de flottants de 32 bits à la
définition de sortie : **somme** pondérée et **poids**. Les échantillons s'ajoutent sur la carte, dans
l'ordre croissant de `k`, par le mode de référence de 014 (§3.19 : accumulation en flottants 32 bits,
sans historique, élimination ordonnée). La division n'a lieu qu'à la sortie. Les passes d'identifiants
suivent la règle de 014 (aucune moyenne). **Une seule lecture de la carte par image**, à la fin : Unreal
lit chaque sous-image et accumule sur le processeur (`004` §4.2 point 5).

**L'affinage.** Avec `film.accumulator.keep = true`, la somme et le poids de chaque image sont gardés
(EXR de 32 bits, à côté de la sortie). `render.job.refine {job, temporal, spatial}` reprend à
`k = K` jusqu'à `K + M − 1`, puis réécrit les sorties. Comme la suite est progressive et l'ordre de somme
fixe, le résultat a **les mêmes octets** que `K + M` échantillons d'un coup, sur la même carte (essai
`refine_equals_one_go`). Unreal ne sait pas affiner un plan fini ; `husk` de Houdini le sait (`005` §2.6).

**Le nombre d'échantillons.** `film.samples.temporal` (défaut 8) × `film.samples.spatial` (défaut 4). Le
rapport à l'image de référence se mesure par `bench/film-accumulation` (T-FILM-5) : erreur contre une
image à 4 096 échantillons, selon le nombre d'échantillons.

### 3.13 La résidence, le déterminisme, la recette

**Avant chaque image** (hors temps réel, l'attente est permise) :

1. les pipelines de la vue sont prêts (`wait_offline`, 014 §3.19) ;
2. les unités voulues par la vue sont résidentes au niveau le plus fin voulu (demande à 017 :
   `stream.view.settled`, **accordée** : 017, partie 014 §9, lot `stream-residence`) ; une unité absente au-delà de `film.residency.timeout_s` fait échouer
   l'image avec son nom, jamais une image faite avec un niveau grossier ;
3. les réglages du travail sont ceux de l'image précédente : aucun changement pendant un travail.

**Ce qui rend une image reproductible (DEC-201).**

| Cause d'écart | Notre réponse | Source ou propriétaire |
|---------------|---------------|------------------------|
| ordre des atomiques, élimination | élimination ordonnée (`render.cull.ordered = true`) | 014 §3.19 |
| hasard | Philox par clé pure | `core.md` §3.16 point 2 |
| ordre des particules | `effects.order = stable` en film | 026 §3.21, DEC-349 |
| pipelines en retard | `wait_offline` | 014 §3.19 |
| résidence progressive | `stream.view.settled` | 017 (**accordée**) |
| historique du lissage temporel | aucun : mode de référence | 014 §3.19 |
| mode de calcul des shaders | même binaire d'un lancement à l'autre ; le mode sûr de Metal (`MTLMathMode.safe`, doc. Apple lue le 2026-12-18 par `005` §2.5) n'est pris que si le banc `prep-film-math-sure` montre un écart entre deux lancements | à mesurer |

Identité promise : **au bit près sur une même machine et un même pilote**. Entre deux cartes : une
tolérance FLIP mesurée et publiée, jamais l'identité à l'octet (T-NON-41).

**La recette (`FilmRecipe`).** Écrite dans l'en-tête de chaque image (attributs texte de l'EXR) et dans
chaque fiche d'image (§3.14) :

| Champ | Contenu |
|-------|---------|
| moteur | version, empreinte de chargement de chaque module (`LoadFingerprint`, `core.md` §3.16 point 5) |
| documents | `ContentHash` de chaque document projeté |
| réglages | empreinte des réglages du travail et des réglages `simulation` |
| image | n, cadence de sortie, instants d'obturateur (cadence fille), `K` temporels, `S` spatiaux |
| graine | graine du travail |
| appareil | nom de la carte, version du pilote, empreinte du paquet de shaders |

**Vérifier une image.** `render.job.verify_frame {job, image}` la refait dans un processus neuf et compare :
octets sur le même appareil, FLIP ailleurs. Une image se vérifie en la refaisant ; personne ne doit
croire un fichier sur parole.

### 3.14 La reprise à l'image (DEC-357, EX-14)

**L'unité de reprise est l'image écrite** (DEC-357). Une image est **valide** quand son fichier et sa
**fiche** existent et s'accordent.

**L'écriture d'une image** passe par l'écriture sûre de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`persist`, §3.4.1), sans copie
gardée : un temporaire, verrouillé, haché en l'écrivant, synchronisé (`persist.sync = full` ;
`File::sync_all` fait `F_FULLFSYNC` sur les systèmes d'Apple), renommé, dossier synchronisé. Ensuite
seulement, la **fiche** de l'image (`frames/<n>.rec`, quelques centaines d'octets : n, empreinte du
contenu, empreinte de la recette, durée de rendu) part par le même chemin. Ordre : image, puis fiche.
Une coupure entre les deux laisse une image sans fiche : elle n'est pas valide et se refait. Un fichier
vide ou partiel n'est jamais pris pour une image (Blender le fait avec ses fichiers vides : `005` §2.10).

**Reprendre.** Après un arrêt (plantage, coupure, `job.cancel`), `job.resume {id}` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.7.1) relit le point de reprise du travail (ses arguments, l'empreinte du catalogue et du projet). Le
film relit les fiches, vérifie chaque image valide (`film.resume.verify` : `hash` par défaut, `size`
pour aller vite), et ne rend que les images manquantes ou fausses. Une recette qui ne s'accorde plus
(document changé, moteur changé) refuse la reprise (`film.recipe_mismatch`, avec le champ qui diffère) :
deux versions d'un travail ne se mélangent jamais.

**Les étapes qui ne se reprennent pas à l'image.** `audio` et `encode` se refont en entier : elles
coûtent une fraction du rendu (le son hors temps réel va plus vite que le temps réel, 020 §3.48 ;
l'encodage lit des fichiers déjà faits).

**Bancs.** `bench/film-reprise` : 100 coupures à des instants tirés au hasard (arrêt du processus), puis
reprise ; à la fin, mêmes octets qu'un rendu sans coupure. `prep-film-ecriture-atomique` : coût de
`persist.sync = full` par image 4K sur le disque interne de la machine de mesure.

### 3.15 Les plages : plusieurs processus, plusieurs machines

Une image ne dépend d'aucune autre : les images se répartissent librement.

- **Sur une machine.** Le processus qui a soumis le travail tient la liste des images à faire. Chaque
  processus `film` demande un **lot** de `film.chunk_images` images contiguës (contiguës pour profiter du
  point de contrôle restauré), le rend, en demande un autre. Un processus qui meurt rend son lot à la
  liste ; un autre le reprend à ses fiches.
- **Sur une ferme (P9).** Même règle : le coordinateur de la ferme tient la liste ; les fiches sur un
  stockage partagé sont la vérité. Ce design ne fait pas la ferme ; il en donne le contrat.
- **La passe d'état** tourne une fois, avant les images ; ses points de contrôle sont des fichiers que
  tous les processus lisent.

**Ce que la répartition rapporte.** Avec P processus sur P cartes, la durée des images est divisée par
au plus P ; la passe d'état et l'encodage restent séquentiels. Unreal rejoue le jeu dans un seul
processus par plan (`004` §6, « Film »). Banc `bench/film-ferme` (T-FILM-11) sur une machine : débit
avec 1 et 2 processus sur la même carte (la machine de mesure n'a qu'une carte), puis P9.

### 3.15.1 Ce que le film gagne, chiffré sur un exemple

**[calcul]** Un plan de 96 images (4 s à 24 images par seconde). Unreal rend, par défaut, jusqu'à 32
images de réchauffe jetées, plus une image de flou au-delà de la première (`004` §4.2) : 129 images pour
96 gardées. Nous rendons 96 images : **25,6 % de rendus en moins** (33 / 129). Sur un plan de 24 images,
58 % en moins (33 / 57). Le banc `bench/film-reprise` publie le temps réel par plan, à réglages égaux,
avec une scène d'essai décrite dans sa fiche ; aucun chiffre n'est promis avant lui.

Le second gain est par échantillon : chez Unreal, chaque échantillon temporel est un pas complet du
monde (`004` §4.2 point 4) ; chez nous, seuls les systèmes `checkpointed` avancent, et les instants
d'obturateur se lisent entre deux pas gardés. Le banc `bench/film-accumulation` publie le temps par
échantillon, rendu compris et rendu exclu.

### 3.15.2 Table des chemins du film (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS, iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|----------------------------|-------------|--------|-----------------|------|
| hôte `film` sans fenêtre avec carte | oui | oui | oui | celui du kit, non vérifié | — | aucun : sans carte, refus dit (`film.no_gpu`) | mesuré ici (macOS) |
| accumulation sur la carte, 32 bits | 014 | 014 | 014 | 014 | — | — | mesurable ici |
| lecture de la carte une fois par image | lecture différée de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | idem | idem | idem | — | — | mesurable ici |
| écriture sûre d'une image | `persist` (sans synchronisation de dossier sous Windows, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) | `persist` | `persist` (`F_FULLFSYNC`) | celle du kit | — | — | mesuré ici (macOS) |
| plusieurs processus, un par carte | cartes lues | cartes lues | cartes lues | non vérifié | — | un processus | conçu ; la machine de mesure n'a qu'une carte |
| sur iOS, iPadOS, Android, consoles | — | Android : hôte `film` dans l'application, sans processus enfant si le système l'interdit | iOS : idem | non vérifié | — | rendu dans le processus, monde isolé gardé ; DEC-360 : permis, la perte de la protection contre un plantage est dite par `film.status` et l'essai à blanc | conçu sans être mesuré |

### 3.15.3 Le déroulé d'une image, pas à pas

Pour l'image n d'un lot, dans un processus `film` :

1. Restaurer le point de contrôle `c ≤ n` le plus proche, s'il n'est pas déjà l'état du monde (images
   contiguës : l'état de l'image n − 1 sert, rien n'est restauré).
2. Avancer les seuls systèmes `checkpointed` jusqu'au dernier instant d'obturateur de l'image, en
   gardant chaque pas.
3. Pour k de 0 à K − 1 :
   1. calculer `t(n, k)` (cadence fille exacte) ;
   2. évaluer la séquence à `t(n, k)` (`sequence.evaluate_at`) : pistes, sections, plans ;
   3. lire l'état des systèmes `checkpointed` à `t(n, k)` par `sample_at` ; lire les caches à `t(n, k)` ;
   4. attendre la résidence et les pipelines (§3.13) ;
   5. rendre S sous-échantillons spatiaux par le mode de référence de 014, clé `(n, k, s)` ;
   6. ajouter à la somme et au poids, sur la carte.
4. Lire la somme et le poids (une lecture différée, attendue : hors temps réel).
5. Diviser, convertir à l'espace de sortie déclaré, écrire l'EXR (puis l'image d'affichage si une vidéo
   est demandée) par `persist`, puis la fiche.
6. Publier `job.progress` (étape `images`, numéro d'image).

Aucune étape n'alloue dans la boucle des échantillons : les plans d'accumulation et les tampons de
lecture sont réservés à `prepare` (§6).

### 3.15.4 Ce que voit et fait la personne

1. Dans l'outil de séquence, elle choisit « Rendre » : le panneau du travail montre plage, vue, définition,
   échantillons, sorties, passes ; l'essai à blanc (`render.job.plan`) affiche ses avertissements avant
   tout lancement.
2. Elle lance : la file des travaux montre la progression image par image et l'étape en cours.
3. Elle peut continuer à éditer : le film rend l'état soumis, dans un autre processus.
4. Une coupure de courant : à la relance de l'éditeur, `job.list {resumable: true}` montre le travail ;
   « Reprendre » appelle `job.resume`.
5. Le plan est trop bruité : « Affiner » (`render.job.refine`) ajoute des échantillons sans refaire les
   premiers.
6. Un doute sur une image : « Vérifier » (`render.job.verify_frame`) la refait et dit si elle est égale.
