# etude-code-de-jeu — 3. L'état de l'art, partie 1 : écrire et recharger le code de jeu … 3.9 Ce qui se recharge sans code : les données
Index : [etude-code-de-jeu.md](002-etudes-etude-code-de-jeu.md)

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

**Ce que fait l'app de référence, pour comparer** (source : la spec `script-et-code-de-jeu.md` §4.4,
lecture du code, et un fil de discussion sur Live++) : rechargement historique fragile,
correctif binaire **sous Windows seulement** (Live++, produit commercial de Molecular
Matters, qui agit sur le code machine, source : forum de l'app de référence et page JetBrains). Le défaut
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
monde de l'ECS, qui appartient au moteur, pas au module de jeu (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`). Reste deux
exigences :

1. **Identifier un type par un nom stable, jamais par `TypeId`** pour tout ce qui doit
   traverser un rechargement. `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` utilise des clés par ordre d'inscription et note
   (§« stable entre processus ») que les noms stables sont pour P8 et P9 ; le
   rechargement est un troisième besoin de la même chose.
2. **Quand la disposition d'un composant change, passer par la voie de la scène** : écrire
   les champs `saved` par la sérialisation de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, remplacer le code, relire avec le
   pas de migration de version par type. Le moteur a déjà ce mécanisme (versions par type,
   alias, migrations rejouables, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.5) ; l'utiliser pour le rechargement évite un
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

`docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/001-etude-debug.md` couvre les outils généraux et DEC-144 en tire les modules. Ce que le code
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
défaut (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`). **Inférence** : c'est ce qui sert sur toutes les plateformes, consoles
et iOS compris, parce qu'il ne charge pas de code. Un jeu livré peut même le garder pour
ses correctifs d'équilibrage (données signées), ce que la règle d'Apple sur le code
téléchargé ne gêne pas tant qu'il n'y a pas de code (voir §7, avec la réserve).

---

