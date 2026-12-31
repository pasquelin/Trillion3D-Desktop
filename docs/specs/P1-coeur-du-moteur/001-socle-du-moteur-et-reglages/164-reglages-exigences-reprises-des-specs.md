# reglages — 2. Exigences reprises des specs … Notions de Trillion3D sur les niveaux de rendu
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### Spec `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`

`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§2) répond à EX-1 à EX-15 et à Q-1 à Q-12 et renvoie ici EX-16 à EX-25 et
Q-13 à Q-18. Leurs formulations ne sont pas prises pour acquises : chacune reçoit une
garantie de ce design.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-2` (part réglages) : réglages et provenance lisibles par commande | §3.7, §9 : `setting.get`, `setting.source.list` |
| `EX-3` (part réglages) : résultat structuré, `unchanged` distingué | §3.8 : l'enveloppe de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.2, avec les avertissements typés de ce design |
| `EX-7` sources hiérarchisées, tracées, retirables | §3.4 (six sources), §3.7 (provenance), `setting.clear` et ses variantes par source (§9) |
| `EX-16` une déclaration : type, défaut et origine, bornes, unité, description, catégorie, moment d'effet ; validité vérifiée à chaque écriture, par tous les canaux, avec la plage admise | §3.3 (déclaration), §3.8 (validation, une seule fonction pour tous les chemins : commande, fichier, ligne de commande, profil) ; la catégorie est le domaine et le groupe du nom (§3.3) |
| `EX-17` la valeur lue est celle qui tourne ; la valeur déclarée est appliquée | §3.9 : les consommateurs lisent la structure publiée, faite des défauts déclarés au démarrage ; aucun effet n'est porté par un rappel qui ne tournerait qu'à une écriture (le même appel sert au démarrage et au changement, §3.10) ; une valeur en attente de rechargement se lit à part (§3.10) |
| `EX-18` nom inconnu signalé, avec nom et source ; module connu mais absent : valeur gardée ; écriture non convertible refusée | §3.11 : nom inconnu → erreur avec fichier, ligne et noms proches ; domaine d'un module absent du projet → ligne gardée dans le fichier, non appliquée, signalée ; aucune conversion (§3.8, essai en §3.11) |
| `EX-19` profil nommé, choisi et retiré par son nom, composition prévisible, profil inconnu ou parenté incohérente signalés | §3.5 : un profil est choisi par un **sélecteur**, qui est un réglage ; composition sans dépendance à l'ordre d'arrivée ; profil inconnu, parent absent, cycle : erreurs |
| `EX-20` niveaux de qualité lisibles par commande, avec groupes, niveaux et effet de chacun | §3.5, §9 : `setting.selector.list`, `setting.profile.describe`, `setting.profile.diff` ; le contenu des niveaux est à `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` |
| `EX-21` provenance : source gagnante, sources masquées, valeur qui reviendrait ; refus avec ce qui a bloqué ; écriture identique distinguée | §3.7, §3.8 |
| `EX-22` ordre écrit, sans dépendance à l'arrivée ; un choix explicite de l'utilisateur n'est pas écrasé par une couche ultérieure | §3.4 : l'ordre est une constante ; aucune source ne s'ajoute en cours de route (§3.4, « pas de source qui va et vient ») |
| `EX-23` choix de l'utilisateur distingué des défauts, retirable, enregistrable ; un changement de version dit ce qui est gardé ou perdu | §3.11 : le fichier utilisateur garde les choix explicites, même égaux au défaut ; `setting.user.clear`, `setting.save` ; migration avec rapport |
| `EX-24` liste, bornes, unité, défaut, valeur effective, moment d'effet et attente de rechargement par commande, avec un schéma ; l'éditeur en tire ses formulaires | §3.14, §9 : `setting.list`, `setting.describe`, `setting.get_schema`, `setting.pending.list` |
| `EX-25` invalidation fine : un consommateur est prévenu de ce réglage, seulement quand la valeur effective change | §3.10 : détection de changement par structure et bits par champ ; écriture identique : personne n'est prévenu |

Questions ouvertes reprises :

| Question | Réponse |
|----------|---------|
| `Q-13` niveau de qualité : profil comme les autres, ou axe à part ? Le choix de l'utilisateur face à un profil qui impose ? | **Un niveau est un profil, choisi par un sélecteur.** Un sélecteur est un réglage de choix dont chaque valeur nomme un profil ; il y a un sélecteur par groupe (un axe), et un sélecteur global dont les profils posent les sélecteurs de groupe (§3.5). Ce qu'un profil d'appareil voulait **imposer** pour protéger la machine devient une **limite** (§3.6), qui borne toutes les sources ; ce qu'il **préfère** est une valeur de la source « plateforme », que le choix de l'utilisateur bat. Le joueur qui baisse un groupe voit donc toujours l'effet (contraire de CL-22), dans les limites de sa machine, et la réponse le dit quand une limite a joué |
| `Q-14` deux profils actifs sur le même réglage : ordre, priorité déclarée ou erreur ? | **Erreur au chargement, sauf préséance écrite.** Les profils d'un sélecteur de groupe ne touchent que les réglages de leur groupe, déclaré à côté de chaque réglage : deux groupes ne peuvent pas se chevaucher. Deux profils libres qui posent le même réglage sont refusés au chargement, sauf si l'un déclare passer après l'autre (`after`). Deux profils de plateforme suivent l'ordre écrit dans le projet (§3.5, §3.6) |
| `Q-15` retour en arrière d'un profil, retour au défaut, sans écraser un niveau posé plus haut entre-temps | Il n'y a **ni pile de sauvegarde ni restauration** : chaque source garde ses valeurs à part, et la valeur effective se recalcule. Retirer un choix (`setting.clear` sur la source qui l'a fait) fait reparaître ce qui est dessous ; ce qu'une source plus haute a posé n'est jamais touché, puisque rien n'a été écrasé (§3.7) |
| `Q-16` une préférence égale au défaut est-elle une préférence ? Que garde le fichier quand le défaut change ? | **Oui**, si l'utilisateur l'a choisie : le fichier garde chaque choix explicite, pas une différence avec le défaut du moment. Quand un défaut change dans une version suivante, le choix reste ; ce qui n'a pas été choisi suit le nouveau défaut. La migration dit ce qui est gardé, renommé ou abandonné (§3.11). Confirmé par le mainteneur (§13, question 2, DEC-108) |
| `Q-17` la ligne de commande : une source ordinaire, ou toujours au-dessus ? | Elle écrit dans la source **session**, la plus forte, et y reste : une couche relue plus tard (fichier modifié, faits nouveaux) ne la dépasse jamais, puisqu'aucune source ne s'ajoute au-dessus. Dans la session, l'ordre est celui des appels (ligne de commande d'abord, puis les commandes dans l'ordre où l'écrivain unique du registre les applique, §3.10) ; la provenance distingue les deux (§3.12). Une valeur de session peut viser un seul monde (`nom@piste`), et bat alors la valeur de session commune à tous (§3.4) |
| `Q-18` un réglage peut-il changer d'effet sans être réécrit, et comment le consommateur le sait-il ? | Oui : un profil choisi plus bas, un fait de l'appareil, un fichier relu ou une limite peuvent changer la valeur effective. Le consommateur est prévenu de la même façon que pour une écriture, puisque la notification suit la **valeur effective**, pas l'écriture ; l'événement `setting.changed` en porte la cause (§3.10) |

### Règle `10-tout-reglable.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `REG-1` rien en dur | §3.15 : contrôle automatique des littéraux dans le code du moteur, bloquant (DEC-108) ; ce qui reste à la relecture de conformité est dit |
| `REG-2` une déclaration, une fois | §3.3 : la structure de réglages est la déclaration ; le défaut du code n'existe qu'à cet endroit (le constructeur par défaut de la structure en est tiré) |
| `REG-3` toujours un défaut justifié ; démarrage sans aucun fichier | §3.3 : `origin` obligatoire (mesure, indice de Trillion3D, norme, fait de l'appareil, ou « à mesurer » avec son banc) ; test `starts_without_any_file` |
| `REG-4` fichier, ligne de commande, commande, éditeur : même registre | §3.8 : une seule fonction de validation et d'écriture ; l'éditeur n'a pas d'autre voie que les commandes (P3b) |
| `REG-5` priorité explicite, origine par commande | §3.4, §3.7 |
| `REG-6` validé ; combinaisons invalides détectées et expliquées | §3.8 : bornes à l'écriture ; contrôles de combinaison déclarés par ensemble de réglages, qui nomment les réglages en cause et leurs sources |
| `REG-7` à chaud par défaut ; rechargement ou build déclarés avec la raison | §3.10 : trois moments, et la cible du rechargement ; §3.13 pour le build |
| `REG-8` sans coût : valeurs résolues aux frontières de frame, sans recherche ni verrou ; un changement n'invalide que ce qui en dépend | §3.9, §3.10 : résolues par la tâche de réglages, appliquées à l'étape 1c du pas de chaque monde, figées pour tout le pas |
| `REG-9` découvrable ; l'éditeur tire ses formulaires du schéma | §3.14 |
| `REG-10` reproductible : l'ensemble effectif s'exporte et se réapplique ; chaque banc l'enregistre | `setting.export`, `setting.import` (§9) ; la commande d'un banc enregistre `setting.export` avec ses résultats (§3.14) |
| `REG-11` regroupable : niveaux, profils | §3.5 |
| `REG-12` ouvert aux jeux | §3.3 : un jeu déclare ses réglages par la même macro ; son domaine est le sien (`game.*` ou celui de ses modules) |
| `REG-13` vérifié en CI : défaut, bornes, description, trois surfaces | §12, test C-9 |
| `REG-14` jamais sans effet en silence | §3.8 : avertissement `setting.masked`, qui nomme la source ou le réglage qui l'emporte ; `setting.outweighs` pour une valeur qui en emporte une autre (la décision 45 (`223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`)) |

Points que la règle laisse au design :

| Point à trancher | Réponse |
|------------------|---------|
| Format du fichier de réglages, lecture sans blocage | §3.11 : TOML 1.1 par `toml_edit` pour les fichiers de l'auteur (règle 1 de `prep-reglages-formats` tenue : 1 000 clés lues en 0,34 ms pour un budget de 2 ms) ; **JSON pour le fichier du joueur** (règle 2 : `toml_edit` ajoute 161,8 Kio au jeu livré, au-delà de 150 Kio) ; chiffres et sources au §12, « Résultats de `prep-reglages-formats` » ; lecture et écriture en tâche de fond, échange par la tâche de réglages |
| Forme de la déclaration, ce que la compilation vérifie | §3.3 |
| Comment un système reçoit ses valeurs sans recherche par nom | §3.9 |
| Comment s'exprime la dépendance entre un réglage et ce qu'il invalide | §3.10 : par la structure que lit le consommateur, les bits par champ, et une étiquette de coût déclarée (`rebuilds`) |
| Le contrôle des valeurs en dur | §3.15 |
| Frontière entre réglage à chaud et réglage de build, et sa mesure | §3.13 |
| Les droits dans un jeu livré | §3.8 : `writer = player` ou `author`, déclaré par réglage ; seuls les réglages « au joueur » s'y changent, par le menu, le fichier du joueur et la ligne de commande (§13, question 4, DEC-108) |

### Décision DEC-105 : le moteur ne suppose jamais la machine

| Ce que la décision demande | Prise en compte |
|----------------------------|-----------------|
| le défaut d'un réglage qui dépend du matériel est une règle, pas un nombre | §3.3 : chaque réglage déclare `machine = none` (un défaut fixe, valable sur toute machine) ou un défaut `derived(…)` (une règle sur les faits) ; la macro refuse un nombre sans `machine = none`, et C-9 liste pour relecture les `machine = none` dont l'origine est une mesure sur la machine de mesure |
| dire ce que la règle donne sur une très petite et une très grosse machine | §3.6 : table de machines synthétiques, évaluée en CI pour tous les réglages (test `resolves_on_synthetic_machines`) ; `setting.machine.check` rend la même table pour un projet |
| suivre le matériel quand il change en marche | §3.6 : un fait qui change (cœurs disponibles, mode d'énergie, état thermique, mémoire permise, pression mémoire ; en P2 l'écran et le GPU) recalcule les défauts `derived` qui le lisent et les conditions de plateforme, et prévient les consommateurs comme pour une écriture |
| ce qui ne se mesure que sur la machine de mesure est conçu pour les autres et le dit | §3.6 : une machine qu'aucun fichier ne reconnaît reçoit les règles ; la reconnaissance par capacité est préférée au nom ; `setting.profile.check` signale un projet qui ne reconnaît les appareils que par leur nom |

### Notions de Trillion3D sur les niveaux de rendu

Les exigences sur les niveaux de rendu qui touchent le registre : EX-4 (sources ordonnées) → §3.4 ; EX-5 (crochet
seulement sur changement de la valeur résolue) → §3.10 ; EX-6 (validation, refus nommés)
→ §3.8 ; EX-7 (schéma généré et table des écritures par niveau) → §3.14 ; EX-19 (tout
pilotable, y compris le choix de niveau) → §9 ; Q-6 (où persister, une source de
préférences du joueur) → §3.4, §3.11 ; Q-10 (événement quand la mesure change) → §3.6 ;
Q-12 (signaler un réglage sans effet) → §3.8 ; EX-21 (nos noms l'emportent, la
correspondance se fait à l'export) → §8 « Export web », la table relevant d'`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`.
EX-20 (prouver un niveau par un banc qui l'épingle) porte sur les niveaux eux-mêmes :
`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` ; ce design lui fournit `setting.export` et `setting.profile.diff`
(§9). Q-1 et Q-11 sont closes (Q-1 par T3D-5 et DEC-071, Q-11 par
DEC-060) : rien à trancher ici. Les autres (EX-1 à EX-3, EX-8 à EX-18, Q-2 à Q-5, Q-7 à
Q-9) portent sur le contenu des niveaux : `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`.

