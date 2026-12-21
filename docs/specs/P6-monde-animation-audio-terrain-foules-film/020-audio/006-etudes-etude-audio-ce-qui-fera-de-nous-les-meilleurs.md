# Étude — l'audio d'un moteur : état de l'art et recommandations (DEC-150, vague 3) — partie 4/4
Index : [etude-audio.md](002-etudes-etude-audio.md)

## 3. Ce qui fera de nous les meilleurs

**La combinaison recommandée.** Un moteur à **trois étages**, chacun tenant son propre budget.

1. **Étage temps réel (rappel du périphérique).** Un graphe sans allocation, évalué par blocs, des voix pré-décodées, des bus, le mixage final et le
   limiteur ; commandes datées reçues par une file sans attente ; estampilles de l'horloge du périphérique ; aucune décision de jeu. Taille de bloc lue au
   démarrage, adaptée aux xruns.
2. **Étage de fond (fils auxiliaires, tâches du pool de fond).** Décodage, estimateur d'audibilité, lancer de rayons, mise à jour de la réverbération et de l'occlusion,
   génération des événements de bruit, appels GPU de fond. Tout ce qui tolère un bloc de retard.
3. **Étage d'autorité (monde du jeu).** Les événements de bruit (pour l'ouïe des PNJ) et les événements de présentation ; l'audio ne lit jamais l'état du jeu
   au hasard : il lit la **photo publiée par pas** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, publication par pas et interpolation) `[inférence]`.

**Pourquoi cela bat ce qui existe `[inférence]`.**

- Contre le moteur de comparaison (spec) : bloc non figé ; pas de rendu sur le pool du jeu ; zéro réveil inutile ; commandes datées au lieu d'ordres
  « au prochain bloc ».
- Contre kira et Firewheel : pas de dépendance MPL ; les mêmes idées de graphe, avec notre contrat temps réel prouvé par `rtsan` en test et un banc.
- Contre Steam Audio et Wwise : propagation **intégrée au moteur** (rayons partagés avec la physique et le rendu, graphe de zones commun avec l'IA) au lieu
  d'un plug-in fermé sur lui-même.
- Contre Project Acoustics (archivé) : un chemin de sondes cuites que nous maintenons.

**Paris à mesurer avant de choisir.** Rappel du périphérique contre fil séparé (latence contre xruns, par plateforme) ; ordre ambisonique 1, 2 ou 3 (écoute contre coût) ; justesse
et vitesse des décodeurs Opus jeunes ; FDN contre convolution partielle ; rayons sur GPU de fond (gain contre concurrence avec le rendu, que le guide de Steam Audio signale).

---

## 4. Ce que les designs déjà écrits doivent prévoir dès maintenant

| Design | Section | À prévoir `[inférence]` |
|--------|---------|--------------------------|
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | §3.4, §3.11, §3.19 | une classe « temps réel » déclarée par `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` (contrainte de temps, groupe de travail, classe de service Windows), sans worker de frame sur son cœur ; le dossier d'`unsafe` est à faire en P6 (`audio_thread_priority` est refusée, MPL-2.0 ; `thread-priority` à essayer) |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | §3.12 | une file sans attente un-à-un (`rtrb`, MIT ou Apache-2.0) offerte par le socle : réseau, audio et entrée en ont besoin |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | §3.3, §3.12 | l'horloge audio comme source d'horloge extérieure ; la dérive entre horloge image et horloge audio se corrige sur le début des sons, jamais en rééchantillonnant en jeu (B-AUD-10) |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | réglage `frame.effects.late_max_ms` | 100 ms est proche du seuil de détection (§2.1) : « à mesurer en P6 », plus un réglage du fondu de correction d'un son annulé |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | temps (DEC-181) | commande datée en échantillons et sur le temps de séquence ; durée de bloc en cadence rationnelle (§2.15) |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | types | réglages par plateforme (bloc de départ, bloc maximal, cible de sonie) ; unités décibels et échantillons |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | composants, pistes | émetteur, auditeur, zone et matériau acoustiques en données, sans `Arc` ; une piste « son » est cible + propriété + courbe |

---

## 5. Où le reste se range dans le plan

Voir §7 : la liste, chantier par chantier, tient lieu de table de rangement.

---

## 6. Dix recommandations

1. **Écrire notre graphe audio sur la couche de périphériques `cpal` sans son option `realtime`.** Ni kira ni Firewheel : tous deux dépendent de
   `triple_buffer` (MPL-2.0). Reprendre leurs idées, pas leur code (§2.2).
2. **Remplacer l'échange de tampons par des files sans attente de petites structures copiables** (`rtrb`) dans les deux sens ; l'audio ne détruit jamais ce
   qu'il a reçu (§2.2).
3. **Rendre dans le rappel du périphérique ; tout le lourd dans des fils de fond avec tampon d'avance** ; taille de bloc lue au démarrage, adaptée aux
   sous-alimentations, jamais figée (§2.1). Le dossier d'`unsafe` de la priorité temps réel est écrit en P6 (§2.1).
4. **Dater chaque commande sonore** (échantillon exact, temps de séquence) ; l'horloge du périphérique est l'horloge de l'audio ; le jeu ne dit jamais « maintenant »
   (§2.8, §4).
5. **Opus pour tout** (musique, dialogue, voix réseau) ; décodeurs en Rust sûr, choisis par un banc de conformité et de débit ; `lewton` et `claxon` pour
   Vorbis et FLAC ; décodage hors du rappel (§2.3).
6. **Spatial hybride** : HRTF directe pour une trentaine de sources proches, ambisonique d'ordre 1 à 3 en champ commun avec rendu MagLS pour le reste, objets de la
   plateforme (Atmos, Sonic, Apple) par modules qui s'allument seuls ; HRTF sous licence ouverte, fichiers SOFA de l'utilisateur acceptés ; pas de personnalisation par
   photo avant avis sur les brevets (§2.4).
7. **Propagation en trois niveaux** : graphe de zones et portails partagé avec les PNJ ; occlusion et diffraction par rayons groupés ; réverbération FDN paramétrée par
   des rayons et des sondes cuites au cook ; cuisson sur GPU de fond ; ne pas reproduire le codage paramétrique de champ d'ondes (US 9,510,125, actif) avant avis (§2.5).
8. **Voix : audibilité estimée hors du rappel, trois niveaux de détail, bus de zone pour les foules, mélange SIMD des voix légères, coût à zéro pour le silence** (§2.6).
9. **Mixage en données de projet** : bus, instantanés, ducking, chaîne latérale, mesure de sonie intégrée, cibles par plateforme ; un éditeur de mixage et un auditeur qui dit
   pourquoi un son est inaudible (§2.7, §2.12).
10. **Un seul graphe pour le jeu et le cinéma** : le rendu hors temps réel image par image, déterministe, multipiste, avec LTC, sans périphérique ; GPU pour la cuisson, la
    convolution longue et le modal massif, **jamais** pour le mixage final (§2.13, §2.15).

---

## 7. Changements proposés, chantier par chantier (ils tiennent lieu de table de rangement)

- **P1 (en premier)** : classe de fil temps réel déclarée (§3.19 existant) ; file sans attente un-à-un au socle ; commande datée en échantillons ; horloge audio comme source extérieure,
  jamais de rééchantillonnage en jeu ; réglages audio par plateforme ; mesure de `frame.effects.late_max_ms` et fondu de correction.
- **P2** : le répartiteur prend les travaux audio à version GPU en fond ; chemins à mémoire unifiée et séparée écrits (DEC-173).
- **P3, P10** : scène de rayons partagée avec l'acoustique.
- **P4** : transcodage Opus au cook, segments audio dans le conteneur, sondes acoustiques cuites, paramètres modaux, matériaux acoustiques.
- **P5** : rayons groupés pour l'audio, événements de contact (force, matériau, vitesse), matériaux acoustiques liés aux matériaux physiques.
- **P6** : `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` complet ; bancs de latence, rappel, voix, allocations, décodeurs ; dossier d'`unsafe` de la priorité temps réel ; décision rappel contre fil séparé.
- **P6** : zones sonores d'ambiance, vent, eau.
- **P6** : graphe de zones partagé, événements de bruit, délai de réaction (T-IA-7).
- **P6** : mode hors temps réel, suite de longueurs de bloc, export multipiste, LTC, IAMF.
- **P7** : jouer par événement nommé, jamais par fichier.
- **P8** : éditeur de mixage, auditeur, rayons visibles, sonie.
- **P8** : `AudioWorklet` (bloc de 128), spatial Web, limites des fils partagés.
- **P9, P9** : événements de présentation à clé stable ; voix Opus et suppression de bruit.
- **P9** : LTC, horloge de studio, audio sur IP en module éteint `[non vérifié pour les normes]`.
- **P11** : audio minimal des configurateurs.

---

## 8. Bancs proposés (sur la machine de mesure, un seul à la fois)

Chaque banc publie sa machine, sa commande et son commit (règle « chiffre non reproductible »). **Aucun chiffre n'est donné ici.**

| Banc | Question | Mesure |
|------|----------|--------|
| **B-AUD-1** `bench/audio-latence` | retard de l'événement de jeu à l'échantillon remis au périphérique | boucle avec un microphone ou une sortie numérique rebouclée ; par taille de bloc ; médiane, 95e et maximum |
| **B-AUD-2** `prep-audio-rappel` | le rappel tient-il à 120 images par seconde sous charge ? | gigue du rappel, sous-alimentations, temps maximal d'un bloc ; avec la frame à pleine charge sur tous les cœurs ; `rtsan` et compteur d'allocations |
| **B-AUD-3** `prep-audio-voix` | coût par voix (directe, HRTF, ambisonique d'ordre 1, 2, 3) et nombre de voix à 50 % du budget du bloc | par processeur ; SIMD |
| **B-AUD-4** `prep-audio-virtuel` | coût d'une scène de 10 000 émetteurs dont 40 audibles | CPU du rappel et du fond |
| **B-AUD-5** `prep-audio-decodeurs` | `opus-decoder`, `opus-rs`, `ruopus`, `lewton`, `claxon` contre la référence en C | conformité (vecteurs RFC 8251), débit, mémoire, bloc le plus lent |
| **B-AUD-6** `prep-audio-propagation` | rayons par seconde et latence de l'occlusion ; FDN contre convolution en qualité (écoute ABX) et en coût | sur CPU et sur GPU de fond ; concurrence avec le rendu |
| **B-AUD-7** `prep-audio-gpu` | lancement de noyau, modal 1 M de modes, convolution longue tête-queue, HRTF de masse | médiane et 95e centile, avec attente active ou par sommeil, mémoire unifiée ou séparée |
| **B-AUD-8** `prep-audio-ordre-ambisonique` | ordre 1, 2, 3 + MagLS : qualité perçue contre coût | écoute à l'aveugle sur HRTF ouvertes ; hors machine |
| **B-AUD-9** `prep-audio-hors-temps-reel` | rendu cinéma : débit en multiples du temps réel et déterminisme bit à bit | sur 1 h de son, 1 000 pistes |
| **B-AUD-10** `prep-audio-horloge` | dérive de l'horloge audio contre l'horloge image sur 24 h ; suite de blocs à 24000/1001 | échantillons perdus ou en trop ; code temporel |
| **B-AUD-11** `prep-audio-appareils` | changement d'appareil en jeu (câble, Bluetooth) | durée de coupure, absence de claquement |
| **B-AUD-12** `prep-audio-repos` | « mode repos » : réveils par seconde et énergie, avec et sans bloc agrandi | sur portable, sous Windows partagé aussi |

---

## 9. Questions pour le mainteneur (la recommandation d'abord)

1. **Moteur de mixage : écrit chez nous, ou exception pour `triple_buffer` ?**
   *Recommandé : écrit chez nous sur `cpal` sans l'option `realtime`* (kira et Firewheel dépendent tous deux d'une crate MPL-2.0). Alternative : une exception nommée dans
   `deny.toml` pour une petite crate. Conséquence : plus de travail, mais aucune licence refusée et un contrat temps réel que nous prouvons.
2. **Spatial : modules d'objets de plateforme (Atmos, Sonic, Apple) par les API du système, sans SDK de Dolby ou DTS ?**
   *Recommandé : oui.* Le SDK fermé ne sert pas, l'API du système rend ces formats ; le moteur garde son propre rendu HRTF et ambisonique pour tous.
3. **Acoustique : rayons et sondes cuites maison, sans simulation d'ondes de style Triton ?**
   *Recommandé : oui, jusqu'à l'avis du conseil sur US 9,510,125 (actif jusqu'à 2034 d'après Google Patents).* Une bibliothèque C++ de Valve (Steam Audio, Apache-2.0)
   resterait un module **comparateur** éteint, hors du moteur livré, car « tout en Rust ».
4. **HRTF personnalisée par photo ou mesure ?**
   *Recommandé : non en première version* (brevets Dolby et autres) ; on offre des profils ouverts et l'import de fichiers SOFA. À revoir après avis.
5. **Données de HRTF sous licence de données avec attribution (CC BY 4.0) acceptées ?**
   *Recommandé : oui*, si leur licence est relue (HUTUBS ou SADIE II). La liste blanche de `deny.toml` ne vise que le code.
6. **Décodeurs Opus : accepter des crates à version 0.1.x après un banc de conformité, ou écrire le nôtre depuis la RFC 6716 ?**
   *Recommandé : banc d'abord (B-AUD-5), puis garder, corriger ou écrire ; jamais `symphonia`.*
7. **Sonie : cibles par défaut de la console et du portable (−24 et −18 LKFS) ?**
   *Recommandé : oui, en réglage par plateforme*, avec relecture du texte de Sony avant d'écrire le design (mes sources sont secondaires).
8. **Voix en réseau : module `voice` éteint par défaut, Opus et RNNoise (BSD-3) en base, annulation d'écho à choisir ?**
   *Recommandé : oui*, après relecture des données d'entraînement de RNNoise.
9. **Un outil de conception sonore propre au moteur, sans pont vers Wwise ni FMOD ?**
   *Recommandé : oui* : ces SDK ont des licences commerciales ; un pont resterait un module externe, non livré.
10. **Mode repos qui change la taille du bloc (économie d'énergie) ?**
    *Recommandé : oui, à mesurer* ; sous Windows, le moteur partagé peut refuser un changement de période.

---

## 10. Ce qui n'est pas vérifié

- **Documentation de Wwise et FMOD** (403, page vide) ; **page d'Apple** sur les groupes de travail et PHASE (titres seuls) : fonctions connues par résumés ou de mémoire.
- **Brevets** : aucune revendication lue ; dates et états de Google Patents (« supposition »). Aucune analyse de libre exploitation.
- **Steam Audio** : aucun chiffre de coût publié ; « plus de 100 fois » (bêta 15) ancien et de vendeur ; code ouvert dès la 4.5.2 vu dans un résumé.
- **Coût de la convolution HRTF** : aucun banc indépendant ; le conseil de 32 à 64 émetteurs est celui d'un auteur de crate.
- **Licences de données de HRTF** : ARI et IRCAM non trouvées ; « apache2.0 » de SADIE II vu sur la notice Zenodo seule.
- **Sonie** (ASWG-R001), **Bluetooth**, **seuils ITU-R BT.1359** : sources secondaires, textes non relus ; les seuils concernent la télévision.
- **Décodeurs Opus en Rust** : conformité annoncée par les auteurs ; `lewton` et `claxon` ne sont plus mis à jour.
- **`cpal` `realtime` → `audio_thread_priority`** : déduit du CHANGELOG ; **`thread-priority`** : couverture macOS, MMCSS et `rtkit` non établie.
- **Consoles, Android (Spatializer, MMAP), Web (fils partagés), casques OpenXR** : seules les informations publiques ou le guide lu sont cités.
- **AAC et MP3 (brevets)**, **audio sur IP**, **annulation d'écho**, **modèles de suppression de bruit**, **NVIDIA VRWorks Audio** (date, état) : non vérifiés.
- **Mesures GPU de Skare (DAFx24)** : deux machines, un plug-in de station audio ; elles ne valent pas pour d'autres matériels ni pour un moteur de jeu.
- **Aucune mesure de notre moteur** n'est donnée : tous les chiffres sont publiés.
