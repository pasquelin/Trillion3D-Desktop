# Étude R&D : le code de jeu en Rust, son rechargement, et les mécaniques que le moteur offre

| | |
|---|---|
| **Sujet** | écrire et recharger le code de jeu d'un moteur tout en Rust ; les mécaniques courantes que le moteur fournit comme systèmes |
| **Date de l'étude** | 2026-11-18 |
| **Demandée par** | l'agent qui conduit le chantier (DEC-140, DEC-150) |
| **Chantier principal** | P7 (`docs/plan/P7-code-de-jeu.md`), avec P1, P5, P6b, P6d, P6e, P9 pour ce qu'ils doivent prévoir |
| **Spec couverte** | `docs/specs/script-et-code-de-jeu.md` |
| **Recherches** | 40 appels (36 recherches et 4 lectures de page) ; aucun refus pour cause de limite |

Légende des marques, comme dans les autres études : **source** (page, publication ou
documentation nommée), **inférence** (mon raisonnement pour notre moteur), **non vérifié**
(résumé, page non lue, ou souvenir). Aucun chiffre ici n'est une mesure de notre moteur.
Plusieurs résultats de recherche viennent de blogs ou de miroirs : je le dis quand le
chiffre en dépend.

---

## 1. Ce qui est décidé, et la question que l'étude tranche

**Décidé par le mainteneur** (tout est dans `docs/plan/decisions.md`) :

- DEC-010 : aucun script visuel, aucun C++ ; tout, jeux compris, s'écrit en Rust. Seuls les
  shaders y échappent.
- DEC-016 et DEC-041 : WebAssembly reste disponible pour exécuter du code de jeu *Rust*
  compilé vers WASM ; c'est aussi la voie de l'export web.
- DEC-042, DEC-083, DEC-086 : charger du code à chaud demande `unsafe` ; seule une
  crate-frontière inscrite peut en porter, et seulement après une recherche sur le web
  d'une solution qui s'en passe.
- DEC-101 : chaque fonctionnalité est un module que le projet choisit ; non choisi, il
  n'est pas dans le jeu livré ; choisi mais éteint, il ne coûte rien.
- DEC-136 : tout est multijoueur par défaut ; un monde qui fait foi ; le code de jeu ne teste
  jamais « en réseau ou non » ; photo du monde par pas et retour en arrière pour la
  prédiction ; DEC-132 : toute action en jeu est une commande.
- DEC-173 : un répartiteur CPU/GPU ; la simulation qui doit être identique reste sur le CPU.
- DEC-190 : le moteur fournit le système, le jeu écrit les comportements, quelques
  comportements de base sont livrés en module éteint et en exemples. C'est le modèle que le
  mainteneur demande ici de reprendre pour les mécaniques de jeu.
- DEC-195 : le contenu d'une cellule se partage en autorité (rejouée, dans la photo) et
  présentation (hors photo) ; sauvegarde par écarts de cellule (T-MON-15).
- DEC-148 et DEC-142 : aucune plateforme n'est la référence ; une fonction absente est
  écrite et bloquée seulement là où le matériel manque, visiblement.

**Déjà acquis par les designs de P1** (lus, non modifiés) :

- `core.md` §3.7 : un cycle de vie en six étapes (`declare`, `prepare`, `install`, `trim`,
  `settings_changed`, `stop`), les mêmes au démarrage, à l'allumage par commande et, plus tard,
  au rechargement.
- `frame.md`, lignes D10 : le lot de service réinstalle un graphe recompilé entre deux pas,
  « le point où se branchera le rechargement à chaud du code (P7) ».
- `commandes.md` §3.4 : le rechargement refera le registre (nouveaux `declare`, nouveau gel,
  nouveau catalogue, `command.catalog_changed`, notification MCP).
- `scene.md` §3.5 et 3.7 : une version de format, une version par type de composant, des pas
  de migration déclarés et testés, un document plus récent refusé ou lu en partie ; les champs
  `saved` seuls entrent dans un fichier.
- `ecs.md` : clés de composants par ordre d'inscription, `StableId`, types désignés par des
  noms stables hors du processus (P8b, P9).
- `reglages.md` : une prise d'effet « rechargement » déclarée avec sa cible (`module`, `scene`,
  `resource`, `host`).

**La question que l'étude tranche.** Comment un jeu écrit en Rust se modifie pendant qu'il
tourne, sur toutes les plateformes, sans `unsafe` superflu et sans lâcher les 120 images par
seconde ; et quelles mécaniques de jeu le moteur doit-il offrir en systèmes pour que le jeu
n'écrive que ses comportements, sans les refaire à chaque projet.

**Ce que l'étude ne refait pas** : l'IA des PNJ, la navigation, la perception, les foules
(`etude-pnj-navigation.md`, DEC-170 à DEC-172, DEC-190) ; la physique du personnage
(`etude-physique.md`) ; le réseau (`etude-multijoueur.md`) ; l'interface en jeu
(`etude-interface-jeu.md`) ; le débogage général (`etude-debug.md`). Je les cite quand une
mécanique s'y accroche.

---

## 2. Brevets d'abord

Méthode : sept recherches de brevets (rechargement à chaud, capacités et effets, sauvegarde,
caméra, dialogues et quêtes, échange de bibliothèque, entrées adaptatives, tests rejoués),
puis la lecture de la fiche de deux brevets. **Je n'ai lu les revendications d'aucun brevet
en entier** : les pages de brevet que j'ai ouvertes étaient tronquées. Tout verdict est donc
« non tranché » tant qu'un conseil n'a pas lu les revendications. Les statuts « actif » et
les dates d'expiration viennent de Google Patents, qui les marque lui-même comme des
suppositions, pas des conclusions juridiques.

| Sujet | Brevet ou demande | Titulaire, dates | Ce que j'ai lu | Verdict |
|-------|------------------|------------------|----------------|---------|
| Rechargement à chaud | US 11847433 « Source code editing combining edit and continue with hot reload » | Microsoft Technology Licensing ; dépôt 2021-09-10, délivré 2023-12-19, expiration supposée 2041-12-04, actif (source : Google Patents, page ouverte) | résumé : détecter un changement pendant qu'une application tourne sous un débogueur, choisir entre « modifier et continuer » (application suspendue) et « rechargement à chaud » (application en marche, nouvelles entités en mémoire, anciennes gardées), puis présenter au débogueur la version du source qui correspond au code réellement exécuté | **non tranché**. L'idée est liée au débogueur et au choix entre deux modes selon l'état de suspension ; notre rechargement n'est pas une fonction d'un débogueur. Un conseil lit la revendication 1 avant le design de P7. |
| Rechargement à chaud | US 11249879 « Time-travel debugging with hot code replacement » | indiqué dans les résultats sans titulaire lu | seulement l'extrait : remplacer du code sans repartir de l'état initial, dans un débogueur à voyage dans le temps | **non tranché** ; à lire si le débogage de P7 propose un rejeu avec code changé. |
| Remplacement en ligne | US 6154878 (interface mandataire entre l'application et l'implémentation, état sauvé et restauré) ; US 6199203 (HP, mémoire de composants remplaçables) ; US 7886287 (mise à jour de processus en marche) ; patch de fonctions en usage de Microsoft (US 2004/0107416) | dépôts de la fin des années 1990 et des années 2000 ; **dates non lues** | extraits seulement | **non tranché**. Probablement échus vu leur âge (**inférence**, dates non lues). Ils décrivent justement les approches « table de redirection » et « échange de bibliothèque dynamique » ; leur âge laisse penser qu'elles sont libres, mais je ne l'ai pas vérifié. |
| Capacités et effets de jeu | aucun brevet trouvé | — | une recherche, qui n'a rendu que de la documentation d'éditeurs de moteurs | **non tranché**. Une recherche ne prouve pas l'absence. Les attributs à valeur de base et valeur courante, les modificateurs additifs, multiplicatifs ou de remplacement, les effets instantanés, durables ou infinis, et les étiquettes hiérarchiques sont documentés publiquement depuis des années (source : documentation de l'éditeur et un portage Unity open source trouvés) ; ce sont des idées anciennes et répandues. |
| Sauvegarde | US 6811490 « System and method for saving game data » (deux copies de l'état, on écrase l'une par la nouvelle en vérifiant) ; US 5971856 (sauvegarde de la progression en éléments communs et distincts) ; US 8517839 (sauver l'état d'exécution indépendamment de la progression) ; US 2006/0148571 (historique pour se « réacquaintancer » à la reprise) ; US 2015/0298003 (point de contrôle puis menu quitter) ; Sony, états de sauvegarde en temps réel et points de saut partagés dans le nuage (demande, d'après la presse) ; « sauvegarde, transfert, reprise pour le jeu en nuage » (US 2021/0038983) | **dates de dépôt non lues** pour la plupart | titres et résumés | **non tranché**. Notre écriture atomique (fichiers provisoires, renommage, version précédente gardée, `persist.backups_kept` de `scene.md`) ressemble à « deux copies » (US 6811490), brevet que son âge probable (dépôt vers 2001, **inférence**) rend sans doute échu. La demande Sony et le nuage sont à lire avant tout module de sauvegarde partagée. |
| Caméra | CA 3056269 C « Method and system for automated camera collision and composition preservation » (famille WO 2018/167319) | Unity IPR ; priorité 2017-03-17, expiration supposée 2038-03-16, actif (source : Google Patents, page ouverte) | revendication 1 d'après le résumé de la page : un module de composition garde une partie du sujet dans une « zone cible » de l'écran de la caméra en réorientant celle-ci ; il définit une **limite douce et une limite dure** autour de la zone ; quand le sujet entre dans la bande entre les deux, il fixe un **temps de suivi dépendant de l'écart** et réoriente la caméra dans ce temps | **non tranché, et le seul risque net de cette étude.** Une zone morte avec zone douce et limite dure est le cadrage classique de plusieurs moteurs. Équivalent américain **non cherché**. Voir §3.9 et la question Q1. |
| Caméra | US 7,470,195 et US 8,523,677 (Microsoft : passage entre vue « explorateur » et vue « prêt » selon l'état du jeu) ; US 9,327,191 (Nintendo : la caméra pivote en vue d'épaule quand le personnage vise à l'arc) ; EP 2030661 (zone de collision autour du point de vue, déplacement quand un obstacle y entre) | dates non lues | extraits | **non tranché**. Vues liées à l'état de visée ou de tir : notre caméra n'a pas à décider d'un mode par état de visée *dans le moteur* ; le jeu l'écrit. La zone de collision autour du point de vue est un lancer de forme, technique générale publiée par la documentation de plusieurs moteurs (source : documentation Godot, bras à ressort). |
| Dialogues et quêtes | WO 2025/006277 « Generative narrative game experience with player feedback » | Microsoft Technology Licensing ; dépôt juin 2024 (d'après la presse) | un article de presse seulement, pas le texte | **non tranché**, **non vérifié**. Concerne la génération par modèle ; notre dialogue est un graphe de données écrit par une personne. À relire si un module de dialogue à modèle de langage existe un jour (DEC-172 pose déjà le modèle de langage en module facultatif, éteint). |
| Entrées | demande Sony d'un système d'IA qui adapte les entrées d'une manette selon l'intention et les limites du joueur ; demande « gestes mains libres » (US 2022/0241688) | titulaires et dates non lus pour la seconde | actualité de presse seulement | **non tranché**. Notre remappage d'actions et les bascules automatiques ne sont pas une IA d'intention ; **ne pas écrire** d'inférence d'intention des entrées sans lecture. |
| Tests | aucun brevet trouvé sur l'enregistrement et le rejeu d'entrées avec points de contrôle | — | une recherche, rien d'autre que des articles | **non tranché**. |

Le tableau ci-dessus est ce qu'une recherche d'une demi-journée trouve, pas une analyse de
liberté d'exploitation. La règle du dépôt reste : ce qui est « non tranché » ne s'écrit pas
tant que le conseil n'a pas lu (comme pour les brevets de l'étude PNJ, DEC-172).

---

## 3. L'état de l'art, partie 1 : écrire et recharger le code de jeu

### 3.1 Les trois familles de rechargement

Recharger du code de jeu « à chaud » veut dire : le jeu tourne, on change une ligne, on voit
l'effet sans repartir de zéro. Trois façons existent en Rust.

**(a) Table de sauts et correctifs binaires.** Chaque appel de fonction du jeu passe par une
table de pointeurs ; un outil compile seulement ce qui a changé, le lie aux adresses du
programme en marche, et envoie une nouvelle table ; le programme saute désormais vers le
nouveau code. C'est ce que fait **Subsecond**, de l'équipe Dioxus.

- Source : documentation de la crate `subsecond` 0.7.10 (docs.rs) : appels « routés par une
  table de sauts », outil externe qui compile le changement et envoie la table ; Subsecond ne
  modifie pas lui-même la mémoire du processus, l'application a besoin d'une intégration
  d'exécution ; activé seulement quand `debug_assertions` est vrai (« aucun surcoût en
  release »).
- Limites écrites par la documentation (source, même page) : seule la crate « de tête »
  (celle de `main`) est corrigée, les changements dans les autres crates sont ignorés ; les
  variables globales nouvelles sont possibles mais leurs destructeurs ne tournent jamais ; les
  variables locales aux fils de la crate de tête **reviennent à leur valeur initiale à chaque
  correctif** ; **changer la disposition d'une structure n'est pas géré** (le cadriciel doit
  jeter l'ancien état ou le recréer ; Dioxus le reconstruit de zéro) ; les pointeurs de
  fonction ne sont pas versionnés.
- Plateformes listées par la même page (source) : Android (arm64-v8a, armeabi-v7a), iOS
  (arm64) **seulement sur simulateur** (les appareils sont bloqués par la signature du
  code), Linux (x86_64, aarch64), macOS (x86_64, aarch64), Windows (x86_64, arm64),
  WebAssembly (wasm32).
- Chiffre : la page dit que « ThinLink », l'éditeur de liens maison qui produit les tables,
  peut ramener une compilation incrémentale « sous 500 ms » avec un profil de développement
  optimisé. **Aucun matériel n'est donné** : c'est un chiffre de l'auteur, pas un banc
  reproductible. Les notes de version 0.7 de Dioxus (nov. 2025, d'après un article de presse)
  disent toujours « expérimental ».
- Licence : l'index docs.rs affiche `MIT OR Apache-2.0` (source). Les deux sont dans la liste
  blanche de `deny.toml`. **Non vérifié** : la licence de l'outil en ligne de commande qui
  pilote la compilation.
- Intégration à Bevy (source : notes de version de Bevy 0.17 et 0.18) : la fonction
  « correctif à chaud » de Bevy a été ajoutée à la 0.17 et reste dans la 0.18 sous une
  option de compilation `hotpatching` (source : liste des options de Bevy 0.18.1) ; la crate
  communautaire `bevy_hotpatching_experiments` 0.4 (compatible Bevy 0.18) ajoute un attribut
  `#[hot]` sur les systèmes. Pas de présentation officielle trouvée sur l'état de maturité
  en 0.18 : **non vérifié**.

**(b) Bibliothèque dynamique rechargée.** Le code de jeu est une bibliothèque (`dylib` ou
`cdylib`) que l'hôte charge, surveille et recharge quand le fichier change.

- **`hot-lib-reloader`** (crate, source : docs.rs) s'appuie sur `libloading`. Il exige que le
  code rechargeable soit dans une bibliothèque, ses fonctions publiques avec `#[no_mangle]`,
  et signale lui-même ses limites : **pas de changement de signature**, la modification de
  la structure de types de données casse le rechargement, et les bibliothèques ECS qui se
  fondent sur des identifiants de type sont piégées : modifier la crate qui définit les
  composants peut changer les `TypeId`, les requêtes reviennent alors vides (source : docs de
  la crate, exemple Bevy). Un autre piège (source : le projet voisin `dymod`, docs.rs) :
  libérer une mémoire allouée par un autre module plante si l'allocateur n'est pas partagé.
  Licence : **non vérifié** (je crois MIT, de mémoire).
- **Fyrox** (source : le livre de Fyrox, page « Code Hot Reloading ») le fait de façon
  intégrée : le moteur et le plugin de jeu sont deux bibliothèques dynamiques, construites
  avec `RUSTFLAGS="-C prefer-dynamic=yes"` (sans cela la bibliothèque standard est dupliquée
  et cause « des bogues subtils »), avec un profil `dev-hot-reload` sans optimisation et un
  `release-hot-reload` optimisé, séparés du profil statique pour pouvoir basculer. **L'état est
  gardé en sérialisant les entités du plugin dans un tampon mémoire avant le déchargement, puis
  en les restaurant après** (la plupart doivent implémenter un trait `Visit`) ; ce qui ne se
  sérialise pas (connexions serveur, files de travaux) est restauré par une méthode
  spéciale. Limites écrites : les objets-trait (leurs tables virtuelles pointent dans le code
  déchargé) sont piégés, des objets orphelins peuvent subsister et corrompre la mémoire, et la
  page dit que la fonction est « très nouvelle et expérimentale » et « s'appuie sur des
  fonctions non sûres qui peuvent corrompre la mémoire ». Le code source du module de
  chargement dit que ces plugins dynamiques « sont surtout pour le développement : plus lents
  que le statique, et peut-être non sûrs si les versions du compilateur diffèrent » (source :
  docs.rs `fyrox-impl`). Aucun chiffre de durée n'est donné. Licence : **non vérifié** (je
  crois MIT).
- **godot-rust (`gdext`)** (source : dépôt et fil de discussion) : le rechargement fonctionne
  via un drapeau `reloadable` du fichier d'extension, avec un exemple testé ; des échecs sont
  signalés (bibliothèque dans le projet, verrou empoisonné au déchargement, rejet côté moteur
  d'un changement de classe parente). Ce qui survit en statiques et fils locaux : **non
  vérifié**.
- **Désavantage de fond** (source : l'article de D. Lattimore sur les `dylib` Rust, 2024,
  mesures de l'auteur) : un `dylib` de Bevy non optimisé exporte environ 300 000 symboles
  contre environ 18 000 optimisé, surtout à cause du partage des génériques activé par défaut
  hors optimisation ; le chargement prend environ 150 ms avec la visibilité par défaut et
  environ 5 ms avec la visibilité « protégée ». Matériel non donné dans le résumé que j'ai lu.
  Il y a aussi des soucis d'éditeurs de liens par plateforme (visibilité protégée refusée par
  d'anciens éditeurs de liens GNU).

**(c) Mondes séparés en WebAssembly.** Le code de jeu est compilé en WASM et exécuté par un
hôte (Wasmtime). Rechargement trivial (on remplace le module), isolation forte, portable,
mais appels hôte ↔ invité plus chers et jeu limité à ce que l'interface expose. **Veloren**
a un système de plugins WASM sur Wasmtime avec trois « mondes » (complet, animation, serveur)
décrits par une interface WIT commune (source : documentation du dépôt de Veloren). Une
première tentative d'intégration avait été abandonnée en 2021 après trois heures parce que
« la plupart des structures de Wasmtime ne sont pas sûres entre fils » (source : bulletin
« This Week In Veloren 70 »). C'est un bon rappel : l'hôte WASM et la parallélisation de
l'ECS sont deux sujets liés.

**Ce que fait Unreal, pour comparer** (source : la spec `script-et-code-de-jeu.md` §4.4,
lecture du code, et un fil de discussion sur Live++) : rechargement historique fragile,
correctif binaire **sous Windows seulement** (Live++, produit commercial de Molecular
Matters, qui agit sur le code machine, source : forum Unreal et page JetBrains). Le défaut
à dépasser est double : une seule plateforme, et un produit fermé payant pour l'obtenir.

### 3.2 Ce qui est gardé au rechargement (l'état)

Le point dur du rechargement n'est pas de remplacer le code, c'est de ne pas casser les
données qu'il manipule.

- Subsecond : les structures qui changent ne sont **pas gérées** (source).
- Fyrox : sérialiser avant, restaurer après (source). Cela marche même si la disposition
  change, à condition que la sérialisation soit tolérante.
- `hot-lib-reloader` : les identifiants de type changent (source).
- Casey Muratori, *Handmade Hero*, reste la référence de l'approche « l'hôte possède la
  mémoire, le jeu est une bibliothèque sans état » (**non vérifié** : de mémoire, pas de
  page lue) ; une page de blog sur le rechargement du jeu *Exile* présente la même idée avec
  une migration par code appliqué à chaud (source : « Exile: Hot Reloading »).

**Inférence pour nous.** Notre design a déjà la bonne forme : l'état de jeu vit dans le
monde de l'ECS, qui appartient au moteur, pas au module de jeu (`ecs.md`). Reste deux
exigences :

1. **Identifier un type par un nom stable, jamais par `TypeId`** pour tout ce qui doit
   traverser un rechargement. `ecs.md` utilise des clés par ordre d'inscription et note
   (§« stable entre processus ») que les noms stables sont pour P8b et P9 ; le
   rechargement est un troisième besoin de la même chose.
2. **Quand la disposition d'un composant change, passer par la voie de la scène** : écrire
   les champs `saved` par la sérialisation de `scene.md`, remplacer le code, relire avec le
   pas de migration de version par type. Le moteur a déjà ce mécanisme (versions par type,
   alias, migrations rejouables, `scene.md` §3.5) ; l'utiliser pour le rechargement évite un
   second chemin de migration (D12) et rend le cas dangereux testable par les mêmes fichiers
   d'or (T-DOC-6).

### 3.3 Le temps de compilation et l'édition de liens

Le critère C-1 (build incrémental sous 5 s) est le plancher que `script-et-code-de-jeu.md`
EX-16 impose. Les leviers publiés :

| Levier | Ce que disent les sources | Réserves |
|--------|--------------------------|----------|
| Éditeur de liens `mold` contre `lld` contre `wild` | Le blog de Lattimore (mars 2024) : lier un programme Rust en 426 ms (mold) contre 899 ms (lld). Son article sur les `dylib` : lier le `dylib` de Bevy non optimisé en 1 975 ms (lld 18), 1 763 ms (mold 2.32.1), 895 ms (wild) ; optimisé : 545, 287, 183 ms. La page de mold (2026, auto-déclarée) dit 4,9 fois plus rapide que lld et 1,9 fois plus rapide que wild en médiane. Les résultats propres à wild (Ryzen 9955HX, lien de Chrome) placent lld à environ 5 fois et mold à environ 2 fois le temps de wild (source indirecte : résumé d'un résumé). | Les sources se contredisent sur l'ordre mold/wild selon le programme et la machine ; **aucune ne porte sur macOS ni sur Windows**. La page de wild dit que le lien incrémental n'est « pas commencé » dans un ancien diaporama et je n'ai trouvé aucune source qui dise qu'il existe. À mesurer ici, par plateforme. |
| Liaison dynamique des dépendances en développement | La documentation de Bevy appelle `dynamic_linking` la réduction de temps la plus efficace ; elle interdit de l'activer pour la livraison. Une réponse isolée (version 0.9.1) cite 14 s tombées à 0,8 s. | Anecdote ancienne. La documentation de Bevy recommande `lld`, et dit que l'éditeur de liens par défaut est aussi rapide sur macOS ; un fil du site de Bevy note que `mold` et `dynamic_linking` s'annulent parfois. |
| Cranelift comme générateur de code de développement | Objectifs de projet de Rust 2025 et 2026 : la génération de code baisse d'environ 20 % sur de gros projets, soit environ 5 % du temps total de compilation à froid ; sur une crate du banc de rustc, le gain va de négligeable à environ 30 %, moyenne 10 à 15 % ; l'objectif 2026 est de doubler le gain. Un compte-rendu LWN : 29,6 s contre 37,5 s en LLVM. Disponible sur nuit (nightly) Linux et macOS x86_64 seulement d'après le dépôt. | Gain modeste, génération de code *plus lente à l'exécution*, canal nightly : à mesurer, pas à promettre. Le moteur doit pouvoir marcher en stable (T-BUILD). |
| ThinLink / Subsecond | Voir 3.1 (a). | Chiffre sans matériel. |

**Inférence.** Aucune de ces sources ne prouve C-1 sur notre dépôt. Le chantier P0 a déjà
l'outillage de mesure (`bench/temps-de-build`) ; le banc `prep-liaison-rechargement`
(§9) répond avec nos crates, sur macOS, et note « conçu sans être mesuré » pour Windows et
Linux.

### 3.4 Une API de jeu stable entre crates, sans générique public

La règle du dépôt interdit le générique dans une API publique entre crates. Cela aide pour
le rechargement, car les génériques sont instanciés dans la crate appelante : une fonction
générique du moteur copiée dans le module de jeu n'est pas remplaçable par un correctif et
gonfle les symboles exportés (voir les 300 000 symboles ci-dessus, dus au partage des
génériques).

Les approches publiées pour une frontière stable entre deux binaires Rust :

- **`abi_stable`** : trois crates (interface, implémentation, utilisateur), refuse de charger
  si les dispositions diffèrent (source : docs.rs ; l'affirmation du refus vient d'un blog,
  **non vérifié**). Version minimale du compilateur annoncée 1.61 (source : docs.rs, une
  page plus ancienne disait 1.46).
- **`stabby`** : types ABI-stables à optimisation de niche, tables virtuelles stables
  générées pour les traits annotés ; numéros de version incohérents entre résultats (4.x,
  5.0.0, 72.x), à vérifier sur crates.io (source : docs.rs).
- **`xabi`** : génère une petite ABI compatible C depuis des traits de l'hôte ; très jeune
  (0.1.x). **Non vérifié** pour tout le reste.
- Dans tous les cas, Fyrox rappelle que **Rust n'a pas d'ABI stable** : c'est pourquoi le
  statique est le défaut en livraison (source : docs de `fyrox-impl`).

**Inférence.** Le rechargement de développement n'a pas besoin d'une ABI stable : on
recompile hôte et module avec **la même version du compilateur et les mêmes options**, et on
refuse le chargement si l'empreinte (version du compilateur, options, empreinte du
catalogue d'API) diffère. L'API entre moteur et jeu se décrit alors par des
**descripteurs de données** (nom stable, signature, accès déclaré) et des **poignées**,
jamais par des génériques ni des objets-trait créés des deux côtés. C'est aussi ce qui rend
l'API exposable à WASM (DEC-041) et à l'export web.

### 3.5 Modules de jeu au choix du projet (DEC-101)

`core.md` §3.7 fixe six étapes pour tout module. Les mécaniques de la partie 2 (caméra,
entrées, inventaire, sauvegarde, dialogues, quêtes, capacités) sont des modules comme les
autres : crate séparée, option de compilation, étapes `declare` à `stop`, coût nul éteint.
Ce que le rechargement exige en plus (**inférence**) : un descripteur de module doit dire
s'il est **rechargeable** (oui pour le code de jeu, non pour le noyau), sur quelles
plateformes, et rendre à `stop` toutes les ressources, y compris les abonnements de
commandes, comme `commandes.md` §3.4 le prévoit pour le registre.

Un autre levier de modularité, publié : le moteur Bevy sépare désormais deux familles
d'événements, les **messages** (file tamponnée, lue par les systèmes, « pull ») et les
**événements d'observateur** (poussés, ciblés sur une entité, qui se propagent) ; une
refonte de 2025 (PR 20731) a séparé les concepts parce que « les deux passaient par le
même chemin » et qu'un coût subsistait (la liste des composants copiée à chaque appel d'un
observateur) (source : tutoriel et discussion de conception, miroirs ; aucun chiffre de
performance trouvé). Voir §4.8.

### 3.6 Tests de jeu automatisés et rejeu

Ce qui est publié (sources : articles et documentation, pas de brevet) :

- Enregistrer les entrées brutes **et** les messages internes, puis réinjecter l'entrée et
  vérifier que les mêmes messages reviennent (arXiv 2402.04938, « An approach to automated
  videogame beta testing ») ; le papier note que de petits changements de carte invalident
  les fichiers enregistrés.
- Le rejeu ne marche que si la logique est déterministe pour les mêmes entrées et la même
  graine ; un montage courant est un générateur aléatoire à graine, un script d'entrées et
  des **empreintes d'état à des points de contrôle** (articles de pratique).
- `cargo-nextest` lance chaque test dans un processus séparé : un test peut planter ou
  fuir sans empoisonner les autres (source : documentation de nextest) ; coût signalé sur
  Windows et macOS. Licence : **non vérifié**.

**Inférence.** Notre moteur a, mieux que d'autres, tout ce qu'il faut : les commandes sont
datées par numéro de pas et attribuées à un joueur (DEC-136, DEC-132) ; la photo du monde
par pas existe ; le déterminisme « même binaire, même machine » est le défaut (DEC-172). Un
test de jeu est alors **un fichier de commandes datées plus des empreintes** ; le même
fichier sert à : (1) un test de non-régression d'une mécanique, (2) la preuve que solo et
deux pistes reliées donnent le même monde (DEC-136 point 3), (3) un rejeu de bogue venu du
terrain, (4) le fichier d'or d'une sauvegarde. Un seul format, quatre usages.

### 3.7 Débogage du code de jeu

`etude-debug.md` couvre les outils généraux et DEC-144 en tire les modules. Ce que le code
de jeu ajoute, d'après la spec (§16, « trous à ne pas reproduire ») : minuteries, actions
différées et services doivent être **interrogeables par commande** ; une erreur de code de
jeu doit être attribuée à une source et bornée dans ses effets (EX-18), **y compris en
livraison**.

- **Bornage d'une panne.** En Rust, une panique qui traverse une frontière de bibliothèque
  dynamique est un comportement indéfini ; la pratique publiée est d'attraper la panique
  à la frontière (`catch_unwind`) et de la transformer en code d'erreur (source :
  documentation de la crate `nautilus-plugin`), et de déclarer les exports qui peuvent
  « dérouler » en `extern "C-unwind"` (source : RFC 2945). **Si le module est compilé avec
  `panic=abort`, aucune récupération n'est possible** : le processus s'arrête (source :
  RFC 2945 d'après la recherche). Cloudflare a dû réinitialiser tout un module WASM après un
  arrêt (source : blog Cloudflare, 2026-04-22).
- **Inférence.** Pour tenir EX-18 en livraison il faut donc compiler le code de jeu avec la
  récupération de panique **activée** (`panic=unwind`), attraper à la frontière de chaque
  système de jeu, suspendre ce système fautif (pas le jeu), et le signaler. Le surcoût de
  taille et de vitesse de `unwind` n'est pas dans mes sources : banc `prep-panne-systeme`
  (§9).
- **Voyage dans le temps.** Un débogueur qui revient en arrière existe déjà dans notre
  plan par la photo de pas (DEC-136) ; le brevet US 11249879 est à lire avant d'en faire
  un outil lié au rechargement.

### 3.8 Le `unsafe` du rechargement : ce que j'ai cherché (DEC-083)

DEC-083 demande d'écrire ce qu'on a cherché, les sources et pourquoi rien ne convient.

| Piste sans `unsafe` dans notre code | Source | Pourquoi elle convient ou non |
|-------------------------------------|--------|------------------------------|
| Modules WASM sous Wasmtime | docs de Wasmtime ; Veloren | **convient** pour le code non fiable et les mods : l'API publique de Wasmtime est sûre, l'`unsafe` est dans la dépendance, pas chez nous. Ne remplace pas le rechargement du code *natif* : appels plus chers, interface réduite. |
| Rechargement par données seulement | pratique générale | **convient** pour tout ce qui est donnée (§3.9) ; ne change pas du code Rust. |
| Processus séparé pour le code de jeu, avec communication | principe général | tient l'isolation de l'éditeur (D11) ; mais un échange d'état à 120 Hz entre processus demande de la mémoire partagée, donc de l'`unsafe`, ou une copie coûteuse. À mesurer avant de l'écarter ; **non vérifié** par une source. |
| Correctif binaire par un outil externe (Subsecond et son CLI) | docs de `subsecond` | l'outil externe fait le gros du travail ; il faut quand même une intégration dans le processus qui applique la table, et la crate elle-même est une dépendance qui contient du `unsafe` : **acceptable comme dépendance**, avec le dossier de DEC-086 si on l'enferme dans une crate à nous. |
| Charger une bibliothèque dynamique en Rust sûr | recherche sur `libloading` et `hot-lib-reloader` | **je n'ai rien trouvé** : le chargement exécute des initialiseurs de code natif, donc il n'existe pas de façon sûre de le faire (**inférence** à partir de Fyrox, qui l'écrit : « s'appuie sur des fonctions non sûres »). Il faut donc une crate-frontière. |

Conclusion : l'`unsafe` du rechargement natif est inévitable *si on charge une bibliothèque* ;
il l'est moins si on adopte la voie « correctif binaire » dont l'`unsafe` est enfermé dans une
dépendance publiée. Le dossier de DEC-086 est à faire par l'agent qui conduit le chantier,
après le banc `prep-recharge-code` (§9) ; l'étude ne l'écrit pas.

### 3.9 Ce qui se recharge sans code : les données

La plus grosse partie de l'itération de jeu n'est pas du code. C'est : les valeurs
(vitesse, dégâts, distance de caméra), les définitions (objets, capacités, dialogues,
quêtes, cartes d'entrées), les scènes, les compositions d'objets (« prefabs »). Pour tout
cela, la seule exigence est un **rechargement de ressource à la frontière d'image** par
poignées (T-IO-11, déjà verrouillé) et un schéma qui accepte des champs nouveaux avec leur
défaut (`scene.md`). **Inférence** : c'est ce qui sert sur toutes les plateformes, consoles
et iOS compris, parce qu'il ne charge pas de code. Un jeu livré peut même le garder pour
ses correctifs d'équilibrage (données signées), ce que la règle d'Apple sur le code
téléchargé ne gêne pas tant qu'il n'y a pas de code (voir §7, avec la réserve).

---

## 4. L'état de l'art, partie 2 : les mécaniques que le moteur offre en systèmes

**Principe repris de DEC-190.** Pour chaque mécanique : le moteur fournit le *système* (les
données, l'exécution à budget, le réseau et le rembobinage, le débogage, la sauvegarde, les
commandes) ; le jeu écrit les *comportements* en Rust ou en données ; des comportements de
base sont livrés en module éteint et en exemples à copier. Aucun comportement de jeu n'est
imposé. Chaque mécanique est un module au sens de DEC-101.

### 4.1 Caméra

**Ce qui est publié.**

- **Le talk de référence** : « 50 Camera Mistakes » de John Nesky, concepteur de la caméra
  dynamique de *Journey*, GDC 2014 (source : GDC Vault, page de la présentation ; Game
  Developer, article de 2015). Idées retenues par les comptes rendus : une caméra ne se
  remarque que quand elle échoue ; une caméra à la troisième personne est la plus difficile ;
  il faut respecter l'intention du joueur qui oriente la caméra ; sujets du talk :
  anticipation, saut, amortissement, cadrage. **Je n'ai pas lu le détail des 50 points**
  (non vérifié).
- **Un compte rendu d'article de GDC Magazine (sept. 2011)** propose un faisceau de collision
  « collant » pour contourner les problèmes des caméras pilotées par l'IA (source : sommaire
  du numéro).
- **Caméra de suivi avec collision** : lancer de forme depuis l'origine du bras jusqu'à sa
  longueur, à chaque pas de physique (source : documentation Godot, « bras à ressort »).
- **Unity Cinemachine** : en 2026, un billet décrit un rig de suivi à la troisième personne
  plus une extension « anti-occlusion » (source : billet de blog, de seconde main). Je n'ai
  pas trouvé de présentation de leur architecture de mélange : **non vérifié**.
- Une caméra de moteur peut empiler des modificateurs de longueur de bras (source : billet
  technique du fabricant d'Unreal, « Six ingredients for a dynamic third person camera »,
  qui s'appuie sur le talk de Nesky).

**Ce que le moteur doit offrir (inférence).**

1. **Une pile de comportements de caméra** : chaque comportement (suivi, orbite, rail, visée,
   plan cinématique du séquenceur, vue libre) est une donnée avec une priorité, un poids et
   une courbe de mélange ; la caméra finale est le mélange pondéré ; le séquenceur (P6e)
   y est un comportement comme les autres, pas un mécanisme à part.
2. **La collision par lancers de formes en lots** passant par les requêtes en lots de la
   physique (T-PHY-10) sur la photo publiée du pas précédent, pas sur l'état en train de
   changer ; un seul lancer par caméra et par pas, interpolé à l'image.
3. **La caméra est de la présentation**, mais son *orientation de visée* alimente la
   commande du joueur (autorité). La règle de `frame.md` Q4 (« caméra et objets marqués
   affichés depuis le dernier geste ») s'y applique : l'orientation est relue au dernier
   instant avant l'affichage.
4. **Cadrage sans zone double** : voir le brevet CA 3056269. Une alternative qui n'emploie pas
   « limite douce et limite dure avec temps de suivi dépendant de l'écart » est un ressort
   amorti critique continu vers la position cible, sans bande (**inférence, non tranché** :
   je ne sais pas si l'équivalent américain existe, ni si cette variante est hors des
   revendications). Question Q1.
5. **Les « erreurs de caméra » comme tests** : suite de scénarios nommés d'après les cas du
   talk de Nesky (virage serré, mur, plafond bas, saut, respawn), joués en rejeu avec une
   mesure de saccade de l'image (pas d'inversion brusque de l'angle).

**Comportements de base livrés en exemples** (module éteint) : suivi, orbite libre, visée
d'épaule, rail, plan fixe.

### 4.2 Contrôleur de personnage côté jeu

La physique du déplacement (capsule, marches, pentes, plateformes mobiles) est dans
`etude-physique.md` (T-PHY). Ici, la couche *du jeu* au-dessus.

- **Source (de mémoire)** : les talks de GDC sur la « sensation » du saut (temps de grâce
  après avoir quitté un bord, mise en mémoire de la touche de saut, hauteur variable)
  sont connus ; je n'ai pas relu le talk et ne cite donc pas de chiffre. **Non vérifié.**
- **Inférence.** Le contrôleur côté jeu est une **machine à états de déplacement dont l'état
  tient dans un composant compact** (mode : au sol, en l'air, en nage, en escalade…, minuteries
  de grâce) et dont la transition est une **fonction pure** de (état, intention, pas). C'est
  ce qui le rend prédictible, rembobinable (DEC-136) et rejouable (§3.6). L'intention vient du
  système d'entrées (§4.3) ; la physique, du contrôleur cinématique de P5. Le jeu écrit les
  modes et leurs règles ; le moteur écrit le tampon d'intentions, la grâce, la mise en
  mémoire des touches, et le test « même entrée, même monde ».
- **Capacités.** Un mode peut être « donné » par une capacité (§4.7) ; les deux systèmes ne
  se mélangent pas : la capacité décide *si* l'on peut, le contrôleur décide *comment* on
  bouge.

### 4.3 Entrées : actions, remappage, manettes, accessibilité

**Ce qui est publié.**

- **`bevy_enhanced_input`** (source : docs.rs, versions 0.4 à 0.26) : des *contextes*
  (états d'entrée : « à pied », « en voiture »), des *actions*, des *liaisons* vers des
  touches, boutons et axes, des *modificateurs* (zone morte, inversion, mise à l'échelle) et
  des *conditions* (maintenu, tap, combinaison) ; contextes empilables par priorité,
  consommation globale ; versions suivant celles de Bevy. **La crate se dit elle-même
  « inspirée de l'Enhanced Input d'Unreal »** (source : sa description) : la structure en
  contextes, actions, modificateurs et conditions vient donc d'Unreal ; elle est à
  signaler et, selon `AGENTS.md`, **nous n'en prenons ni les noms ni le découpage tel quel**.
  Le besoin est général (états d'entrée, valeurs filtrées, déclenchement selon la durée) et
  nous le couvrons avec nos propres noms. Licence : **non vérifié**.
- **Lignes directrices Xbox, XAG 107** (source : learn.microsoft.com) : remappage *en jeu*
  de toutes les commandes même si la plateforme en offre déjà, inversion d'axe par stick,
  remappage d'*actions* plutôt que de boutons, bascules et maintien automatique pour les
  appuis longs (saut auto, tir auto, course auto), sensibilité réglable d'au moins ±50 % du
  défaut. Le site « Game Accessibility Guidelines » classe le remappage en niveau « de base »
  (source : leur page). Un billet affirme que Xbox et PlayStation *exigent* le remappage :
  **non confirmé** par une documentation officielle.
- **Une demande de brevet de Sony** sur une IA qui complète les entrées incomplètes d'un
  joueur : à ne pas faire (voir §2).
- **Des manettes adaptatives** (Xbox Adaptive Controller : trois profils sur la manette,
  source : article de presse) : l'entrée vient aussi de matériel qui n'est pas une manette
  standard.

**Ce que le moteur doit offrir (inférence).**

1. **Une couche d'intentions** (le mot « action » de DEC-132 désigne déjà une commande ; je
   propose « intention » pour ne pas confondre) : le matériel produit des valeurs ; la
   carte d'entrées (donnée, rechargeable à chaud, §3.9) les convertit en intentions
   nommées ; les intentions deviennent des **commandes datées par pas** attribuées au joueur
   (DEC-132, DEC-136). Ainsi le code de jeu ne lit jamais une touche, et le multijoueur, le
   rejeu et le solo suivent le même chemin.
2. **Le remappage est un réglage du joueur** (`reglages.md` : portée « joueur », « tout choix
   du joueur est gardé », fichier texte lisible), par menu, fichier et ligne de commande ;
   la carte livrée par le jeu est un défaut.
3. **L'accessibilité dans le modèle** (T-UI-7 le fait déjà pour l'interface) : bascule et
   maintien automatique par intention, sensibilité, zones mortes, double pression comme
   alternative au geste long, tout paramétrable.
4. **Latence d'entrée** : l'échantillon d'entrée est lu au dernier moment avant le pas ou
   l'affichage (`frame.md` §3.12) ; la couche d'intentions coûte un nombre borné
   d'évaluations par pas et ne boucle sur rien au repos (D16).
5. **Plateformes** : une interface par plateforme derrière la couche (clavier-souris,
   manettes, tactile, mouvement, périphériques adaptatifs, gâchettes à retour d'effort) ;
   la bibliothèque de manettes de départ (SDL3 ou `gilrs`) : **non vérifié**, licences à lire
   contre `deny.toml`.

**Comportements de base livrés en exemples** : cartes d'entrées pour plateforme, aventure,
voiture, menu.

### 4.4 Inventaire et objets

**Sources : aucune solide trouvée.** Mes recherches n'ont pas donné de talk, de papier ou de
documentation de moteur sur l'inventaire ; je n'invente donc pas d'état de l'art. Ce qui suit
est de l'**inférence** à partir de nos designs.

- Une **définition d'objet** est une ressource de données (nom stable, empilement, poids,
  étiquettes, modificateurs d'effet, présentation). Une **instance** est une entité ou une
  ligne compacte ; un **conteneur** est une relation entité–entité de première classe
  (T-ECS-2) avec des emplacements ; les emplacements sont l'ordre de la relation.
- Toute opération (déplacer, empiler, échanger, dépenser) est une **commande** appliquée
  **tout entière ou pas du tout** (DEC-136 point 4) : l'échange entre deux conteneurs ne
  perd ni ne duplique jamais un objet, même rejoué.
- Les effets d'un objet équipé sont des **modificateurs** du système de capacités (§4.7), non
  une logique propre à l'objet.
- Sauvegarde : un objet est sauvé par sa clé stable et ses champs `saved` ; une définition
  disparue donne un objet « inconnu » conservé (pas supprimé), comme un type retiré dans
  `scene.md` §3.7.
- Les objets aléatoires (affixes, butin) tirent d'une graine par entité (T-IA-8, T-MON-7) :
  même graine, même résultat sur serveur et client.

**Comportements de base** : sac à emplacements, équipement, magasin, butin.

### 4.5 Sauvegarde et chargement de partie

**Ce qui est publié** (blogs et wikis de pratique ; je n'ai trouvé aucun talk de GDC
précis) :

- **Version dans chaque sauvegarde, chaîne de migration N vers N+1** appliquée dans l'ordre à
  la lecture, test avec une sauvegarde de chaque version passée (source : Save System Pro,
  Unity ; guides Unreal et Unity). Une sauvegarde écrite par une version **plus récente**
  doit être refusée avec un message clair, et une sauvegarde migrée n'est réécrite qu'à la
  prochaine sauvegarde (source : wiki d'Ultimate Save System) ; chez Unreal, la migration
  doit être réécrite sur disque faute de quoi elle rejoue à chaque lancement (source :
  billet de uhiyama-lab, sur le jeu de sauvegarde d'Unreal).
- **Format** : un format texte tolère mieux le glissement de version (sections inconnues
  sautées, défauts) qu'un binaire brut (source : synthèse des notes de Tim Cain, sur un
  miroir de wiki).
- **Écriture en fond** : on sauve sur un fil de fond pour ne pas interrompre le jeu, et on
  ne sauve qu'à des moments explicites, car un plantage à mi-écriture corrompt le fichier
  (billets de pratique). **Rien de précis trouvé pour un monde ouvert** (écarts par région,
  instantané hors fil, mesure de saccade) : c'est un trou de l'état de l'art, déjà couvert
  chez nous par T-MON-15 et DEC-195.
- **Plateformes** : Xbox organise la sauvegarde en *blobs* regroupés en *conteneurs*, avec
  l'API `XGameSave` ; une page non officielle donne 16 Mo par blob et 256 Mo par joueur et par
  jeu (source : page de documentation Xbox ; les chiffres viennent d'une traduction chinoise,
  **non vérifié**) ; la sauvegarde itinérante est requise pour les jeux GDK (source :
  politique de certification XR052, titre seulement) ; l'auto-sauvegarde dans le nuage de
  Steam (sans code) n'existe pas sur console Xbox.

**Ce que le moteur doit offrir (inférence).**

1. **Une sauvegarde est une photo de l'autorité à une frontière de pas** (le mécanisme de
   photo existe, DEC-136), restreinte aux composants marqués pour la sauvegarde et à leurs
   champs `saved` (`scene.md` §3.15), écrite par une **tâche de fond** (bande de travail de
   fond de l'ordonnanceur) via le mécanisme d'écriture atomique existant
   (`PersistCtx::replace_files`, `persist.sync`, `persist.backups_kept`). L'image n'est jamais
   retardée par l'écriture ; seule la photo, bornée par fraction du pas, est sur le chemin.
2. **Les migrations sont des fonctions Rust déclarées**, versionnées par type comme
   `scene.md`, testées chacune sur un fichier d'or d'une sauvegarde par version publiée
   (T-DOC-6), et un test « sauvegarde récente refusée » est obligatoire.
3. **Par écarts de cellule** pour les mondes ouverts (T-MON-15) : la sauvegarde ne contient
   que ce qui a changé par rapport à la génération, avec la version de génération.
4. **Emplacements, sauvegardes automatiques, points de contrôle, sauvegarde rapide** sont des
   *règles du jeu* au-dessus : le moteur donne les opérations (créer, lister, charger,
   effacer, vérifier), le jeu décide quand.
5. **Une interface de stockage par plateforme** (fichiers locaux, nuage Steam, conteneurs
   Xbox, stockage des consoles Sony et Nintendo, iCloud, sauvegarde Android) ; ce qui
   demande un kit de console est « conçu sans être mesuré » (DEC-137 point 4). Le format
   d'octets est le même partout ; ce qui change, c'est le « où » et les limites de taille.
6. **Chargement** : tout charge par le chemin de « lot d'origine » (DEC-195), cellule par
   cellule, sans arrêt global ; la photo restaurée est celle d'un pas, pour que le serveur,
   le client et le rejeu repartent du même instant.

**Comportements de base** : un emplacement, trois emplacements plus automatique, point de
contrôle.

### 4.6 Dialogues et quêtes

**Ce qui est publié.**

- **Yarn Spinner pour Bevy** (source : documentation de Yarn Spinner) : langage de
  dialogue à fichiers texte, localisation par paramètres régionaux BCP 47, un fichier de
  chaînes par traduction, bascule d'une langue à l'autre à l'exécution, voix rangées par
  dossier de langue. **Licence de l'adaptation pour Bevy non confirmée** : le projet
  indique que ses outils existants restent en MIT et que seules ses nouvelles offres passent
  sous une licence maison (YSPL) ; **non vérifié** pour la crate.
- **La quête comme machine à états** : cinq états qui ne vont qu'en avant (inconnue,
  mentionnée, acceptée, accomplie, terminée) plus un drapeau « ratée » (source : wiki qui cite
  Tim Cain, talk non confirmé) ; une quête graphe à quatre états (bloquée, disponible, active,
  terminée) chez un système de quêtes pour Unreal (source : page de ce système).
- **Quêtes en données interprétées par un système générique**, avec un identifiant unique
  par quête et une table état par identifiant dans la sauvegarde ; chaque système exporte
  son état en dictionnaire et le restaure depuis un dictionnaire ; les ressources sont
  référencées par chemin, non sérialisées par valeur (sources : billets de pratique).
- **Le dialogue ramifié domine toujours** les jeux commerciaux, coûteux à écrire et limitant
  (source : article DiGRA) ; la génération dynamique par planificateur est de la recherche
  (Strong et Mateas, AIIDE 2008) et par modèle de langage (KNUDGE, EMNLP 2024, un jeu de
  données tiré de *The Outer Worlds*).

**Ce que le moteur doit offrir (inférence).**

1. **Dialogue et quête sont deux graphes de données** (états, arêtes, conditions, actions),
   dans le format de scène (versions, migration, composition) ; aucun langage de script ; les
   conditions sont des **expressions typées en données** (comparer un attribut, un état de
   quête, une étiquette, un nombre de passes) plus des **fonctions Rust enregistrées par nom
   stable** pour le cas qui ne se dit pas en données. C'est la seule réponse tout-Rust au
   manque que les Blueprints comblent (spec §2, « colle de gameplay »).
2. **Conduit par événements, jamais par sondage** (D16) : une quête s'abonne aux événements
   de jeu qui l'intéressent (§4.8) ; coût nul quand rien ne se passe.
3. **Localisation** par Fluent et ICU4X, déjà retenus (T-UI-10) : la voix et le texte
   suivent la langue du joueur ; les clés de texte sont stables ; un test de
   pseudo-localisation couvre chaque dialogue.
4. **État de quête dans l'autorité** (compact, dans la photo) pour le multijoueur et la
   sauvegarde ; le texte affiché est de la présentation.
5. **Éditeur** : l'outil de graphe est de P8 ; aucun format imposé par un éditeur (le graphe
   est le fichier de données). L'éditeur doit rendre au graphe les mêmes erreurs de
   référence que le moteur (clé d'objet inconnue, quête sans fin).
6. **Dialogue à modèle de langage** : hors de cette étude ; DEC-172 le pose en module
   facultatif éteint, interface conçue en P6d.

**Comportements de base** : conversation à choix, échange de commerçant, quête « apporte
N objets », quête de suite d'étapes.

### 4.7 Capacités et effets de jeu (attributs, modificateurs, effets dans le temps, réseau)

**Ce qui est publié** (source : documentation publique d'Epic sur son système de capacités,
une présentation de 2016 et un portage Unity open source trouvés ; ce sont des documents
d'Unreal, pour **comparer**, pas pour imiter) :

- Des *attributs* numériques groupés en ensembles, avec une valeur de **base** et une valeur
  **courante** ; des *modificateurs* additifs, multiplicatifs ou de remplacement.
- Des *effets* instantanés, durables ou infinis ; ceux qui durent sont tenus dans un
  conteneur d'effets actifs du composant de capacités ; des *exécutions* pour les calculs que
  les modificateurs n'expriment pas.
- Des *étiquettes* hiérarchiques qui marquent objets et états et laissent les concepteurs
  construire des comportements sans code.
- De la **prédiction côté client** avec « clés de prédiction » et fenêtres de prédiction ;
  les effets appliqués par une capacité sont prédits (source : doc Epic ; présentation
  de 2016). Je n'ai trouvé aucun talk qui compare ce système à une résimulation complète.
- Pour comparer, un grand jeu d'action commercial l'a pris comme cœur (source : billet du
  fabricant sur *Atomic Heart*). Le coût d'adoption est connu des praticiens (guide « Deciding
  whether to adopt it »), mais **je n'ai pas de chiffre**.

**Ce qui fera mieux, sans refaire pareil (inférence).**

1. **Pas de clés de prédiction.** Notre architecture prédit en revenant en arrière et en
   resimulant (DEC-136) : tout l'état d'autorité est dans la photo, donc **attributs,
   modificateurs et effets actifs sont de simples composants compacts**, et la correction par
   resimulation est automatique. Le système de capacités n'a pas de mécanisme réseau propre
   (D12) : c'est son avantage de conception.
2. **Attribut = valeur de base + pile de modificateurs triée dans un ordre déterministe
   déclaré** (additifs, puis multiplicatifs, puis remplacement, puis bornes), la valeur
   courante étant **recalculée seulement quand la pile change** (drapeau sale par attribut,
   T-ECS suivi de changement, D16). L'ordre déterministe est indispensable au « même binaire,
   même machine » de DEC-172 et à T-ECS-6 pour ce qui est prédit.
3. **Effets dans le temps par échéancier**, pas par sondage de chaque effet à chaque image : les
   fins d'effet et les ticks périodiques sont dans une roue de temps indexée par pas
   (comme les minuteries de la spec, mais à poignées à génération et annulation par
   objet) ; une centaine d'effets longs ne coûte rien quand aucun n'expire (le défaut CL-9 de
   la spec).
4. **Étiquettes** : identifiants internés à partir de noms hiérarchiques fixés à la
   compilation du jeu, ensembles en petites listes triées ou en bits quand la liste est
   fermée ; jamais de comparaison de texte au chemin chaud (SCR-F7).
5. **Les effets visuels et sonores d'un effet de jeu sont des événements de présentation**
   datés au pas, à clé stable (T-AUD-14, T-EFX), hors de l'autorité ; un effet qui blesse ou
   bloque ne vit jamais dans le graphe d'effets visuels (T-NON-36, T-NON-40).
6. **Capacité = donnée + fonction Rust** : la donnée dit le coût, le délai de reprise, les
   étiquettes requises, bloquantes et accordées ; la fonction (facultative) écrit la logique
   qu'on ne dit pas en données. Une capacité simple est de la donnée pure.
7. **Parallélisme** : les calculs d'attributs sont des requêtes sur colonnes (T-ECS) ; aucun
   verrou global (EX-20).

**Comportements de base** : dégâts instantanés, dégâts dans le temps, ralentissement avec
empilement borné, bouclier, soin périodique, rechargement.

### 4.8 Événements et messages de jeu

- Bevy distingue messages tamponnés (lus en différé par plusieurs systèmes) et événements
  d'observateur (poussés, ciblés, propagés) ; la refonte de 2025 vise à ne plus les mélanger
  (source : tutoriel et PR de conception). Aucun banc trouvé.
- La spec Unreal (§6, §9) relève les liaisons « par nom de chaîne » comme un défaut (SCR-F7,
  CL-7).

**Ce que le moteur doit offrir (inférence).** Trois sortes, jamais mêlées :

1. **Commandes** (autorité, datées, attribuées) : DEC-132 ; c'est la seule entrée de
   changement du monde venue de l'extérieur.
2. **Événements d'autorité** (dégâts appliqués, objet ramassé, quête avancée) : émis *dans* le
   pas par un système, **tamponnés par pas**, lus par les systèmes en aval du graphe à des nœuds
   déclarés ; typés à la compilation ; sans allocation (anneaux préalloués) ; vidés à la fin
   du pas ; non sauvés (ils se redéduisent du rejeu).
3. **Événements de présentation** (son, particule, vibration, texte flottant) : à clé stable,
   hors autorité (T-AUD-14), dédoublés après correction (déjà joué : rien ; disparu : fondu).

Pas de recherche par nom au chemin chaud ; les noms n'existent que pour l'outillage et les
messages d'erreur. Le coût est **nul quand personne n'écoute** (DEC-101).

### 4.9 L'IA de jeu

Déjà couverte par `etude-pnj-navigation.md` et DEC-190 ; je ne la refais pas. Seul rappel :
les points d'accroche de l'IA (ordres, source de répliques, objets intelligents) sont des
entrées obligatoires de P7 (brief de P7), et les dialogues de §4.6 sont la source des
répliques.

---

## 5. Bibliothèques, versions et licences

Seules les licences de `deny.toml` (MIT, Apache-2.0, Apache-2.0 avec exception LLVM,
BSD-2, BSD-3, ISC, Zlib, BSL-1.0, CC0-1.0, Unicode-3.0) sont admises (DEC-061). Tout ce qui
est marqué « non vérifié » doit être lu avant d'être proposé à un design.

| Bibliothèque | Rôle | Version vue | Licence | Dans `deny.toml` | Maintenance |
|--------------|------|-------------|---------|:---:|-------------|
| `subsecond` | correctifs binaires | 0.7.10 | `MIT OR Apache-2.0` (docs.rs) | oui | expérimentale (Dioxus 0.7) |
| outil en ligne de commande de Dioxus qui pilote Subsecond | compile et envoie les tables | 0.7.x | **non vérifié** | ? | idem |
| `hot-lib-reloader` | bibliothèque dynamique rechargée | 0.8.2 | **non vérifié** (je crois MIT) | ? | actif en 2025 |
| `libloading` | chargement de bibliothèque | — | **non vérifié** (je crois ISC) | ? | — |
| Fyrox (`fyrox-impl`, `fyrox-dylib`) | plugins dynamiques | 1.0.1 | **non vérifié** (je crois MIT) | ? | actif ; la fonction « expérimentale » |
| `abi_stable`, `stabby`, `xabi` | frontière ABI stable | `abi_stable` récent (docs.rs), `stabby` 5.0.0 ou 72.x selon la source | **non vérifié** | ? | `xabi` 0.1.x, jeune |
| Wasmtime | hôte WASM | 44.0.x (docs.rs, page de stabilité) | **non vérifié** ici ; `deny.toml` cite déjà Wasmtime et la licence double de `ittapi` (le projet l'admet donc déjà) | oui, d'après `deny.toml` | Pulley : niveau 2 ; `aarch64-apple-ios` : niveau 3 |
| `bevy_enhanced_input` | entrées (à titre de comparaison) | 0.26.0 | **non vérifié** | ? | actif ; **inspiré d'Unreal** |
| `bevy_simple_subsecond_system`, `bevy_hotpatching_experiments` | Bevy + Subsecond | 0.1.0 ; 0.4.0 | **non vérifié** | ? | communautaires |
| `bevy_yarnspinner` / Yarn Spinner | dialogue | — | **non vérifié** (Yarn Spinner : MIT pour l'existant, YSPL pour les nouvelles offres) | ? | actif |
| `cargo-nextest` | exécution des tests | 0.9.x | **non vérifié** | ? | actif |
| `mold`, `wild` | éditeurs de liens (outils, hors dépendances du dépôt) | wild 0.6 à 0.10 ; mold 2.41 | **non vérifié** ; ils ne s'ajoutent pas au dépôt | n/a | actifs |

**Aucune de ces bibliothèques n'est recommandée à l'état de dépendance du jeu livré.**
Subsecond et son outil sont des outils de développement. Wasmtime est la seule dépendance
d'exécution proposée, pour les mods, derrière une interface à nous (DEC-016).

---

## 6. Par plateforme

DEC-148 : aucune n'est la référence. Rien n'est absent faute de matériel : ce qui manque est
écrit et bloqué visiblement (DEC-142).

| Plateforme | Rechargement du code (développement) | Code chargé dans un jeu livré | Mods (WASM) | Sauvegarde | Entrées |
|-----------|------------------------------------|-------------------------------|-------------|-----------|---------|
| **Windows** | correctif binaire listé par Subsecond (x86_64, arm64, source) ; bibliothèque dynamique possible ; **un fichier de bibliothèque chargé est verrouillé** : copier avant de charger (**inférence** de pratique courante, non lue) | autorisé techniquement ; **non conseillé** (§3.4) | Wasmtime niveau 1 (x86_64-pc-windows-msvc, source) | fichiers locaux ; nuage Steam ; conteneurs Xbox pour GDK | manettes, clavier, souris ; interface système : non vérifié |
| **Linux** | correctif binaire (x86_64, aarch64) ; bibliothèque dynamique ; éditeurs de liens rapides disponibles | idem | Wasmtime niveau 1 (x86_64), niveau 2 (aarch64) | fichiers locaux ; Steam ; Steam Deck | idem |
| **macOS** | correctif binaire (x86_64, aarch64) ; bibliothèque dynamique ; l'éditeur de liens par défaut est « aussi rapide » d'après le guide de Bevy (ancienne note) ; **signature et runtime renforcé** : non vérifié | autorisé hors App Store ; en App Store : non lu | Wasmtime niveau 2 (aarch64-apple-darwin), niveau 1 (x86_64) | fichiers locaux ; iCloud : non vérifié | idem |
| **Android** | correctif binaire listé (arm64-v8a, armeabi-v7a) ; bibliothèque dynamique : non vérifié | bibliothèques natives dans l'archive ; téléchargement de code : non vérifié | Wasmtime niveau 3 (aarch64-linux-android) ; Pulley possible (niveau 2 pour le moteur d'interprétation) | sauvegarde Android : non vérifié | manettes, tactile ; capteurs |
| **iOS** | correctif binaire **seulement sur simulateur** (la signature bloque l'appareil, source Subsecond) ; **rechargement du code sur appareil : non disponible d'après nos sources** ; rechargement des **données** : oui | **interdit de télécharger ou d'exécuter du code qui introduit ou change des fonctions** (règle 2.5.2 de l'App Store, d'après des citations anciennes et des billets de 2026 de fiabilité faible ; **à relire dans le texte officiel**) ; les JIT sont réservés aux navigateurs ; RWX bloqué par le bac à sable (source : papiers et fils) | Wasmtime niveau 3 pour `aarch64-apple-ios` ; **seul l'interpréteur Pulley** peut convenir sans mémoire exécutable ; si cela marche pour des modules chargés : **non confirmé** ; l'autorisation d'exécuter des mods en App Store : **non lue** | iCloud ; fichiers de l'appli | manettes, tactile, capteurs |
| **Xbox** | accès aux kits sous accord de confidentialité : **non vérifié** ; le rechargement des **données** est la voie sûre | pas de JIT sur console, d'après un éditeur de moteur de scripts (déclaration de vendeur, pas politique officielle) ; chargement de bibliothèques : non lu | interpréteur seulement, **non vérifié** | `XGameSave` : blobs en conteneurs ; sauvegarde itinérante requise pour GDK (source XR052, titre) ; limites chiffrées **non vérifiées** | GameInput : non vérifié |
| **PlayStation** | sous NDA : **non vérifié** | idem | idem | sous NDA | idem |
| **Switch** | sous NDA : **non vérifié** | idem | idem | sous NDA | idem |
| **Web** (export, P8b) | rechargement de module WASM trivial ; Subsecond a une cible wasm32 (source) | le code est du WASM : plus lisible que du code machine mais jamais le source (brief P7) | n/a | stockage du navigateur : non lu | clavier, souris, manette du navigateur |

**Message à retenir (inférence)** : sur trois plateformes au moins (iOS, consoles, et en
partie Android) le rechargement du *code* d'un jeu livré n'est pas une promesse tenable. Le
rechargement des *données* l'est partout. Le design doit donc faire tourner presque toute
l'itération par les données, et réserver le rechargement du code natif au développement sur
poste (Windows, Linux, macOS), avec le correctif de simulateur pour iOS et un redémarrage
rapide ailleurs.

**Machine de mesure** : le M2 Max sous macOS n'exécute pas Vulkan, D3D12, Windows ni les
consoles. Tout banc de §9 est mesuré sur macOS ; les lignes Windows, Linux, Android, iOS
appareil et consoles sont « conçues sans être mesurées » (AGENTS.md, machine de mesure).

---

## 7. La combinaison recommandée, et ce qui reste un pari

### 7.1 Ce qui bat l'existant

Trois points distinguent ce que nous proposons de ce qui existe.

1. **Trois couches d'itération, dans cet ordre de préférence** : (1) les *données* se
   rechargent partout, y compris sur consoles et appareils iOS, par poignées à la frontière
   d'image ; (2) le *code natif* se recharge sur poste par correctif binaire (Subsecond ou
   équivalent, à mesurer) avec, si le banc le préfère, une bibliothèque dynamique en
   secours ; (3) le *code non fiable* et les *mods* tournent en WASM. En livraison, tout est
   statique. Unreal n'offre un correctif binaire que sous Windows et par un produit fermé ;
   Bevy et Fyrox rechargent le code mais restent « expérimentaux » et ne disent rien des
   consoles et d'iOS. Une réponse par plateforme, écrite et honnête sur ce qui ne marche pas,
   est une avance **documentée**, à prouver.
2. **Un état de jeu qui ne peut pas être perdu par un rechargement**, parce qu'il vit dans
   le monde de l'ECS et passe, quand la disposition change, par la sérialisation et les pas de
   migration que `scene.md` a déjà. Aucun des moteurs lus ne dit faire cela.
3. **Des mécaniques sans second mécanisme réseau** : capacités, effets, inventaire, quêtes
   sont des composants d'autorité ; la prédiction, la correction, la sauvegarde et le rejeu
   sont ceux du moteur. Les systèmes comparables que j'ai lus portent leur propre prédiction
   (clés de prédiction) : c'est la complexité qu'on évite.

### 7.2 Ce qui est un pari, à mesurer

- Que le correctif binaire tienne sur **notre** dépôt (crates multiples ; Subsecond ne corrige
  que la crate de tête — **c'est une limite lourde** pour un jeu en plusieurs crates) :
  banc `prep-recharge-code`.
- Que les 5 s de C-1 soient tenues avec nos éditeurs de liens et sur nos plateformes.
- Que `panic=unwind` en livraison coûte peu.
- Que la sauvegarde en fond d'un monde chargé ne produise aucune saccade au-delà du bruit.
- Que la couche d'intentions ajoute moins qu'une fraction mesurable de la latence d'entrée.
- Que la pile de modificateurs recalculée sur drapeau sale batte un recalcul complet à
  l'échelle de 10⁵ entités.
- Que le brevet de caméra (§2) soit sans effet sur notre cadrage : **non tranché**.

---

## 8. Ce que les designs déjà écrits doivent prévoir dès maintenant

Lecture seule des fichiers `docs/design/*.md`. Chaque ligne dit : où, quoi, pourquoi.

| Design, section | Ce qu'il doit prévoir | Pourquoi |
|-----------------|----------------------|----------|
| `ecs.md`, §3.3 (`StableId`) et la ligne « types désignés par des noms stables » | Dire que le **nom stable d'un type de composant** sert aussi à traverser un rechargement de code ; interdire à toute logique de rechargement de se fonder sur `TypeId` ; inscrire dans les tests : « un rechargement qui ne change pas la disposition ne perd aucune entité ». | `hot-lib-reloader` et l'exemple Bevy montrent que les `TypeId` changent et vident les requêtes (§3.1). |
| `ecs.md`, photo du monde (`ecs-L10`, `L11`, option `rollback`) | Un chemin « tout le bloc » assez rapide pour servir de **photo de rechargement** même sans l'option `rollback` (solo sans anneau de retour) ; fixer sa durée maximale par rapport à un pas. | §3.2 : la voie de scène exige une photo ou une sérialisation à tout moment. |
| `scene.md`, §3.5 et §3.7 | Déclarer que le **pas de migration** sert deux fois : fichier et rechargement de code ; prévoir un mode « sérialiser sans écrire un fichier » (tampon mémoire) ; garder la liste des champs `saved` comme seule frontière d'état rechargé. | §3.2 ; Fyrox sérialise dans un tampon avant de décharger. |
| `scene.md`, §3.15 et le chemin d'écriture (`PersistCtx::replace_files`) | Nommer la **sauvegarde de partie** comme une seconde classe de document de `persist` (comme les scènes), avec les mêmes garanties d'écriture atomique ; déclarer que la photo de sauvegarde se prend à la frontière de la piste d'autorité sous une fraction du pas. | §4.5. |
| `core.md`, §3.7 (six étapes) | Écrire au même endroit que l'étape `stop` rend **tout** (abonnements de commandes, minuteries, services) et que `declare` est **rejouable** à chaud ; ajouter au descripteur de module : `reloadable` (oui/non), plateformes concernées, empreinte d'API (version du compilateur, options). | §3.5 ; EX-9 déjà posée ; `BLD-F6`. |
| `core.md`, §10 (dépendances) et ligne « bibliothèques dynamiques chargées par nom » | Prévoir que la crate-frontière du rechargement existera ou non selon le banc ; ne rien y inscrire avant le dossier de DEC-086. | §3.8. |
| `commandes.md`, §3.4 (gel du registre) | Ajouter que les commandes d'un module de jeu rechargé sont **retirées puis reposées** sous le même nom stable, que les `CommandRef` se résolvent par nom, et qu'une **intention** (§4.3) est une commande comme les autres. | §4.3, §4.8. |
| `frame.md`, lot de service (D10, §3.8) | Dire que l'échange du code de jeu se fait **dans le lot de service entre deux pas**, après avoir fini les appels en cours, et que ce lot a un plafond de durée ; prévoir un nœud « photo de rechargement » avant l'échange. | §3.1, §3.2. |
| `frame.md`, §3.12 (dernier geste) | Dire que l'orientation de visée et la **caméra** sont relues au dernier instant, et que l'intention de visée est une commande datée. | §4.1, §4.3. |
| `reglages.md`, portées et prises d'effet | Déclarer la portée « joueur » pour les cartes d'entrées et l'accessibilité ; la cible `module` de `reload(...)` est celle du code de jeu ; **un jeu livré n'y expose que des réglages « au joueur »** (déjà Q4 de `reglages.md`). | §4.3, §3.1. |
| `ordonnanceur.md` | Une bande de travail de fond sans risque pour l'image (écriture de sauvegarde) et une **faute attrapée par système** : une tâche qui panique est suspendue, signalée, et le reste du graphe continue. | §3.7, EX-18. |
| `workspace.md` (si la structure du dépôt y est décrite) | Une crate par mécanique de jeu (`t3dd_` + nom), chaque mécanique un module (DEC-101). | §3.5 ; règle du dépôt. |

**Ce qui n'est pas à changer en P1** : la décision d'un chargement par correctif binaire ou par
bibliothèque (P7, après banc) ; le format de la carte d'entrées (P2 et P6b) ; les graphes
de dialogue et de quêtes (P7 ou après).

---

## 9. Où le reste se range dans le plan, et les bancs de préparation

### 9.1 Chantier par chantier

| Chantier | Ce qui s'y range |
|----------|------------------|
| **P1** | Les lignes du §8 ; la règle « un nom stable, jamais `TypeId` » ; le mode de sérialisation en mémoire ; la photo de rechargement ; la faute attrapée par système. |
| **P2** (présentation et entrées de la fenêtre) | Les interfaces d'entrée par plateforme, derrière la couche d'intentions ; l'échantillonnage tardif. |
| **P4** (assets) | Le rechargement de ressources par poignées (T-IO-11, déjà verrouillé) pour les données de jeu (cartes d'entrées, définitions, graphes). |
| **P5** (physique) | Les requêtes en lots utilisées par la caméra et les lancers de formes ; le contrôleur cinématique que la couche de jeu pilote. |
| **P6b** (animation, audio, interface) | Les événements de présentation à clé stable (T-AUD-14) ; l'accessibilité d'interface (T-UI-7) déjà là. |
| **P6d** (PNJ) | Les points d'accroche de l'IA (déjà dans le brief de P7) ; les objets intelligents s'appuient sur l'inventaire et les capacités. |
| **P6e** (séquenceur) | La caméra cinématique comme un comportement de la pile de caméra (§4.1). |
| **P7** | Tout le §3 : rechargement à trois couches, bornage des pannes, API de jeu par descripteurs, tests par rejeu ; le §4 : un design par mécanique ou groupe de mécaniques. **Proposition** : le brief de P7 prévoit deux designs (`code-de-jeu.md`, `application-native.md`) ; les mécaniques de §4 ne tiennent pas dedans. Un troisième design, `mecaniques-de-jeu.md` (ou plusieurs), est à décider par le mainteneur (Q2). |
| **P8** (éditeur) | L'état du rechargement et ses erreurs ; l'éditeur de graphes de dialogue et de quêtes ; l'éditeur de cartes d'entrées. |
| **P8b** (export web) | La frontière d'API entre le jeu et le moteur en descripteurs de données ; le rechargement WASM. |
| **P9 et P9b** | Les commandes d'intention et les événements d'autorité sont ceux du réseau ; la sauvegarde côté serveur (DEC-137) utilise le même format. |

### 9.2 Bancs de préparation proposés (sur la machine de mesure, macOS)

Chaque banc est dans `bench/`, avec machine, commande et commit ; aucun chiffre ne sort d'ici.

| Banc | Question | Mesure | Plateformes |
|------|----------|--------|-------------|
| `prep-recharge-code` | Quelle voie recharge le mieux un jeu de plusieurs crates : correctif binaire, bibliothèque dynamique, ou relance rapide ? | délai « modification → effet visible » (médiane, p95) pour une fonction de système, un composant ajouté, une disposition changée ; état gardé ou non ; échec ; taille des symboles | macOS mesuré ; Windows, Linux, Android : conçus |
| `prep-liaison-rechargement` | Quel éditeur de liens et quel générateur de code tiennent C-1 ? | build incrémental d'une crate de jeu avec l'éditeur de liens par défaut, `lld`, `wild` si présent sur macOS, avec et sans liaison dynamique des dépendances, avec et sans Cranelift (nuit) | macOS ; autres : conçus |
| `prep-etat-recharge` | Combien coûte le chemin « sérialiser, remplacer, relire » ? | durée et arrêt de pas pour 10³, 10⁵, 10⁶ entités ; comparaison avec le chemin « tout le bloc » de la photo | macOS |
| `prep-panne-systeme` | Que coûte `panic=unwind` et la suspension d'un système fautif ? | taille de l'exécutable, vitesse d'un graphe de systèmes, durée de récupération après panique | macOS |
| `prep-sauvegarde-fond` | La sauvegarde en fond d'un monde chargé fait-elle une saccade ? | durée de la photo, p99 et p99,9 du temps d'image pendant l'écriture, 10⁴ et 10⁶ entités sauvées, comparé à une écriture synchrone ; reprise après coupure | macOS ; stockages de console : conçus |
| `prep-entrees-intentions` | La couche d'intentions ajoute-t-elle de la latence ? | durée par pas pour 10², 10³ liaisons ; temps de l'événement matériel à la commande datée | macOS |
| `prep-effets-jeu` | La pile de modificateurs à drapeau sale bat-elle un recalcul complet ? | durée par pas pour 10⁴ et 10⁵ entités à 1, 8, 32 modificateurs et 0, 1 %, 10 % de changement ; échéancier d'effets contre sondage | macOS |
| `prep-evenements-jeu` | Les anneaux d'événements typés tiennent-ils le débit sans allocation ? | événements par seconde, allocations (zéro prouvé par test) | macOS |
| `prep-rejeu-jeu` | Un fichier de commandes datées plus empreintes détecte-t-il toute divergence ? | surcoût d'enregistrement, taille, plus petit changement détecté ; test « solo égale deux pistes reliées » | macOS |
| `prep-camera-collision` | Un lancer de forme par pas suffit-il ? | durée de la requête en lots pour 1, 16, 64 caméras ; saccade de l'angle dans les scénarios de §4.1 | macOS |

---

## 10. Dix recommandations

Format : numéro, recommandation, chantier, mesure. La première de chaque ligne est celle que
je défends.

1. **Itérer par trois couches : données partout, code natif sur poste, WASM pour les mods ;
   statique en livraison.** P7 ; banc `prep-recharge-code`. Un jeu livré n'embarque aucun
   rechargeur de code (DEC-101).
2. **L'état de jeu vit dans le monde, les types sont désignés par des noms stables, et une
   disposition qui change passe par la sérialisation et la migration de `scene.md`.**
   P1 (`ecs.md`, `scene.md`) puis P7 ; banc `prep-etat-recharge`.
3. **Pour le code natif, essayer d'abord le correctif binaire (dépendance publiée MIT ou
   Apache enfermée dans une crate-frontière si besoin), et ne garder la bibliothèque
   dynamique qu'en secours** ; le dossier de DEC-086 se fait après le banc, jamais avant.
   P7.
4. **Borner une panne par système, y compris en livraison** (`panic=unwind`, attrapé à la
   frontière du système, système suspendu et signalé). P1 (`ordonnanceur.md`), P7 ; banc
   `prep-panne-systeme`.
5. **Mesurer la boucle de compilation avant de la promettre** : éditeur de liens,
   liaison dynamique de développement, Cranelift ; ne rien choisir sur les chiffres des
   auteurs. P7 ; banc `prep-liaison-rechargement` (critère C-1).
6. **Une couche d'intentions, des commandes datées, un remappage en jeu et une accessibilité
   dans le modèle** (XAG 107 comme plancher), avec nos noms, pas ceux d'Unreal. P2, P6b, P7 ;
   banc `prep-entrees-intentions`.
7. **Sauvegarde : photo de l'autorité à la frontière du pas, écriture atomique en fond,
   migrations Rust déclarées et fichiers d'or par version, refus des sauvegardes plus
   récentes, stockage par plateforme derrière une interface.** P1 (`scene.md`), P4, P6, P7 ;
   banc `prep-sauvegarde-fond`.
8. **Capacités, effets, inventaire et événements d'autorité comme composants compacts, sans
   clés de prédiction, avec ordre de calcul déterministe, drapeau sale et échéancier.**
   P7 (et P6d pour les objets intelligents) ; bancs `prep-effets-jeu` et
   `prep-evenements-jeu`.
9. **Caméra, contrôleur de jeu, dialogues et quêtes : le système en module, les
   comportements en exemples éteints (modèle de DEC-190), les graphes en données avec
   conditions typées et fonctions Rust enregistrées, aucun script.** P6e (caméra
   cinématique), P7, P8 (éditeurs) ; bancs `prep-camera-collision`.
10. **Un format unique de test : commandes datées plus empreintes d'état, au service de
    la non-régression, de la preuve solo = deux pistes, du rejeu de bogue et du fichier d'or
    de sauvegarde ; et lire avant tout design les brevets cités (rechargement à chaud,
    cadrage de caméra, sauvegarde partagée).** P1 (infrastructure de test), P7 ; banc
    `prep-rejeu-jeu`.

---

## 11. Questions pour le mainteneur (la recommandation d'abord)

**Q1. Cadrage de la caméra et brevet de Unity (CA 3056269 C).**
- *Recommandé* : ne pas écrire de zone double (limite douce, limite dure, temps de suivi
  dépendant de l'écart) ; prendre un ressort amorti continu, et faire lire les revendications
  (et l'équivalent américain, que je n'ai pas cherché) par un conseil avant le design.
- Autre : écrire la zone double et la retirer si un conseil l'exige.
- Autre : ne pas offrir de cadrage automatique dans le moteur.

**Q2. Où écrire les mécaniques ?**
- *Recommandé* : un troisième design de P7, `mecaniques-de-jeu.md`, qui regroupe caméra,
  contrôleur, entrées, inventaire, sauvegarde, dialogues et quêtes, capacités, événements ;
  la sauvegarde et les entrées peuvent avoir leur propre design si elles grossissent.
- Autre : un chantier à part, P7b, après P7 (si P7 devient trop long).
- Autre : mécaniques dans les chantiers de leurs voisins (caméra en P6e, entrées en P2).

**Q3. Quels modules de mécaniques actifs par défaut dans un nouveau projet ?**
- *Recommandé* : entrées, caméra de base, sauvegarde actives ; inventaire, dialogues, quêtes,
  capacités éteints et conseillés par le moteur quand une scène en a besoin (DEC-101, DEC-108).
- Autre : tout éteint, le projet choisit.
- Autre : tout actif.

**Q4. Code natif rechargé à chaud : quelle règle pour la crate-frontière ?**
- *Recommandé* : attendre le banc `prep-recharge-code` ; si le correctif binaire gagne,
  l'`unsafe` reste dans une dépendance publiée et non chez nous (aucune crate-frontière
  nouvelle) ; si seule la bibliothèque dynamique convient, on fait le dossier de DEC-086.
- Autre : décider tout de suite pour la bibliothèque dynamique.
- Autre : ne pas offrir de rechargement du code natif, seulement des données (itération plus
  lente, aucun `unsafe`).

**Q5. Récupération de panique en livraison.**
- *Recommandé* : compiler le code de jeu avec la récupération active, système fautif suspendu
  et signalé ; accepter le surcoût s'il reste dans le bruit au banc.
- Autre : arrêt immédiat du processus avec un rapport (plus petit, plus rapide, un seul
  système fautif tue le jeu).
- Autre : récupération seulement en développement.

**Q6. Mods : WASM seulement, ou aussi des bibliothèques natives sur poste ?**
- *Recommandé* : WASM seulement, par une interface à nous ; aucun code natif d'un tiers.
- Autre : WASM, et bibliothèques natives sur Windows, Linux, macOS pour un jeu qui le choisit.
- Autre : pas de mods dans le moteur (le jeu les fait).

**Q7. Remappage et accessibilité des entrées : plancher.**
- *Recommandé* : XAG 107 comme plancher dans le moteur (remappage d'actions, inversion par
  axe, bascules, sensibilité ±50 %), testé par pseudo-scénarios.
- Autre : un plancher plus bas, et le jeu ajoute le reste.
- Autre : un plancher plus haut (périphériques adaptatifs, aide à l'intention par IA, mais
  voir le brevet Sony, §2).

**Q8. Format des conditions de dialogue et de quête.**
- *Recommandé* : expressions typées en données plus fonctions Rust enregistrées par nom
  stable ; pas de langage embarqué.
- Autre : seulement des fonctions Rust, sans expression en données (plus rapide, moins
  accessible à un non-programmeur).
- Autre : un petit langage d'expressions à nous, plus riche.

**Q9. Dialogue : adopter le langage de Yarn Spinner ou un format à nous ?**
- *Recommandé* : un format à nous, dans le format de scène (versions et migration), avec un
  convertisseur depuis Yarn si le mainteneur le veut ; la licence de l'adaptation Bevy n'est
  pas confirmée.
- Autre : le langage de Yarn tel quel, si sa licence entre dans `deny.toml`.
- Autre : un format à nous seulement, sans convertisseur.

**Q10. Les brevets de cette étude.**
- *Recommandé* : un conseil lit, avant les designs de P7, les revendications de
  US 11847433 (rechargement à chaud), CA 3056269 et son équivalent américain (caméra), et les
  demandes de sauvegarde partagée de Sony.
- Autre : les lire au moment du design de chaque mécanique.
- Autre : ne pas les lire et écarter les fonctions concernées.

---

## 12. Ce qui n'est pas vérifié

- **Aucune revendication de brevet lue en entier.** Les pages de brevet ouvertes étaient
  tronquées (au-delà de 100 000 caractères). Les statuts « actif » et les dates
  d'expiration viennent de Google Patents, qui les donne pour de simples suppositions.
- **Équivalents américains** du brevet de caméra de Unity : non cherchés.
- **Brevets de capacités et d'effets, de tests rejoués** : une recherche chacun, sans
  résultat ; cela ne prouve pas leur absence.
- **Licences** de `hot-lib-reloader`, `libloading`, Fyrox, `abi_stable`, `stabby`, `xabi`,
  `bevy_enhanced_input`, `bevy_yarnspinner`, `cargo-nextest`, de l'outil en ligne de commande
  de Dioxus et de `gilrs`/SDL3 : de mémoire ou non lues.
- **Maturité réelle de Subsecond en 0.18 de Bevy** : aucune note de version lue sur le
  sujet.
- **Chiffres** : les 500 ms de ThinLink n'ont pas de matériel ; les temps d'édition de liens
  viennent de l'auteur de `wild`, d'un tableau de l'auteur de `mold` et d'un résumé
  intermédiaire ; le gain de Cranelift vient de pages d'objectifs du projet Rust ; aucun
  n'est une mesure de notre moteur.
- **Règles de plateformes** : la règle 2.5.2 d'Apple n'est pas lue dans son texte officiel ;
  les restrictions des consoles viennent d'un vendeur de moteur de scripts, pas des
  documents officiels sous accord de confidentialité ; Android, iCloud, PlayStation, Switch,
  GameInput : non lus.
- **Wasmtime sur iOS et consoles** : niveau 3 pour iOS (source) ; l'utilité de Pulley pour
  des modules chargés sur appareil est une question posée sur le canal de discussion du
  projet, sans réponse trouvée.
- **Talk de Nesky** : le contenu des 50 points n'est pas lu ; **talks de saut et de
  sensation de contrôle** : cités de mémoire, non vérifiés.
- **Inventaire** : aucune source solide trouvée, la section est une inférence.
- **Quêtes** : le talk de Tim Cain n'est pas confirmé (miroir de wiki).
- **Windows : verrouillage des bibliothèques chargées** : pratique courante, non lue dans
  une source.
- **Limites de stockage Xbox** (16 Mo par blob, 256 Mo par joueur) : traduction non
  officielle.
- **Le coût de `panic=unwind`** n'est pas dans mes sources.
- Aucune recherche refusée pour cause de limite ; je me suis arrêté au budget (40 appels).
