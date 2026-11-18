# Étude : le travail en équipe sur un projet Trillion3D Desktop

Étude de recherche et développement (DEC-140), écrite le 2026-11-18. Elle ne contient ni design, ni spec, ni code.

**Marques.** Chaque affirmation porte une marque :

- **source** : lue dans le dépôt ou sur une page web citée ;
- **inférence** : mon raisonnement à partir de ce que j'ai lu, à contester ;
- **non vérifié** : je le crois, mais je n'ai pas pu le confirmer.

**Dates.** Les pages de documentation citées sont des pages vivantes, consultées le 2026-11-18, sans date de publication lue. Les sources datées le disent (Figma 2019, wiki Git LFS « époque 2.0 », aperçu Epic 4.27). **non vérifié** pour la version exacte de chaque page.

**Vendeurs.** Beaucoup de pages sur le sujet sont écrites par des vendeurs d'outils (Diversion, Anchorpoint, Assembla, Perforce). Je le signale chaque fois : ce sont des arguments commerciaux, pas des mesures. Les chiffres du banc Q-SC5 viennent du banc de préparation du dépôt (`scene.md`), je ne les ai pas refaits. Aucun chiffre ici n'est une mesure de cette étude ni de notre moteur. Aucune commande de build, de banc ou de git n'a été lancée, et aucune requête web ne contenait le nom du mainteneur, du projet ni un détail du dépôt.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 La demande

« surtout prévoir la partie travail en équipe : une équipe doit pouvoir travailler via git, mais comme moi je travaille avec le code ; travailler en équipe doit être simple et non contraignant ; c'est des choses importantes à mettre en place dès le début, non ? » **source**

Réponse courte : oui, mais pas tout. Quelques choses se décident dès P1 parce qu'elles touchent le **format des fichiers** (les changer plus tard casserait les projets déjà écrits). Le reste (boutons, fenêtres, session en direct) vient avec l'éditeur, sans rien casser si le format est bon. **inférence**

DEC-101 (chaque fonctionnalité est un module que le projet choisit), DEC-132 (toute action est une commande), DEC-136 et DEC-137 (multijoueur par défaut, serveur extractible) et DEC-141 (la machine de référence est un plancher) cadrent l'étude. **source**

### 1.2 Ce que le dépôt prévoit déjà

Le format de scène (`docs/design/scene.md`) a été pensé pour git. Bonne base.

| Ce qui existe | Où | Marque |
|---|---|---|
| Scène en texte TOML, un objet par bloc, un champ par ligne, objets dans l'ordre de la hiérarchie | `scene.md` §3.4 | source |
| Banc Q-SC5, 1 000 essais de fusion par git où deux auteurs touchent des objets différents : 950 propres, 50 en conflit (5 %). Rangé par identifiant : 19,4 % ; dans l'ordre de création : 100 % | `scene.md` §3.4 et §12 | source |
| Deux auteurs qui changent deux champs voisins du même objet (position et rotation) : git rend un conflit 1 000 fois sur 1 000 ; le dépôt appelle cela « la limite du format » et renvoie l'outil de fusion par champ à P8 | `scene.md` §3.8, tableau « Après une fusion par git » | source |
| Identité stable de 128 bits par objet, tirée avec une graine de session (deux personnes qui partent du même commit ne tirent jamais le même numéro) ; elle survit au renommage, au déplacement et à la fusion | `scene.md` §3.8 | source |
| Ordre des frères par une clé texte (indexation fractionnaire), pas par une liste dans le parent | `scene.md` §3.4, §3.8 | source |
| Version du type écrite sur chaque bloc (`@N`) : une fusion à moitié migrée reste juste | `scene.md` §3.4 | source |
| Écriture canonique : un objet inchangé s'écrit à l'identique, flottants stables, commentaires gardés | `scene.md` §3.4 | source |
| Marqueurs de conflit détectés à l'ouverture (`scene.parse_failed`), identifiants en double (`scene.object_id_duplicate`), références pendantes gardées et signalées | `scene.md` §3.8 | source |
| Une scène en un fichier ; en « tranches » (dossier, jusqu'à 256 fichiers choisis par un calcul sur l'identifiant) pour les grosses ; un fichier par objet est écarté ; un avertissement de taille existe déjà (`scene.file.shard_warn_bytes`, 8 Mio) | `scene.md` §3.4, §9 | source |
| **`scene.diff`** (`a`, `b`, `limit`) : différences par identité, objets ajoutés, retirés, changés, champs avant et après, surcharges ; et `scene.validate` | `scene.md` §9 | source |
| Un enregistrement refuse d'écraser un fichier changé par un `git pull` | `scene.md` §3.13 | source |
| Réglages en TOML, une clé par ligne ; le fichier du joueur seul est en JSON | `reglages.md` §3.11 | source |
| P8 prévoit « l'outil de fusion à trois voies » et le travail à plusieurs sur un projet versionné (DEC-088) ; P3b ne dit rien du contrôle de version | `P8-editeur.md`, DEC-088 | source |
| `.gitignore` et `.gitattributes` n'existent que pour le **dépôt du moteur** (`workspace.md`), pas pour un projet de jeu créé par `project.create` | `workspace.md`, `core.md` | source |
| Rien sur : verrous de fichiers, LFS pour un projet de jeu, serveur de cache partagé, pilote de fusion installé | recherche textuelle dans `docs/design/` et `docs/plan/` | source |

Ce que fait Unreal, d'après les specs (`core-modele-objet.md` §4.9) : un fichier par Actor (« One File Per Actor »), dont le chemin est fabriqué à partir d'un condensé du chemin de l'objet ; renommer un Actor déplace donc son fichier, et git y voit une suppression plus un ajout. « Aucune fusion automatique de deux versions d'un même paquet n'a été lue : l'unité de conflit est le fichier. » Les liens entre documents sont des chemins de noms qui cassent au renommage. **source**

**Trou principal :** le format est bon pour git, mais personne ne possède encore trois choses : l'outil qui fusionne mieux que git (le conflit « deux champs voisins »), la politique des fichiers lourds (images, modèles, sons), la politique de ce qui est généré (cuisson, caches). **inférence**

---

## 2. L'état de l'art, outil par outil

### 2.1 Unreal Engine (pour comparer)

**Un fichier par Actor (OFPA).** Epic dit qu'OFPA enregistre chaque Actor dans un fichier externe pour qu'un changement n'oblige pas à réenregistrer le niveau ; activé par défaut avec World Partition. Les noms de fichiers sont codés, ce qui rend les listes de changements illisibles ; l'éditeur affiche donc les noms d'Actors. Epic écrit qu'il faut soumettre depuis l'éditeur, que la prise en charge des « changelists » ne marche qu'avec Perforce, et qu'une soumission partielle peut laisser des références pendantes. **source** ([documentation Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/one-file-per-actor-in-unreal-engine))

Témoignages de forum : avec un gestionnaire autre que Perforce, on ne sait plus quels Actors ont changé ; les listes sont bruyantes. **source** ([OFPA hors Perforce](https://forums.unrealengine.com/t/ofpa-one-file-per-actor-with-source-control-that-isnt-perforce/1939817), [listes bruyantes](https://forums.unrealengine.com/t/bundle-change-lists-for-one-file-per-actor/259809))

Leçon : OFPA réduit les collisions sur le niveau, mais les fichiers restent binaires donc non fusionnables ; sans outil dans l'éditeur, git devient pénible. **inférence**

**Fichiers binaires et git.** Les `.uasset` sont binaires : git ne peut ni les comparer ni les fusionner. Le greffon git d'Epic est marqué beta ; un concurrent dit qu'il ne verrouille pas les fichiers (argument de vendeur). **source** ([Diversion](https://www.diversion.dev/knowledge-center-articles/uasset-version-control), [Anchorpoint](https://www.anchorpoint.app/blog/git-with-unreal-engine-5))

**Perforce.** Choix habituel des studios : un fichier est « sorti » par une personne, les autres le voient en lecture seule. Epic documente la connexion depuis l'éditeur. **source** ([Epic](https://dev.epicgames.com/documentation/unreal-engine/using-perforce-as-source-control-for-unreal-engine)) Les comparatifs disent Perforce plus fort sur les gros binaires, git avec LFS plus adapté aux petites équipes et au code ; presque toutes les sources sont des vendeurs. **source, biaisé** ([Sourcegraph](https://sourcegraph.com/blog/perforce-vs-git), [Anchorpoint](https://anchorpoint.app/blog/git-vs-perforce-for-game-development)) Beaucoup de studios mélangent : Perforce pour le jeu, git pour les outils. **source**, une seule page de guide, biaisée ([Perforce](https://www.perforce.com/node/7525))

**Multi-User Editing (Concert).** Un serveur héberge des sessions ; les participants partent du même contenu tiré du gestionnaire de versions, sur le même réseau local ou VPN. Epic écrit que la plupart des changements d'assets ne sont pas poussés tout de suite aux autres, et que sans soumission au gestionnaire de versions les autres ne verront pas ce qu'on a fait. Un témoignage de forum dit que l'hôte met en cache les opérations de gestionnaire de versions et doit soumettre à la fin. **source** ([aperçu Epic 4.27](https://docs.unrealengine.com/4.27/ProductionPipelines/MultiUserEditing/Overview/), [Anchorpoint](https://www.anchorpoint.app/blog/unreal-multi-user-editing)) ; le point sur l'hôte est **non vérifié**.

**Lore, nouveau en 2026.** Epic a ouvert Lore sous licence MIT, en Rust : un système centralisé, adressé par contenu (arbres de Merkle), prévu pour les gros binaires, né d'« Unreal Revision Control ». Le dépôt dit « pre-1.0 », interfaces et formats susceptibles de changer ; le verrouillage « scalable » est seulement prévu. **source** ([dépôt Lore](https://github.com/EpicGames/lore), [presse](https://linuxiac.com/epic-games-open-sources-lore-version-control-system/)) La date et le lien avec Unreal Engine 6 viennent d'articles de presse. **non vérifié**

### 2.2 Unity

- **Scènes et prefabs en texte YAML** (option « Force Text »), mais long et sans ordre pensé pour la fusion. **source** (guides ci-dessous) ; le « long et sans ordre » est une **inférence**.
- **Smart Merge (UnityYAMLMerge)** : outil fourni avec l'éditeur, branché dans git comme « mergetool » par une configuration par machine. Il ne résout que les changements qui ne touchent pas les mêmes objets ou composants ; sinon il retombe sur la fusion de texte. **source** ([doc Unity](https://docs.unity3d.com/ru/current/Manual/SmartMerge.html), [guide](https://gist.github.com/Ikalou/197c414d62f45a1193fd))
- **Conseils de Unity** : découper en prefabs, prefabs imbriqués, scènes additives, attention aux surcharges dans la mauvaise scène. **source** ([Unity](https://unity.com/blog/author-scenes-and-prefabs-with-verson-control))
- **Unity Version Control (ex-Plastic SCM)** : deux interfaces sur le même dépôt, une pour les programmeurs, « Gluon » pour les artistes ; Smart Merge préconfiguré. Que les artistes résolvent la plupart des conflits seuls est une étude de cas commerciale. **source** ([support Unity](https://support.unity.com/hc/en-us/articles/360047453371--Application-How-to-setup-UnityYAMLMerge-with-Unity-Version-Control-formerly-known-as-Plastic-SCM), [cas client](https://unity.com/resources/unity-devops-case-study-return-to-nangrim))
- Fichiers `.meta` (un par asset, qui porte l'identité) : à garder avec l'asset, sinon les liens cassent. **non vérifié** (connaissance générale).

Leçon : un texte, même mal rangé, ne suffit pas ; il a fallu un outil de fusion maison **fourni avec le moteur**. Notre format est mieux rangé, mais l'outil reste nécessaire. **inférence**

### 2.3 Godot

- Godot « vise à produire des fichiers lisibles et fusionnables » ; scènes en texte (`.tscn`). Le gestionnaire de projet peut créer `.gitignore` et `.gitattributes` ; le dossier `.godot/` (cache) est exclu ; LFS conseillé pour les gros fichiers et à installer avant le premier commit. **source** ([doc Godot](https://docs.godotengine.org/en/latest/tutorials/best_practices/version_control_systems.html))
- Pas de fusion par champ : un guide tiers résume que les conflits `.tscn` se résolvent à la main ; un ancien fil de forum signale des conflits fréquents sur les niveaux. **source** ([guide tiers](https://screwloose-games.github.io/documentation/content/guides/merge_conflicts/handling_merge_conflicts.html), [fil](https://ask.godotengine.org/91314/godot-best-practices-for-git))
- Ink & Switch dit que git voit une scène comme du texte et travaille sur un outil de versions « conscient de l'espace » (piste de recherche, pas un produit). **source** ([Backstitch](https://www.inkandswitch.com/project/backstitch/notebook/))

Leçon : Godot est la référence en bonne hygiène (fichiers générés par le projet, cache exclu, LFS). On la prend, et on ajoute l'outil de fusion. **inférence**

### 2.4 Bevy

Le nouveau système de scènes BSN est surtout du code pour l'instant ; Bevy veut un format `.bsn` plus tard, et la doc de la crate cite la « résolution des conflits de fusion » parmi les buts de la syntaxe courte. L'ancien `.scn.ron` existe encore. Rien d'écrit sur la fusion réelle. **source** ([bevy_scene 0.19.1](https://docs.rs/crate/bevy_scene/0.19.1), [explication](https://taintedcoders.com/bevy/bsn)) Rien de plus à en tirer. **inférence**

### 2.5 Roblox

- **Team Create** : édition à plusieurs dans le même lieu, en direct. Pour les scripts, un mode « Drafts » édite en privé puis « commit » vers le dépôt commun avec un message ; historique des versions pour les scripts et le lieu entier. **source** ([historique](https://create.roblox.com/docs/projects/version-history), [DevForum](https://devforum.roblox.com/t/script-draft-commits-logged-in-studio-activity-history/3571609))
- **Rojo** relie le dossier git au Studio. Deux modes décrits par Roblox : « complètement géré » (tout dans git, pas de Team Create) et « partiellement géré » (code dans git, mise en place des niveaux dans Team Create). Rojo écrase dans Studio ce qu'il gère. **source** ([complètement géré](https://create.roblox.com/docs/projects/rojo/fully-managed), [partiellement géré](https://create.roblox.com/docs/projects/rojo/partially-managed)) Une équipe s'est plainte de conflits en mode partiel. **source**, témoignage ([DevForum](https://devforum.roblox.com/t/partially-managed-rojo-git-workflow-in-teams/1381762))

Leçon : deux mondes qui cohabitent mal (édition en direct et git) obligent à choisir « qui possède quoi ». Pour nous, une session en direct doit finir **dans git** sans second dépôt. **inférence**

### 2.6 Git LFS, verrous, outils récents

- **Git LFS** remplace les gros fichiers par de petits pointeurs et garde le contenu sur un serveur. `git lfs track "*.png" --lockable` marque un type verrouillable : en lecture seule tant qu'on n'a pas fait `git lfs lock`. Les verrous demandent un serveur qui implémente l'interface ; Git LFS n'empêche pas un push s'il ne peut pas vérifier les verrous. **source** ([wiki Git LFS](https://github.com/git-lfs/git-lfs/wiki/File-Locking)), page ancienne (époque 2.0) : à revérifier.
- **Anchorpoint** : interface par-dessus git (GitHub, GitLab…), verrous exclusifs (jusqu'à 1 000 fichiers à la fois, dit le vendeur), greffons Unreal et Unity. **source**, vendeur ([Anchorpoint](https://www.anchorpoint.app/how-it-works), [Unreal](https://docs.anchorpoint.app/git/unreal/))
- **Diversion** : système de versions dans le nuage (pas git), synchronisation continue, verrous exclusifs pour ce qui ne se fusionne pas. **source**, vendeur ([Diversion](https://www.diversion.dev/game-development))
- **Jujutsu (jj)** : compatible avec les dépôts git ; un conflit est un objet qu'on garde et résout plus tard, sans bloquer. Encore expérimental. **source** ([jj](https://docs.rs/crate/jj-lib/latest))
- **Pilote de fusion personnalisé de git** : un programme par type de fichier, avec `.gitattributes` (`*.scene.toml merge=nom`) et une configuration dans `.git/config` (commande avec `%O %A %B`). Il ne tourne que si git ne sait pas fusionner seul. **source** ([Praqma](https://github.com/Praqma/git-merge-driver), [Git LFS merge driver](https://www.mankier.com/1/git-lfs-merge-driver))

Point pratique : la configuration du pilote vit dans `.git/config`, donc elle n'est **pas** versionnée ; chaque personne doit l'installer chez elle. **source** pour l'endroit, **inférence** pour la conséquence.

### 2.7 Édition en direct à plusieurs

- **Figma** : pas un CRDT pur. Un serveur par document fait autorité ; deux changements de propriétés différentes d'un même objet ne se gênent pas ; sur la même propriété, le dernier arrivé au serveur gagne ; pas besoin d'horloge puisque le serveur ordonne. **source**, résumés de l'article d'Evan Wallace de 2019 ([madebyevan.com](https://madebyevan.com/figma/how-figmas-multiplayer-technology-works/)) ; l'original n'a pas été relu et les résumés se contredisent sur les égalités : **non vérifié**.
- **Automerge / Ink & Switch** : documents partagés de type JSON qui se fusionnent seuls, avec historique, branches et fusion. **source** ([Automerge 2.0](https://automerge.org/blog/automerge-2/)) L'état de Patchwork : **non vérifié**.
- **Unreal Multi-User** : en direct, mais séparé du gestionnaire de versions (§2.1). **source**

Leçon : pour un éditeur où toute action est une commande, le modèle Figma (un hôte ordonne les commandes, dernier arrivé gagne par champ) est plus simple et suffisant qu'un CRDT (type de données qui fusionne seul des copies divergées). `scene.md` écarte déjà les CRDT comme modèle du document. **source** pour `scene.md`, **inférence** pour la conclusion.

### 2.8 Git dans l'éditeur, et ce que veulent les artistes

- Epic, Unity (Gluon), Anchorpoint et Diversion font la même chose : une interface qui cache git aux non-programmeurs (verrous visibles, un bouton pour envoyer, un pour recevoir, résolution guidée). **source**, pages de vendeurs.
- Les artistes veulent ne pas voir de mots comme « rebase », voir qui a verrouillé quoi, ne pas perdre de travail, envoyer sans comprendre les branches ; les programmeurs : ligne de commande, branches, revues, CI. **inférence** à partir des produits ; aucune étude indépendante trouvée. **non vérifié**
- **Bibliothèque git en Rust** : `gix` (gitoxide) est en Rust pur ; d'après un index tiers, la fusion de blobs et d'arbres est faite mais pas celle des commits, et l'état de `push` et de `status` complet était incertain. **source**, partielle ([crate-status](https://github.com/Byron/gitoxide/blob/c8bef2c39d4a6f8f547422405eb1827d520ea96d/crate-status.md)) Licence de `gix` non lue ; `libgit2` est en C, sous GPL avec exception de liaison (de mémoire) : `deny.toml` refuse la GPL, donc à exclure sans vérification. **non vérifié** / **inférence**

---

## 3. Ce qui fera de nous les meilleurs

### 3.1 Le principe

**Git reste la vérité. L'éditeur et les outils du moteur ne sont qu'une manière plus simple de s'en servir.** Un programmeur qui ouvre un terminal voit un dépôt git ordinaire, sans surprise ; un artiste qui n'a jamais lu la doc travaille avec trois boutons. **inférence**, conforme à la demande.

Quatre couches, chacune utilisable sans les suivantes :

1. **Les fichiers** : texte stable, bien rangé, fusionnable par git seul (le cas de 95 %).
2. **Un outil de fusion du moteur**, branché dans git, qui règle ce que git rate (champs voisins). Marche au terminal, sans éditeur.
3. **Les fichiers lourds** : LFS et verrous, avec des commandes du moteur qui cachent le détail.
4. **L'éditeur** : état de versions visible, boutons simples, présence, session en direct.

### 3.2 Pourquoi 95 % ne suffit pas

Un conflit sur 20 paraît peu. Mais Q-SC5 compte des essais sur des objets **différents** ; en équipe réelle, quelqu'un touche un objet souvent touché (la lumière du niveau, le joueur). Sur « champs voisins du même objet », c'est 100 % de conflits. **source** pour les chiffres, **inférence** pour la remarque. Un artiste qui voit `<<<<<<<` dans un fichier arrête de travailler : « simple et non contraignant » veut dire que **le conflit courant se règle seul, sans que la personne voie un outil de fusion**. **inférence**

### 3.3 Le pilote de fusion du moteur (le plus important)

Le format est canonique et le moteur sait lire un bloc : un programme peut fusionner **trois versions** (ancêtre, la mienne, la leur) **par objet, composant et champ**, grâce aux identités stables, puis écrire le résultat en forme canonique. **inférence**

Ce qu'il règle seul : deux champs voisins d'un même objet (le conflit à 100 %) ; deux insertions au même endroit (garder les deux, `scene.md` §3.8 le prévoit) ; un objet déplacé d'un côté et modifié de l'autre ; une version de type migrée d'un côté seulement.

Ce qu'il ne règle pas seul : le même champ changé des deux côtés vers des valeurs différentes. Il garde alors un résultat **valide** (pas de marqueurs dans le fichier) avec la liste des conflits dans un petit fichier à part que l'éditeur affiche : l'idée de jj, le conflit est une donnée et non un fichier cassé. **inférence** ; jj : **source**.

Installation : une commande du moteur (par exemple `project.vcs.setup`, appelée à la création du projet et à chaque ouverture dans l'éditeur, sans effet si déjà faite) écrit dans `.git/config` la ligne du pilote ; `.gitattributes` (versionné) dit quels fichiers l'utilisent. Si la machine n'a pas le pilote (un programmeur clone sans le moteur), git retombe sur sa fusion de texte : rien de cassé, seulement plus de conflits. **inférence**

Deux variantes, à départager par un petit banc (Q-SC5 existe déjà) :

- (a) séparer chaque champ par une ligne vide ou un commentaire pour que git fusionne seul : fichier plus long, diff moins lisible. Je crois que git fusionne des modifications séparées par au moins une ligne inchangée. **non vérifié**, à mesurer.
- (b) le pilote du moteur : ne change pas le fichier, demande un petit programme. **Recommandé**, parce que (a) ne résout ni le déplacement ni les migrations, et que (b) sert aussi à l'éditeur.

### 3.4 Un diff compréhensible

Un diff texte montre des lignes ; un humain veut lire « la caisse `Crate 12` est passée de (1, 2, 3) à (1, 2, 5) ». Les identités stables le permettent. **`scene.diff` existe déjà dans le design** (par identité : ajoutés, retirés, changés, champs avant et après) : **source**. Ce qu'il faut vérifier ou ajouter : que le résultat dise aussi **déplacé** et **renommé** (un déplacement déplace le bloc dans le fichier, « un retrait et un ajout dans le diff », défaut déjà noté en §3.4), avec des chemins lisibles, pour l'éditeur (panneau « Changements »), la ligne de commande et la CI. **inférence**

### 3.5 Quoi découper, et comment

Les designs offrent un fichier ou des tranches par hachage de l'identifiant. Pour les **équipes**, il manque une troisième idée, déjà possible avec les `[[include]]` (`scene.md` §3.9, §3.10) : **découper par zone de travail**, une scène par zone ou par propriétaire (niveau « ville », « donjon », éclairage, PNJ), assemblées par `include`. C'est ce que Unity conseille (scènes additives, prefabs) et ce qu'Unreal fait avec World Partition. **source** (§2.1, §2.2)

Les tranches éparpillent des objets voisins dans 256 fichiers : bon pour la taille et la vitesse, mauvais pour savoir « qui possède quoi » (pas de règle de revue par dossier, pas de verrou par zone). Donc **tranches pour les données denses générées, zones pour le travail humain**. **inférence**

### 3.6 Fichiers générés et fichiers locaux

Jamais dans git (Godot le fait dès la création) : le cache de cuisson et tout ce qui se recalcule (P4) ; `target/` ; les caches de shaders, de pipelines, d'aperçus ; l'état propre à une personne (disposition des fenêtres, derniers fichiers ouverts, sélection, réglages d'affichage ; le design des réglages sépare déjà un fichier « utilisateur », à dire aussi pour l'éditeur) ; les sauvegardes et temporaires de l'écriture atomique (`scene.md` §3.13). **source** pour Godot, le reste **inférence**.

Toujours dans git : les sources (scènes, réglages du projet, code Rust, matériaux en texte), les fichiers d'identité d'asset (§3.8), `Cargo.lock`, `.gitattributes`, la liste des modules du projet.

### 3.7 L'éditeur de première classe : P3b d'abord, P8 ensuite

**P3b** (premier éditeur), le strict minimum :

- une **pastille d'état** sur chaque scène et asset : propre, modifié, nouveau, en conflit, verrouillé par X ;
- un panneau **« Changements »** : objets changés depuis le dernier commit, avec le diff sémantique ;
- **trois boutons** : « Enregistrer la version » (commit, avec message), « Recevoir » (pull), « Envoyer » (push) ; `scene.save` reste distinct du commit : sauvegarder n'est pas versionner ;
- **rechargement quand le disque change** (le design refuse déjà d'écraser un fichier changé par un `git pull` ; l'éditeur doit proposer de recharger sans perdre les modifications non enregistrées) ; **source** pour le refus, **inférence** pour la suite ;
- **chaque geste est une commande** : `vcs.status`, `vcs.diff`, `vcs.commit`, `vcs.pull`, `vcs.push`, `vcs.lock`, `vcs.unlock`, `vcs.resolve` ; une IA ou un script s'en sert comme une personne. **inférence**, règle du dépôt ;
- **appeler le programme `git` du système** plutôt qu'une bibliothèque : même comportement que celui du programmeur, LFS et identifiants marchent tels quels, aucune licence de bibliothèque n'entre. `gix` n'est pas assez sûr aujourd'hui (§2.8), `libgit2` pose un problème de licence. **inférence** ;
- **un module au choix** (DEC-101) `versions` : non choisi, aucun code de versions dans le jeu livré ; éteint, rien. **source** pour la règle, **inférence** pour le nom.

**P8** (éditeur complet) : panneau « Conflits » (« ma valeur / leur valeur / l'ancienne », un clic pour choisir, aperçu 3D côte à côte, même pilote que §3.3) ; historique d'un objet (« qui a changé cette lampe, quand, pourquoi », possible grâce à l'identité stable) ; présence et session en direct (§3.9) ; aperçus de scène dans les demandes de fusion (§3.10). **inférence**

### 3.8 Les fichiers lourds (P4)

- **Les sources lourdes** (PNG, EXR, FBX, WAV, vidéos) vont dans **Git LFS par défaut**, marque « verrouillable » ; le moteur génère `.gitattributes` à la création du projet à partir d'une liste réglable (règle 4) ; l'éditeur met en lecture seule un fichier verrouillé par un autre et dit qui le tient. **source** pour LFS (§2.6), **inférence** pour l'ordonnancement.
- **Verrou = commande** : `asset.lock`, `asset.unlock`, `asset.lock.list`, qui appellent `git lfs lock` avec git et LFS. Un fichier lourd ne se fusionne pas : le verrou est la politique. **inférence**
- **Les verrous ne servent que pour ce qui ne se fusionne pas.** Scènes, matériaux, animations et réglages, qui sont du texte, **ne sont pas verrouillés** : programmeurs et designers ne voient jamais un verrou. **inférence**, répond à « non contraignant ».
- **Formats d'asset du moteur en texte quand c'est possible** (matériau, graphe, animation, tables de données), pour profiter du pilote ; le binaire est réservé aux médias bruts. **inférence**
- **Le cuit hors de git.** Le résultat de la cuisson est adressé par contenu (P4 le prévoit : « cook incrémental adressé par contenu », **source**), rangé dans un cache local, et un **cache partagé** (dossier réseau ou serveur HTTP) évite que chaque artiste recuise. Une machine de CI cuit à chaque commit de la branche principale et remplit le cache. Clé : empreinte de la source + réglages d'import + version du cuiseur. **inférence** ; le cache de données dérivées partagé d'Unreal : **non vérifié** ici.
- **L'identité d'un asset ne dépend pas de son chemin.** Unreal casse les liens au renommage sans redirection (spec §4.9) ; Unity a ses `.meta`. Pour nous : un petit fichier texte d'accompagnement (identité de 128 bits, réglages d'import) rangé à côté de l'asset, déplacé avec lui par une commande `asset.move`, et la CI refuse un asset sans accompagnement ou l'inverse. **inférence** ; forme à valider par l'architecte de P4.
- **Ne pas lier le moteur à git seul.** Perforce reste le choix de beaucoup de studios ; Diversion et Lore apparaissent. Les commandes `vcs.*` s'écrivent contre une interface (« fournisseur de versions »), git en premier. Lore (MIT, Rust) est compatible avec `deny.toml` mais « pre-1.0 » : à surveiller, pas à adopter. **source** pour la licence et l'état, **inférence** pour la conduite.

### 3.9 En direct à plusieurs (P8)

**Modèle proposé** (le principe de Figma, pas son code) : un hôte (l'éditeur d'un membre, ou un `t3dd serve` sans fenêtre) tient la scène ; les membres lui envoient des **commandes** ; il les ordonne et les rediffuse ; sur un même champ le dernier arrivé gagne, sur des champs différents tout passe. **source** pour Figma, **inférence** pour l'application.

Pourquoi il va bien chez nous : toute action est déjà une commande (règle 3, C-8), donc le flux de commandes **est** le flux de collaboration et le journal d'annulation ; DEC-136 pose déjà « un serveur qui fait foi » pour le jeu, même mécanique (commandes ordonnées, rejeu) ; une IA qui pilote l'éditeur par MCP est un membre comme un autre. **source** pour la règle et DEC-136, **inférence** pour la conséquence.

**Présence** : pour chaque membre, nom, couleur, caméra et sélection visibles, et un marqueur « Alice édite cet objet » (verrou **conseillé**, pas bloquant). Le détail de la présence d'Unreal Multi-User n'a pas été lu. **inférence**, **non vérifié** pour Unreal.

**Comment une session finit dans git :**

1. Elle démarre sur un **commit de base** connu (comme Unreal) ; qui n'a pas ce commit est invité à le récupérer. **inférence**
2. Pendant la session, l'hôte garde l'état sur disque ; les opérations git (pull, changement de branche) sont désactivées sur la machine pour ne pas changer les fichiers sous les pieds de tous. **inférence**
3. À la fin, **l'hôte fait un commit normal**, les autres membres en co-auteurs dans le message (la ligne `Co-authored-by` est une convention de git que GitHub comprend : **non vérifié** ici). Les autres reçoivent ce commit par un pull ordinaire.
4. Si quelqu'un a travaillé hors session, c'est une fusion git ordinaire avec le pilote de §3.3.

Il n'y a **qu'une histoire**, celle de git, contrairement à Roblox (Team Create d'un côté, Rojo de l'autre). **inférence** Ce n'est pas un CRDT : Automerge sert à fusionner des copies divergées hors ligne ; ici git fait ce travail et la fusion par champ est dans le pilote. À ne considérer que pour du travail en direct hors ligne. **inférence**

### 3.10 La revue (demandes de fusion)

- **Contrôle de contenu en CI** : une commande `project.validate`, la même que l'éditeur appelle avant un commit, qui lit tous les documents et refuse marqueur de conflit laissé, identifiant en double, référence pendante, accompagnement manquant, mauvaise fin de ligne, réglage inconnu. Les détections existent dans `scene.md` §3.8 et `scene.validate` aussi ; la commande unique est une **inférence**.
- **Diff sémantique en commentaire** de la demande de fusion. **inférence**
- **Aperçus** : la CI lance le moteur sans fenêtre (le serveur sans fenêtre est prévu en P9b, DEC-137) et rend une image des scènes modifiées, jointe au commentaire. **inférence** ; aucun moteur ne le fait de série à ma connaissance : **non vérifié**.
- **Règles de revue par dossier** (`CODEOWNERS` de GitHub / GitLab) : artistes sur les assets, designers sur les zones, programmeurs sur le code ; possible parce que la découpe par zone suit les dossiers. **inférence**

### 3.11 Une journée de travail, selon la taille

**Solo.** Aucune configuration visible. À la création : dépôt git initialisé, `.gitignore` et `.gitattributes` écrits, pilote installé. Les sauvegardes locales de scène restent des points de reprise privés. **inférence**

**Petite équipe (3 à 10).** Dépôt sur GitHub, GitLab ou autre ; branche principale protégée, branches courtes, demandes de fusion relues. Programmeurs : terminal. Designers : éditeur, « Enregistrer la version / Recevoir / Envoyer ». Artistes : LFS avec verrous, pastille « verrouillé par ». La CI valide le contenu et remplit le cache de cuisson. **inférence**

**Grande équipe ou studio.** Mêmes fichiers, mais plusieurs dépôts ou clonage partiel pour les assets ; Perforce, Diversion ou Lore à la place de git + LFS (le fournisseur est interchangeable) ; cache partagé et fermes de cuisson ; règles de revue par dossier ; branches de sortie. Limite connue : git avec des dizaines de gigaoctets d'assets, où Perforce reste réputé plus à l'aise (sources de vendeurs). **inférence**

Dans tous les cas, **le programmeur n'est jamais forcé de passer par l'éditeur** (le projet reste un dossier git avec des fichiers texte, des commandes `t3dd` et le programme `git`) et **l'artiste n'est jamais forcé de toucher git**. **inférence**

### 3.12 Les risques

- Le pilote est un programme de plus à maintenir, et une fusion « automatique mais fausse » est pire qu'un conflit. Q-SC5 compte déjà « aucune fusion propre mais fausse » ; même exigence pour le pilote (tester 10 000 fusions au hasard contre un résultat calculé à la main). **inférence** ; Q-SC5 : **source**
- Les verrous LFS dépendent du serveur ; GitHub et GitLab les supportent, d'autres non. Prévoir « verrou non supporté » (message clair, pas d'échec silencieux). **source** pour la dépendance (wiki LFS), **inférence** pour la conduite.
- Session en direct : un hôte exposé sur internet est une surface d'attaque ; authentification et chiffrement à concevoir (sujet de P8, pas de P1). **inférence**
- La machine de référence n'exécute que macOS : fins de ligne, chemins et verrous sous Windows et Linux sont conçus sans être mesurés. **source** (règle 08)

### 3.13 Les dix recommandations les plus importantes

1. Mettre l'algorithme de fusion par champ (`scene.merge`) dans P1 et non P8 ; l'écran de résolution reste en P8.
2. Brancher cet algorithme dans git comme pilote de fusion, installé par une commande du moteur à chaque projet.
3. Étendre `scene.diff` (déjà dans `scene.md`) en diff sémantique complet (déplacé, renommé, chemins lisibles) pour le terminal, l'éditeur et la CI.
4. Découper les scènes par zone de travail avec `include` ; garder les tranches par hachage pour les données denses.
5. Faire générer par `project.create` : `.gitignore`, `.gitattributes`, et la séparation réglages partagés / état local de l'éditeur.
6. Garder hors de git tout ce qui se recalcule (cuisson, caches, `target/`), avec un cache de cuisson partagé rempli par la CI.
7. Fichiers lourds dans LFS, verrouillables, avec `asset.lock*` ; jamais de verrou sur du texte.
8. Rendre l'identité d'un asset indépendante de son chemin (fichier d'accompagnement), avant que les scènes ne figent leurs liens.
9. Collaboration en direct par un hôte qui ordonne les commandes (modèle Figma), terminée par un commit ordinaire avec co-auteurs : une seule histoire, celle de git.
10. Écrire les commandes de versions contre une interface (git d'abord, puis Perforce, Diversion ou Lore) et appeler le programme `git` du système plutôt qu'une bibliothèque.

---

## 4. Ce que les designs de P1 doivent prévoir dès maintenant

Principe : ce qui est raté en P1 oblige à **migrer les fichiers des utilisateurs** plus tard. Ce qui ne touche que l'éditeur peut attendre. Vérifié dans les designs le 2026-11-18 :

| # | À prévoir | Design et section | Déjà là ? | Pourquoi maintenant |
|---|---|---|---|---|
| 1 | **Fusion à trois voies par objet, composant et champ**, fonction du document de scène (pas de l'éditeur), commande `scene.merge {base, ours, theirs}`, sortie sans marqueur, conflits à part ; variante « avec pilote » du banc Q-SC5 : 0 conflit sur « champs voisins », 0 fusion fausse. Le verbe `merge` n'est pas dans la liste de `commandes.md` §9.3 : amendement nécessaire | `scene.md` §3.8 (« Après une fusion par git »), §9, §14 ; `commandes.md` §9.3 | Non : `scene.md` dit « l'outil de fusion par champ est à P8 » (§3.8, §8, §13) ; le format canonique, sans perte, la rend possible | L'algorithme ne dépend que du format ; dire « P8 » laisse l'équipe sans outil pendant des mois |
| 2 | **Diff sémantique** : que `scene.diff` dise aussi déplacé et renommé, avec chemins lisibles ; même fonction que la fusion | `scene.md` §9 | **En partie** : `scene.diff` existe (ajoutés, retirés, changés ; champs avant et après) | Sert la CI et l'éditeur |
| 3 | **Politique de découpage par zone** : une scène par zone, `include` ; les tranches pour les données denses ; l'avertissement de taille dit « découpez par zone avant de découper par hachage » ; vérifier que `include` entre zones ne crée pas de conflit d'identités | `scene.md` §3.4, §3.10 | **En partie** : `include`, tranches et `scene.file.shard_warn_bytes` (8 Mio) existent ; la règle d'usage n'est pas écrite | Une scène de 50 Mo en un fichier gêne l'équipe ; changer plus tard coûte une migration |
| 4 | **Ce que `project.create` génère** : `.gitignore` (cuisson, états locaux de l'éditeur, temporaires d'écriture atomique, `target/`), `.gitattributes` (`text eol=lf`, `merge=` pour nos fichiers, LFS et `lockable`), installation du pilote (`project.vcs.setup`) ; **séparation entre réglages partagés du projet et état local par personne** | `core.md` §3.6 point 5, §9 (`t3dd_project`, `project.create`) ; `reglages.md` §3.11 | **Non** : `project.create` n'écrit que le manifeste ; `.gitignore` et `.gitattributes` n'existent que pour le dépôt du moteur (`workspace.md`) ; `reglages.md` sépare déjà un fichier utilisateur | Sans `.gitignore`, des caches finissent dans git, impossible à réparer proprement |
| 5 | **Mêmes règles de fusion pour tout fichier de projet versionné** (liste des modules, réglages, tables de données) : une clé par ligne, ordre canonique, identifiants stables | `reglages.md` §3.11 ; `core.md` §3.6 (manifeste) | **En partie** (réglages en TOML, une clé par ligne) ; à vérifier pour le manifeste des modules | Un fichier de projet qui fusionne mal gâche la politique des autres |
| 6 | **Écriture canonique vérifiée en CI** : relire puis réécrire donne le même fichier sur tout le dépôt ; migration paresseuse (objet par objet, au premier enregistrement) ou en un commit à part annoncé | `scene.md` §12 ; `workspace.md` (contrôles) | **En partie** : écriture canonique prévue (§3.4) ; le contrôle sur tout le dépôt et la règle de migration paresseuse sont à écrire | Une migration qui réécrit tout fait un commit énorme et un conflit général |
| 7 | **`project.validate`**, une commande qui regroupe les détections (marqueur de conflit, identifiant en double, référence pendante, accompagnement manquant) | `commandes.md` (domaine `project`, §9.2) ; `scene.md` §9 | **En partie** : les détections et `scene.validate` existent | Appelable d'un seul endroit par la CI et l'éditeur |
| 8 | **Identité d'asset indépendante du chemin** : décider la forme (fichier d'accompagnement ou index central) avant que les liens « document → asset » ne figent | `scene.md` §3.9 (liens) ; `P4-assets.md` ; demande à l'architecte d'`assets.md` | **Non** : les liens d'asset ne sont pas encore définis | Si les liens sont des chemins, il faudra les réécrire tous |

Ce qui **n'est pas** pour P1 : boutons, panneaux, présence, session en direct, fournisseurs de versions, cache partagé. Ils s'appuient sur les points ci-dessus et n'exigent aucun changement de format. **inférence**

---

## 5. Où le reste se range dans le plan

| Sujet | Chantier | Document | Notes |
|---|---|---|---|
| Fusion, diff sémantique, `project.validate`, découpage par zone, `.gitignore` et `.gitattributes` générés, écriture canonique vérifiée | **P1** | `scene.md`, `commandes.md`, `core.md`, `reglages.md`, `workspace.md` | §4 |
| Identité d'asset indépendante du chemin ; accompagnement ; `asset.move` | **P4** | `assets.md` | demande à adresser avant la fin de P1 |
| LFS par défaut, `lockable`, `asset.lock*` ; cuit adressé par contenu, cache partagé, CI qui le remplit | **P4** | `assets.md` | git + LFS d'abord |
| Interface « fournisseur de versions », module `versions` | **P3b** (interface), **P8** (autres fournisseurs) | `editeur.md` | commandes `vcs.*` |
| Pastilles, panneau « Changements », trois boutons, rechargement après changement du disque | **P3b** | `editeur.md` | appelle le `git` du système ; chaque geste est une commande |
| Panneau « Conflits » (trois voies, aperçu 3D), historique d'un objet | **P8** | `editeur-complet.md` | utilise l'algorithme de P1 |
| Présence, session en direct, fin de session en commit | **P8** | `editeur-complet.md` | réutiliser le flux de commandes et le serveur qui fait foi (DEC-136) |
| Hôte `t3dd serve` sans fenêtre, aperçus de CI | **P8** (sessions), **P9b** (serveur sans fenêtre) | brief P9b | authentification à concevoir |
| Aperçus d'images de scène dans les demandes de fusion | **P8**, après le rendu | `editeur-complet.md` | dépend du rendu sans fenêtre |
| Documentation d'usage de l'équipe, en anglais | tous | `docs/manual/` | page « Working in a team » dès P3b |

---

## 6. Les bancs de préparation à écrire avant de choisir

Sur la machine de référence (MacBook Pro M2 Max) seulement.

1. **Fusion par pilote contre git seul** : étendre Q-SC5 (1 000 essais par disposition) avec le pilote ; mesurer conflits sur « champs voisins » et fusions fausses (cible 0).
2. **Variante (a)** : git fusionne-t-il des champs séparés par une ligne inchangée ? Tranche entre (a) et (b) de §3.3.
3. **10 000 fusions au hasard** du pilote comparées à un résultat calculé à la main.
4. **Diff sémantique** : coût de `scene.diff` sur deux grosses scènes (déplacements et renommages inclus).
5. **Migration paresseuse** : taille du commit et nombre de conflits d'une migration paresseuse contre une migration totale.
6. **Cache de cuisson partagé** : taux de réussite et temps gagné pour une équipe simulée (à mesurer en P4).

---

## 7. Ce qui n'est pas vérifié

- Le comportement exact de git quand deux modifications sont séparées par une seule ligne inchangée (variante (a)).
- La documentation officielle d'Epic sur les verrous sous OFPA avec Perforce, et l'état actuel du greffon git d'Epic : ce qui précède vient de forums et de vendeurs.
- Multi-User Editing : seulement des résumés ; le comportement de l'hôte en fin de session est un témoignage de forum ; la présence et les verrous d'objets ne sont pas lus.
- L'article original de Figma, lu par des résumés qui divergent sur les égalités.
- Lore : la date d'annonce, le lien avec Unreal Engine 6, ses verrous et sa fusion (la page officielle n'en parle pas).
- Anchorpoint, Diversion, Assembla, Perforce : tous les chiffres et comparaisons sont des arguments de vendeurs ; aucune mesure indépendante trouvée.
- `gix` : état courant de `status`, `push` et de la fusion de commits ; licence non lue. `libgit2` : licence citée de mémoire.
- La convention `Co-authored-by` : connue, non relue ici.
- Les `.meta` d'Unity et le cache de données dérivées partagé d'Unreal : connaissance générale.
- Les besoins réels des artistes et designers : aucune étude indépendante, c'est ma synthèse des produits.
- Les noms et numéros de design de la partie 4 ont été relus le 2026-11-18 ; une section peut bouger aux amendements.

---

## 8. Questions pour le mainteneur

À poser en questionnaire (DEC-088). Ma recommandation est en premier.

1. **La fusion champ par champ des scènes (`scene.merge`) : en P1 ou en P8 ?** **Recommandation : l'algorithme et la commande en P1, l'écran de résolution en P8.** L'algorithme ne dépend que du format ; en P8, l'équipe resterait des mois avec 100 % de conflits sur « champs voisins ». Coût : un lot de plus en P1 (et un amendement de `scene.md` et de la liste des verbes de `commandes.md`). Alternative : tout en P8, dépôt inchangé.
2. **Un projet neuf crée-t-il lui-même `.gitignore`, `.gitattributes` et installe-t-il le pilote ?** **Recommandation : oui**, comme Godot ; sans cela, des caches finissent dans git et ne s'enlèvent pas proprement.
3. **Git LFS par défaut pour les fichiers lourds, avec verrous sur eux seulement ?** **Recommandation : oui**, liste de types réglable ; jamais de verrou sur du texte, pour ne pas freiner l'équipe.
4. **Identité d'un asset : fichier d'accompagnement à côté de l'asset, ou index central ?** **Recommandation : fichier d'accompagnement** (se déplace avec l'asset, fusionne comme du texte) ; à confirmer par l'architecte de P4, mais le choix de lier par identité plutôt que par chemin se prend avant que `scene.md` ne fige les liens.
5. **Git par le programme `git` du système, ou par une bibliothèque ?** **Recommandation : le programme du système**, derrière une interface « fournisseur de versions » qui laisse la place à Perforce, Diversion ou Lore.
6. **La session en direct à plusieurs : en P8, par un hôte qui ordonne les commandes, terminée par un commit ordinaire ?** **Recommandation : oui, et rien en P1** ; la sécurité de l'hôte se conçoit avec P8.

---

## 9. Sources

Les liens sont dans le texte, à côté de chaque affirmation. Pages consultées le 2026-11-18.

Dépôt : `docs/design/scene.md` (§3.4, §3.8, §3.9, §3.10, §3.13, §9, §12), `reglages.md` (§3.11), `core.md` (§3.6, §9), `commandes.md` (§9.3), `workspace.md`, `docs/plan/decisions.md` (DEC-088, 101, 132, 136, 137, 141), `P4-assets.md`, `P8-editeur.md`, `docs/regles/08-machine-de-reference.md`, `docs/specs/core-modele-objet.md` §4.9.
