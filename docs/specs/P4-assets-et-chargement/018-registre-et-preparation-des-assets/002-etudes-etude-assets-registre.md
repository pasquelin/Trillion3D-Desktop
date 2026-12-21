# Étude du registre et de la préparation des assets (état de l'art au 18 décembre 2026)

Étude de recherche et développement (DEC-140, DEC-313, DEC-323), écrite avant la spec `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/`. Elle complète `001-etude-reference.md` (ce que fait Unreal, lu dans son source) et ne refait pas l'étude de 017. Elle n'écrit ni spec, ni design, ni code.

## Parties du document

| Partie | Contenu |
|---|---|
| [003-etudes-etude-assets-registre-builds-incrementaux-et-caches.md](003-etudes-etude-assets-registre-builds-incrementaux-et-caches.md) | théorie des builds, Buck2, REAPI, sccache, Nix, Salsa, builds « en avant », découpage par contenu, clonage de fichiers, hachage, stockage de l'index |
| [004-etudes-etude-assets-registre-pipelines-des-moteurs-et-chiffres-d-unreal.md](004-etudes-etude-assets-registre-pipelines-des-moteurs-et-chiffres-d-unreal.md) | chiffres publiés par Epic, Unity, Godot, Bevy, O3DE, Far Cry 5, Overwatch, Frostbite, Decima, id Tech, The Machinery |
| [005-etudes-etude-assets-registre-textures-encodeurs-et-import.md](005-etudes-etude-assets-registre-textures-encodeurs-et-import.md) | encodeurs BC7 et ASTC récents, encodage GPU, trois niveaux de qualité, isolation du C/C++ (WebAssembly), import des modèles |
| [006-etudes-etude-assets-registre-surveillance-balayage-et-rechargement.md](006-etudes-etude-assets-registre-surveillance-balayage-et-rechargement.md) | Linux et Windows, démon de Git, coût du balayage, règle « racy », renommages, dossiers protégés et réseau, rechargement à chaud côté producteur |
| [007-etudes-etude-assets-registre-cuisson-reproductible-et-hermetique.md](007-etudes-etude-assets-registre-cuisson-reproductible-et-hermetique.md) | octets identiques, garanties par composant, hermétisme par poignées, protocole de vérification, classes de cuiseurs |

## Comment lire ce document

Chaque affirmation porte une marque : **[Xn]** source (liste en fin de partie ; la lettre dit la partie : B, M, T, W, D) ; **[I]** inférence (mon raisonnement, à confirmer par un banc) ; **[NV]** non vérifié. **Aucun chiffre n'a été mesuré sur notre moteur.** Les chiffres viennent d'autres machines, nommées quand la source les donne. Ne compare pas deux chiffres de machines différentes.

**Budget de recherche (DEC-164).** 43 recherches web et une lecture de page ratée, sur une cible d'environ 90. Aucune requête ne contenait le nom du mainteneur ou du projet, un chemin ou un détail du dépôt. Le source d'Unreal n'a pas été relu : `001-etude-reference.md` suffit.

**Ce qui est déjà couvert ailleurs (renvois, pas de doublon).**

| Sujet | Où |
|---|---|
| Identité 128 bits, index reconstruit, hermétisme, empreinte BLAKE3, deux niveaux de cache | `../017-chargement-des-assets-en-continu/003-…` §2.1, §2.2 |
| Conteneur à blocs de 64 Kio, codecs (zstd, LZ4, GDeflate), RDO, compression neuronale | 017 §2.3 à §2.7 |
| E/S natives, texture virtuelle, rétroaction, rechargement à chaud (côté chargement) | 017 §2.8 à §2.11 |
| Format de la scène, forme résolue, empreintes d'objets, `AssetRef` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (sommaire ; §3.8, §3.10, §3.17) |
| Compilation des shaders (chaîne, paquets signés, surveillance des sources par `notify`) | `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-…` (sommaire) |
| Workspace, outil `xtask`, bancs `bench/` | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-…` (sommaire) |

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

Décisions qui bornent l'étude : **DEC-145** (identité d'asset indépendante du chemin, projet prêt pour le travail en équipe), **DEC-167** (zstd, LZ4, GDeflate sans Oodle ; textures natives avec RDO ; cache d'équipe par petit protocole HTTP à nous), **DEC-295** (deux états, source et version cuite ; surveillance macOS avec passage de rattrapage ; source inchangée par date et taille, empreinte complète en cas de doute ; fichier en cours d'écriture attendu), **DEC-298** (cuisson identique partout pour les modules qui prédisent ou rejouent), **DEC-313** (état de l'art vérifié à chaque design), **DEC-323** (Unreal est le concurrent à battre, jamais un modèle).

**La question.** Quelle combinaison connue fait que la préparation des assets soit : (1) **plus rapide** qu'Unreal sur la cuisson complète et sur la cuisson à vide ; (2) **vraiment incrémentale**, sans recuisson par prudence ; (3) **sans attente** pour la personne qui édite ; (4) **reproductible à l'octet** ; (5) avec des composants sous licence admise (DEC-061) ?

---

## 2. Ce qu'il faut retenir

1. **Unreal publie ses chiffres** (Unreal Fest 2026). Une cuisson **à vide** coûte 28 s sur Lyra, 68 s sur City Sample, **30 min** sur Fortnite. Le coût suit le nombre de paquets. L'incrémental est opt-in, demande une autorisation par classe, et Epic le déconseille pour la livraison. (Partie 004 §1.)
2. **La théorie dit quoi viser** : planificateur suspensif, traces constructives, **coupure précoce**. Un tel système a un coût d'un « rien n'a changé » proportionnel aux **changements**. Buck2 et Salsa le font. Aucun moteur de jeu publié ne l'affiche pour ses assets. (Partie 003 §2, §3, §7.)
3. **Les moteurs concurrents ont presque tous le même défaut** : pas de coupure précoce (Godot réimporte des dépendances inchangées ; Unity l'annonce pour la 6.4 ; O3DE la fait par produit), des clés avec une « version manuelle » (Frostbite), un cache d'équipe fragile par manque de déterminisme (Unity désactive le sien par défaut). (Partie 004 §2 à §7.)
4. **Le déterminisme est un travail, pas un acquis.** Nix, avec un bac à sable strict, plafonne à 93 % (2024). La parade est une **vérification** par double cuisson. (Parties 003 §6, 007 §5.)
5. **Des encodeurs ouverts existent** : astcenc (Apache-2.0, **invariant à l'octet** sur toutes les plateformes), bc7e (Apache-2.0), bc7f (analytique, GPU en 0,147 ms pour 1024² sur une RTX 4070, test tiers). Le principe « aperçu rapide + final lent » existe déjà dans Unreal ; le gain est l'aperçu **sur GPU** et l'identité entre plateformes. (Partie 005.)
6. **Le balayage et la surveillance se règlent** : `getattrlistbulk` coupe 38 à 42 % du CPU d'un balayage (bancs tiers) ; un démon rend le coût presque indépendant de la taille (Git : 0,59 s pour 1 million de fichiers) ; la **règle « racy »** de Git comble la faille de « date et taille » de DEC-295 (3). (Partie 006.)
7. **Aucune interface sans privilège ne donne un journal rejouable** (macOS, Linux, Windows). Le balayage borné reste la vérité ; les évènements ne sont que des indices. C'est DEC-295 (2). (Partie 006 §2.)

---

## 3. La combinaison recommandée et comment elle bat Unreal

Tout est **[I]** : une combinaison à mesurer, pas une promesse.

| # | Technique | Ce qu'Unreal fait [source] | Gain visé (à mesurer) | Source | Pari ? |
|---|---|---|---|---|---|
| 1 | **Cuisson en requêtes mémoïsées** : fonctions pures, clé = BLAKE3(cuiseur, empreinte de son code, réglages canoniques, empreintes des entrées, plateforme) ; **coupure précoce** sur l'empreinte de sortie ; trois niveaux de durabilité (cuiseurs, réglages, sources) | cuisson à vide 28 s / 68 s / 30 min ; évaluation des dépendances en série ; 611 000 paquets recuits par un changement ordinaire de Fortnite [004 M1] | cuisson à vide en **O(changements)** ; un changement qui ne modifie pas la sortie ne se propage pas | 003 B1, B4, B14 ; 004 M1 | oui |
| 2 | **Cuiseurs hermétiques par poignées** (`cap-std`, lint, pas d'accès ambiant) + **mode vérifié** (double cuisson, ARM contre x86) + classes de déterminisme | dépendances captées par réflexion ou déclarées à la main, liste d'autorisation de classes ; « pas d'incrémental pour livrer » [004 M1, M2] | aucune recuisson par prudence ; incrémental permis jusqu'à la livraison si le mode vérifié passe | 007 §4 à §7 | oui, et **décision** (Q2) |
| 3 | **Démon de cuisson + index persistant en mémoire**, évènements comme indices, balayage groupé borné, règle « racy » | reparcours complet de l'arbre à chaque lancement sous macOS [001] | démarrage et « rien n'a changé » indépendants de la taille du projet | 006 §3 à §5 ; 004 M12 | oui |
| 4 | **Rien n'attend** : le résultat demandé arrive par évènement ; en attendant, un **substitut** (texture d'aperçu GPU, maillage simplifié) | cuisson et import sur le thread de jeu en grande partie [001, AST-F1, AST-F10] | l'éditeur ne bloque jamais sur un import, une cuisson ou un encodage | 005 §3, §4 ; 006 §9 | oui |
| 5 | **Textures à trois niveaux** (aperçu GPU, rapide CPU, final avec RDO), encodeurs ouverts invariants ; C/C++ isolé en WebAssembly si le banc le permet | « Fast » et « Final » avec Oodle (fermé, BC seulement) [005 T1] | aperçu en ms ; cache valable entre ARM et x86 ; une panne d'encodeur n'emporte pas l'éditeur | 005 §2 à §5 | oui (vitesse WebAssembly inconnue) |
| 6 | **Cache d'équipe** de forme REAPI (carte d'actions + contenu, BLAKE3, vérification de complétude), éviction par taille et ancienneté, lecture **en place**, restauration par clonage | service Zen ; éviction par âge seul sans plafond de taille [001] | pas de copie ; serveur ouvert remplaçable | 003 §4, §10 | non pour la forme ; oui pour la mesure |
| 7 | **Import hors processus**, graphe d'import comme donnée dérivée du cache, lecture après contrôle de date | bibliothèque FBX tierce dans l'éditeur par défaut ; panne fatale non rattrapée [001, AST-F22] | une panne d'importeur n'arrête pas l'éditeur ; FBX rapide (ufbx : 6,8 s contre 159 s sur 2 Go, M4 Max, banc tiers) | 005 §6 ; 006 §6 | non |
| 8 | **Renommages appariés par identifiant de fichier** | suppression + ajout, hachage du nouveau [001, CL-21] | un déplacement ne coûte aucune lecture | 006 §7 | non |

Les quatre premières lignes portent presque tout le gain. Les lignes 5 à 8 sont des gains réels mais de second ordre sur le temps de cuisson.

**Ce que chaque concurrent fait bien (à ne pas perdre).** Unreal : diagnostic « pourquoi recuit » et contrôle « le saut était-il juste » (à offrir dès le départ). Unity : travailleurs d'import hors processus. O3DE : un processus de fond seul propriétaire du cache. Decima : tout l'index en mémoire. Far Cry 5 : cuisson juste à temps à la demande de l'outil. Git : démon de surveillance qui rend l'état en moins d'une seconde. Bazel et Buck2 : carte d'actions et stockage par contenu.

---

## 4. Ce que les designs doivent prévoir

| Où | Ce qu'il faut prévoir |
|---|---|
| `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (à écrire ; crates `t3dd_asset`, `t3dd_import`, `t3dd_cook`) | requêtes mémoïsées avec coupure précoce et durabilité ; classe de déterminisme par cuiseur ; mode vérifié ; index persistant en instantané immuable + journal ; démon séparé de l'éditeur (selon Q1) ; commandes de diagnostic « pourquoi recuit ? » par asset |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, §3.8, §3.10, §3.17 (P1, validé) | **aucun changement** : `AssetRef` de 128 bits, forme résolue et empreintes d'objets suffisent. Vérifier que l'empreinte d'objet exclut dates, chemins absolus et ordre non canonique (partie 007 §2) |
| Design des shaders (P3, validé) | la compilation d'un shader est **une action** de la cuisson : clé = sources + version de `slangc` + plateforme. Ne pas la refaire ; l'appeler. La surveillance des sources par `notify` existe : la réutiliser, pas la doubler |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` et `tools/check.sh` | lint de CI pour les crates de cuiseurs (`std::fs`, `std::time`, `std::env`, `f32::sin` interdits) ; étape « cuisson vérifiée » ; bancs `prep-*` sous `bench/` |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | chaque seuil de ce document est un **réglage** déclaré avec défaut (règle 4) : nombre d'importeurs, taille de l'échantillon vérifié, seuil du démon, marge « racy », niveaux de texture. Toute action est une commande (règle 3) |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` (017) | le chargeur lit **en place** dans le magasin ; il ne dépend pas d'un dossier « Cooked » copié |
| `docs/regles/03-techniques-de-pointe/` | sur demande seulement : cartes T-IO-4 (ajouter « classe de déterminisme »), T-IO-5 (forme REAPI), T-IO-7 (trois niveaux, voie WebAssembly) |

---

## 5. Où le reste se range dans le plan

| Chantier | Ce qui s'y range |
|---|---|
| P1 | rien de nouveau ; vérifier l'empreinte d'objet (ci-dessus) |
| P2 | capacités GPU pour l'encodage de calcul (Metal, Vulkan, D3D12) ; aperçu de texture sur GPU |
| P3 | panneaux : état de la cuisson, « pourquoi recuit ? », niveau de texture affiché |
| **P4** | tout ce qui précède ; démon, index, cuiseurs, cache, import, surveillance |
| P8, P8 | navigateur d'assets sur l'index ; export web (Basis, DEC-214) ; XUASTC à attendre |
| P6, P6 | cuisson par cellule : mêmes actions, même cache (T-MON-7, `prep-monde-cook`) |
| P7 | mises à jour du jeu livré : découpage par contenu à étudier là (partie 003 §9) |
| P9 | serveur dédié : plateforme de cuisson sans rendu, son ni animation (001, CL-25) |

---

## 6. Bancs de préparation (machine de mesure du moment : M2 Max)

Un banc ne vaut que pour sa machine (DEC-148). Les bancs existants sont complétés, pas doublés.

| Banc | Mesure | Décide | Statut |
|---|---|---|---|
| `prep-cuisson-vide` (nouveau) | coût d'une cuisson sans changement à 10⁴, 10⁵, 10⁶ assets synthétiques ; pente du coût selon le nombre d'assets ; comparaison requêtes mémoïsées contre parcours | architecture §3 ligne 1 ; seuil du démon | à écrire |
| `prep-coupure-precoce` (nouveau) | un changement de source sans effet sur la sortie : nombre d'actions rejouées | coupure par sortie | à écrire |
| `prep-cuisson-cache` (T-IO-4, T-IO-5) | débit BLAKE3 et SHA-256 sur M2 Max et sur un x86 ; recuisson après un réglage ; taux de succès ; déterminisme ARM/x86 ; **ajouter** : restauration par clonage contre copie, découpage par contenu | empreinte, forme du cache | existe : à compléter |
| `prep-reproductibilite` (nouveau) | double cuisson (1 fil contre N, dossiers différents, ARM contre x86) de chaque type d'asset ; **taux d'identité par cuiseur** | classes de déterminisme | à écrire |
| `prep-encodeurs-textures` (complète `prep-textures-qualite` de 017) | débit et qualité (FLIP, PSNR) de bc7f, bc7e, astcenc, aperçu GPU ; **natif contre WebAssembly** (NaN canonisés) ; identité M2 Max contre x86 | trois niveaux ; voie A ou B (partie 005 §5) | à écrire |
| `prep-balayage-demarrage` (nouveau) | `getattrlistbulk` contre `readdir` + `stat`, 1 à 16 fils, 10⁵ et 10⁶ fichiers ; cas d'un dossier de 10⁶ fichiers | balayage borné, nombre de fils | à écrire |
| `prep-surveillance-pertes` (nouveau) | tempête d'évènements (extraction de 10⁵ fichiers) : pertes, relectures demandées, latence ; **essai sur machine propre** : dossier protégé sans consentement ; partage SMB | `[à vérifier]` de 001 ; partie 006 §8 | à écrire |
| `prep-racy-date-taille` (nouveau) | écritures rapides de même taille : faux « inchangé » avec date + taille seules, puis avec la règle §5.4 de la partie 006 | définition du « cas de doute » | à écrire |
| `prep-editeur-index-assets` (T-EDI-10) | index à 10⁶ assets : instantané + journal, redb, SQLite ; temps de la première image utile | stockage | existe : à compléter |
| `prep-import-isole` (nouveau) | lot de 10² à 10³ assets : importeur en processus séparé contre interne ; ufbx et glTF ; panne simulée | import hors processus | à écrire |
| `prep-rechargement` (T-IO-11) | délai « fichier enregistré → écran » ; **ajouter** : nombre d'évènements « rechargé » à sortie inchangée | coupure précoce côté rechargement | existe : à compléter |

---

## 7. Ce qui n'est pas vérifié

- **Chiffres d'Epic** : transcription automatique de la vidéo ; le titre dit 5.7 et l'orateur dit « prêt en 5.8 ». À relire sur la vidéo. (004 §1.1.)
- **Frostbite** : diapositives lues sur un site tiers, date et événement non confirmés. **Overwatch** : une seule page lue. **Far Cry 4** : résumé seulement. **id Tech** : rien de public trouvé sur ses clés de cache. **Decima** : résumé de la conférence seulement.
- **Licences non lues** : `fastcdc`, `notify-debouncer-full`, `file-id`, `fbx-rs`, `imgio`, `rusty_dds`, GACL (Microsoft), Spark (Ludicon), Tellusim, `dirwalk`, O3DE. Le tableau « licences » de la partie 003 et de la partie 005 dit lesquelles sont lues.
- **WebAssembly** : vitesse relative aux encodeurs natifs **inconnue** ; surcoût de la canonisation des NaN non chiffré.
- **macOS** : un évènement FSEvents est-il livré pour un dossier protégé sans consentement ? Que fait un partage SMB ? Latence réelle d'un évènement ? Traçage des lectures sans privilège ? Bac à sable de `sandbox-exec` ? Rien d'écrit trouvé ; essai nécessaire.
- **Windows** : règle de partage d'ouverture exclusive comme preuve de fin d'écriture ; non relue.
- **Linux** : limite par défaut des watches `inotify` selon la distribution ; Git 2.55 avec démon inotify (source secondaire).
- **Unreal** : l'absence de coupure précoce sur la sortie est une **lecture** de `001-etude-reference.md`, pas une constatation dans le code.
- **Unity 6.4** : le changement d'identifiant d'import est « prévu » à la date du billet (2025-10-20).
- **Tous les chiffres sont publiés par d'autres, sur d'autres machines. Aucun n'est une mesure de notre moteur.**

---

## 8. Questions pour le mainteneur (recommandation en premier)

**Q1 — Le cuiseur est-il un démon séparé ou un module de l'éditeur ?** A (recommandé) : **démon séparé** lancé par l'éditeur, la ligne de commande et la CI ; il garde l'index et les évènements vivants quand l'éditeur se ferme, travaille en priorité basse, et partage son état. Le premier appel après un démarrage à froid coûte cher (Git : 17,9 s contre 1,06 s ensuite), donc il doit **rester vivant**. B : intégré à l'éditeur (plus simple, mais l'état meurt avec la fenêtre).

**Q2 — La version livrée peut-elle être cuite de façon incrémentale ?** A (recommandé) : **oui, seulement si le mode vérifié passe** (cuiseurs de classe « identique », double cuisson d'un échantillon, ARM contre x86). B : **recuisson complète obligatoire** pour livrer, comme Epic le conseille.

**Q3 — Comment employer les encodeurs C et C++ (astcenc, bc7e, Basis) ?** A (recommandé) : **WebAssembly d'abord**, par un runtime en Rust : octets identiques sur toute plateforme, panne isolée, aucun `unsafe` chez nous ; un banc mesure la vitesse, et si elle est trop basse la voie B reste pour la **vérification**. B : liaison native par crate-frontière (vitesse maximale, `unsafe` à justifier selon DEC-083). C : encodeurs en Rust pur (jeunes, 3 à 20 fois plus lents d'après deux sources tierces).

**Q4 — Qu'est-ce qu'un « cas de doute » dans DEC-295 (3) ?** A (recommandé) : **la règle de Git** : date et taille égales mais date plus récente que l'instant du relevé (moins la résolution), ou inode ou ctime changé, ou date dans le futur → empreinte complète. B : empreinte seulement si la date ou la taille diffère (laisse la faille « même seconde, même taille »).

**Q5 — Les textures ont-elles un niveau d'aperçu sur GPU ?** A (recommandé) : **oui, trois niveaux** : aperçu GPU en millisecondes, rapide en CPU, final avec RDO ; l'éditeur affiche le niveau courant et le remplace sans qu'on le demande. B : deux niveaux CPU seulement, comme Unreal (moins de code, aperçu en secondes).

**Q6 — Où peut vivre un projet sous macOS ?** A (recommandé) : **hors des dossiers protégés** (Bureau, Documents, Téléchargements, volumes réseau) ; l'éditeur le **dit** à la création et propose un autre emplacement ou la demande d'accès ; un dossier non autorisé est un **état visible**, jamais un dossier vide. B : accepter ces dossiers avec balayage périodique seul.

---

## 9. Récapitulatif des licences relues pour ce sujet (liste blanche de 017 : MIT, Apache-2.0 avec ou sans exception LLVM, BSD-2, BSD-3, ISC, Zlib, BSL-1.0, CC0-1.0, Unicode-3.0)

| Composant | Rôle | Licence lue | Recevable ? |
|---|---|---|---|
| `cap-std` 4.0.3 | poignées de dossier | Apache-2.0 avec exception LLVM, ou Apache-2.0, ou MIT | oui |
| `reflink-copy` 0.1.34 | clonage | MIT ou Apache-2.0 | oui |
| `redb` | stockage de l'index | Apache-2.0 ou MIT | oui |
| `heed` (LMDB) | stockage de l'index | MIT + licence OpenLDAP du code LMDB | non (OpenLDAP hors liste, inférence) |
| `salsa` 0.29.0 | modèle de requêtes | Apache-2.0 et MIT | oui (étiqueté expérimental) |
| astc-encoder | encodeur ASTC | Apache-2.0 | oui (C++ : voie Q3) |
| bc7e, Basis Universal | encodeurs BC7, universel | Apache-2.0 | oui |
| `bc7enc_rdo` | RDO du BC | MIT ou domaine public (source de 2022) | oui, branche MIT |
| `block_compression` 0.11.0 | encodeur GPU | MIT | oui |
| `intel_tex_2` | BC1-7 | MIT ou Apache-2.0 | oui |
| ufbx, crate `ufbx` | lecture de FBX | MIT ou domaine public | oui (C : voie Q3) |
| `gltf` | lecture de glTF | Apache-2.0 (dépôt) | oui |
| Wasmtime | exécution de WebAssembly | Apache-2.0 avec exception LLVM | oui (taille de la dépendance : à peser) |
| bazel-remote, Buildbarn, BuildBuddy (cœur) | **services** de cache | Apache-2.0, Apache-2.0, MIT | sans objet (services) |
| NativeLink | service de cache | FSL-1.1-Apache-2.0 | non |
| Oodle | encodeur, compression | commerciale | non (DEC-167) |
