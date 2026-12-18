# Décisions et questions ouvertes

> Journal des décisions qui précisent ou amendent `docs/regles/00-brief.md`. Une décision du
> mainteneur l'emporte sur le brief ; une décision « de préparation » est un choix par défaut
> que le mainteneur peut renverser.
>
> **Ce fichier est court : une ligne par décision, ce qu'elle décide et où elle s'applique.**
> Le texte intégral (justification, citations, historique, effets détaillés) de chaque décision,
> et celui des décisions remplacées, est dans `docs/regles/14-decisions-texte-complet.md`, qui ne se lit
> qu'au besoin.
> « DEC-xxx : remplacée par DEC-yyy » : seule la décision citée vaut. Les numéros ne changent
> jamais et ne sont pas réutilisés.

## Décisions du mainteneur

Une ligne par décision, rangées par époque, dans l'ordre. Pour une décision connue par son numéro : `grep -n "DEC-123" docs/regles/13-decisions.md`. Une décision neuve s'écrit à la fin de la dernière époque et en entier dans `docs/regles/14-decisions-texte-complet.md`.

### Cadre du projet (2026-11-16)
- **DEC-001** : machine de référence = MacBook Pro M2 Max, Metal prioritaire et mesuré (`regles/08`). Détail : archive.
- **DEC-002** : la préparation livre docs, arborescence, squelette Cargo et CI, sans logique Rust. Détail : archive.
- **DEC-003** : les specs de lecture de l'app de référence sont rédigées dès la préparation ; chaque chantier commence par relire ses specs. Détail : archive.
- **DEC-004** : consignes d'agents en deux formes : briefs Markdown (source de vérité) et configuration Claude Code qui y renvoie. Détail : archive.
- **DEC-006** : remplacée par DEC-084.
- **DEC-046** : remplacée par DEC-084.
- **DEC-043** : vérifications automatiques sur GitHub Actions. Ferme O-6. Détail : archive.
- **DEC-044** : dépôt privé, public plus tard ; rien n'est poussé sans demande explicite (sauf `develop` après chaque lot, DEC-089) ; licence choisie à l'ouverture. Ferme O-11. Détail : archive.
- **DEC-045** : compilateur Rust stable ; P0 mesure le gain de l'expérimental, le mainteneur décide sur ces chiffres. Ferme O-9. Détail : archive.
- **DEC-053** : les jeux créés vivent dans des dépôts séparés ; ce dépôt ne garde que de petits exemples (P7). Ferme O-12. Détail : archive.
- **DEC-058** : le moteur s'appelle Trillion3D Desktop, crates préfixées `t3dd_` ; « Trillion3D » seul = moteur web et son éditeur. Remplace DEC-008. Détail : archive.
- **DEC-059** : documentation de développement en français (provisoire, supprimée à la fin) ; documentation d'utilisation en anglais (`docs/help/`) ; code en anglais. Remplace DEC-007. Détail : archive.

### L'app de référence : une référence, jamais un modèle
- **DEC-017** : l'app de référence est une base d'étude que tout agent peut lire ; on ne fait jamais pareil, on fait toujours mieux, mesure à l'appui. Renverse DEC-011. Détail : archive.
- **DEC-018** : nos noms partout ; aucun nom ni référence de l'app de référence dans le moteur ; contrôle automatique. Détail : archive.
- **DEC-027** : la couche GPU s'appelle « gpu » (crates `t3dd_gpu*`, `gpu.md`) ; « RHI » ne désigne rien dans le moteur. Détail : archive.
- **DEC-035** : le mot « cook » est gardé pour la préparation des assets (terme du métier). Détail : archive.
- **DEC-037** : l'app de référence reste une référence, pas un projet à copier, y compris à travers Trillion3D : ce que celui-ci en tient (noms, valeurs par défaut, architecture lumière indirecte et ombres) ne se reprend pas (`regles/11` T3D-10, T3D-11). Détail : archive.
- **DEC-050** : l'app de référence tourne sur la machine de référence ; un agent prépare les scènes de comparaison en P2, le mainteneur les lance. Ferme O-10. Détail : archive.
- **DEC-056** : licence du source de l'app de référence vérifiée par le mainteneur : démarche compatible. Ferme O-5. Détail : archive.

### Les règles du moteur
- **DEC-005** : règle n°3, tout est pilotable : toute action jouable depuis un terminal, par MCP et par UTCP (`regles/09`, C-8). Détail : archive.
- **DEC-029** : règle n°4, tout est réglable : rien en dur, toute valeur a un défaut et se modifie (`regles/10`, C-9). Détail : archive.
- **DEC-010** : tout en Rust : ni script visuel, ni C++ ; moteur, outils et jeux en Rust. Détail : archive.
- **DEC-042** : Rust propre : aucun `unsafe` hors petites crates-frontière inscrites sur `tools/frontieres-autorisees.txt`. Complétée par DEC-083, amendée par DEC-086. Détail : archive.
- **DEC-026** : deux langages de shader au choix, Slang et Rust, un réglage choisit. Détail : archive.
- **DEC-031** : les shaders du moteur sont écrits une fois en Slang ; Rust ouvert aux shaders des projets. Détail : archive.
- **DEC-052** : le graphe de matière est admis : matériau en graphe de nœuds compilé en shader au cook ; apparence seulement, la logique reste en Rust (P3, éditeur P8). Ferme O-4. Détail : archive.

### Plateformes
- **DEC-047** : remplacée par DEC-148 (5).
- **DEC-048** : Reflex, Anti-Lag 2, DLSS, XeSS, DirectStorage, io_uring restent obligatoires pour leur plateforme : conçus, écrits « spécifié, non mesuré ». Ferme O-2. Détail : archive.
- **DEC-049** : Metal 3 est le plancher ; P2 mesure Metal 4, adopté seulement si le gain est mesurable. Ferme O-7. Détail : archive.

### Périmètre
- **DEC-022** : chantier P6 « animation, audio, interface en jeu » entre P6 et P7 ; le socle d'interface est remonté en P3 (DEC-063). Détail : archive.
- **DEC-023** : audio : lecture, mixage par bus, son 3D, streaming, thread dédié basse latence (le choix de kira est remplacé, DEC-064, DEC-185). Détail : archive.
- **DEC-024** : animation complète et avancée : squelettes, skinning GPU, mélange, machines d'état en données, événements, IK, reciblage, procédural, ragdoll, visages (P6). Détail : archive.
- **DEC-025** : interface en jeu la plus performante et la moins gourmande ; le web ne contraint pas ce choix. Détail : archive.
- **DEC-040** : l'éditeur est bâti sur notre système d'interface `t3dd_ui`, le même que celui des jeux, pas sur egui ; premier éditeur P3, achevé P8. Détail : archive.
- **DEC-039** : l'éditeur ne coûte rien au rendu 3D (`bench/editeur-vue-3d`, P3, remesuré P8). Détail : archive.
- **DEC-051** : remplacée par DEC-139, DEC-170, DEC-182.
- **DEC-020** : deux exports : application native (P7) et web par Trillion3D (P8). Détail : archive.
- **DEC-021** : le build d'un jeu passe par l'outillage Rust, une commande, sans système de build externe (P7). Détail : archive.

### Trillion3D
- **DEC-057** : Trillion3D sert au web et donne des notions ; le natif doit être bien plus puissant et meilleur que l'app de référence dans tous les cas ; on ne bride qu'à l'export. Précise DEC-028. Détail : archive.
- **DEC-028** : les difficultés rencontrées dans Trillion3D (LOD, HLOD, triangles, reflets, lumière indirecte) servent de notions, pas de plafond ; niveaux de rendu comme lui. Détail : archive.
- **DEC-019** : l'interface suit le style de Trillion3D (style, pas noms). Amendée par DEC-081. Détail : archive.
- **DEC-041** : pour le web, la logique de jeu en Rust est compilée en WebAssembly, pas traduite en TypeScript. Détail : archive.
- **DEC-055** : l'ajout nécessaire à Trillion3D (chargeur WebAssembly, liste des appels jeu-moteur) est décrit dès P7 ; le mainteneur le réalise. Ferme O-15. Détail : archive.
- **DEC-038** : la licence de Trillion3D ne bloque rien (le mainteneur en est propriétaire) ; à revoir si diffusion à des tiers. Détail : archive.

### Organisation
- **DEC-009** : chemins et noms de symboles de l'app de référence jamais versionnés (`.ue-ref/`, ignoré par git). Détail : archive.
- **DEC-012** : le socle de commande (registre, terminal, MCP, UTCP) est conçu en P1 (`commandes.md`). Détail : archive.
- **DEC-013** : les crates de P0 sont dispensées de la porte « design validé » ; toutes les autres y sont soumises. Détail : archive.
- **DEC-014** : rapports dans `rapport.md` dans le dossier du chantier (`docs/specs/P#-…/000-presentation-du-chantier/`). Détail : archive.
- **DEC-015** : `docs/regles/16-decoupage-en-crates.md` est provisoire, chaque design peut l'amender. Détail : archive.
- **DEC-016** : wasmtime reste dans la stack comme cible possible pour du code de jeu Rust isolé ; le design P7 tranche. Détail : archive.
- **DEC-030** : l'interface en jeu est à nous : éléments dans l'ECS, dessin par le renderer, rien redessiné sans changement ; `t3dd_ui`. Détail : archive.
- **DEC-032** : l'export web est le chantier P8, après l'éditeur. Détail : archive.
- **DEC-033** : le build d'une application native est conçu en P7 (`application-native.md`, `t3dd_bundle`). Détail : archive.
- **DEC-034** : registre de réglages en P1 (`t3dd_settings`), niveaux de rendu en P3 (`t3dd_render_levels`) ; un niveau est un jeu nommé de valeurs de réglages. Détail : archive.
- **DEC-036** : études de Trillion3D dans le dossier de la spec du sujet, sous `docs/specs/` ; son chemin local dans `.ue-ref/chemins.md`, aucun chemin personnel dans le dépôt. Détail : archive.

### Seconde et troisième revues de préparation
- **DEC-060** : Trillion3D est une cible d'export, pas une source de noms ; la correspondance des actions se fait à l'export (`export-web.md`). Remplace DEC-054. Détail : archive.
- **DEC-061** : licences : MPL-2.0 et CDLA-Permissive-2.0 refusées, liste blanche de `deny.toml` inchangée ; chaque dépendance concernée se traite au cas par cas dans son design. Détail : archive.
- **DEC-062** : un lot, un arbre git, une branche ; l'implémenteur committe sur sa branche, jamais sur `main`, jamais de push ni de fusion. Amendée par DEC-079. Détail : archive.
- **DEC-063** : premier éditeur après P3 (P3) : `t3dd_ui` remonte à P3 avec vue 3D, arbre de scène, inspecteur, annulation ; chaque chantier suivant arrive avec son panneau ; P8 = éditeur complet et mode Play ; section « Dans l'éditeur » dans chaque design dès P3. Détail : archive.
- **DEC-064** : remplacée par DEC-185.
- **DEC-065** : chantier P3 « image complète » : ombres classiques, ciel et atmosphère, nuages et brouillard, post-traitement, transparence. Détail : archive.
- **DEC-066** : le format de scène est conçu en P1 avec l'ECS (`scene.md`) ; le format cuit suit en P4. Détail : archive.
- **DEC-067** : le code livré n'est pas lisible : exécutable natif sans interpréteur, symboles retirés, web en WebAssembly, moteur en dépôt privé. Détail : archive.
- **DEC-068** : lancer de l'app de référence est permis pour comprendre, lecture et exécution seulement : rien n'en sort (`regles/06`). Détail : archive.
- **DEC-069** : l'app de référence est le minimum : toujours plus d'images par seconde que lui, en moyenne comme sur le 1 % le plus lent (plancher « strictement plus » ; cible le double, lue sur la moyenne, publiée sans faire échouer un chantier) pour une image plus belle (C-10, C-11) ; la vitesse ne se compare qu'à qualité égale ou supérieure. O-18. Détail : archive.
- **DEC-070** : toutes les techniques les plus récentes : la liste du brief est un plancher ; chaque design fait l'état de l'art daté, sources citées, mesure à l'appui. Détail : archive.
- **DEC-071** : on ne copie pas, y compris à travers le code de Trillion3D : rien de ce qu'il tient de l'app de référence (nom, valeur, architecture, code) n'entre ; une crate partiellement reprise de l'app de référence ne s'importe pas telle quelle. Détail : archive.
- **DEC-072** : maths communes : une seule crate `t3dd_math`, aucune autre ne dépend d'une bibliothèque de maths. Détail : archive.
- **DEC-073** : une origine non établie est un indice permis (à mesurer) ; ce qui est établi venir de l'app de référence n'est jamais repris. Détail : archive.
- **DEC-074** : C-11 se mesure en P3, P6 et P10 ; en P3 captures côte à côte et C-11 « non mesuré ». Détail : archive.
- **DEC-075** : l'image de référence est le rendu hors temps réel de l'app de référence ; P2 l'essaie, sinon le mainteneur choisit. Détail : archive.
- **DEC-076** : allocateur de test : une bibliothèque éprouvée d'abord, sinon une crate-frontière dédiée inscrite par le mainteneur. Détail : archive.
- **DEC-077** : l'export web lance le compilateur d'assets de Trillion3D comme programme séparé, rien n'en est lié ni copié. Détail : archive.

### Au lancement de P0 et conduite du chantier
- **DEC-078** : chaque livraison de code passe par une relecture complète (`/full-review`) par des agents qui n'en ont rien écrit, lancée par celui qui a lancé l'auteur ; corrections relues ; s'ajoute à la conformité. Détail : archive.
- **DEC-079** : l'agent qui conduit est autonome : il committe sur `develop` règles, plan, état, designs, rapports, fusionne un lot relu (relecture complète, conformité, contrôles) et lance le suivant sans demander ; les portes STOP restent au mainteneur. Amende DEC-062. Détail : archive.
- **DEC-080** : en relecture, les performances sont prioritaires : un défaut de performance se corrige avant de rendre, jamais en note ; gain annoncé mesuré par commande rejouable ou dit non mesuré ; `unsafe` en dernier recours (DEC-086). Détail : archive.
- **DEC-081** : l'interface de l'éditeur est celle de l'éditeur web : mêmes panneaux, disposition, composants, style, libellés (un libellé tiré de l'app de référence se signale à la porte) ; identifiants de code à nous ; seul le menu diffère (DEC-272). Détail : archive.
- **DEC-082** : le lot suivant démarre pendant la relecture du précédent s'il n'en dépend pas ; fusions dans l'ordre ; l'agent qui conduit raccorde les inscriptions communes du workspace. Détail : archive.
- **DEC-083** : `unsafe` seulement si l'on ne peut pas faire autrement : trois écrits (recherche web d'une solution sans, pourquoi chaque piste ne convient pas, ce que l'`unsafe` enveloppe) ; dans une crate-frontière avec `// SAFETY:` et tests. Détail : archive.
- **DEC-084** : modèles des sous-agents nommés à chaque lancement : `opus` code et relectures, `sonnet` recherche, travail mécanique et textes lus par une personne, `haiku` petite tâche sans jugement ; jamais le modèle de la session principale (`fable`), donc jamais de fork. Remplace DEC-046, reprend DEC-006. Détail : archive.
- **DEC-085** : amendée par DEC-089 : `develop` est poussée après chaque lot relu et fusionné. Détail : archive.
- **DEC-086** : l'agent qui conduit inscrit lui-même la crate-frontière, dossier fait, et le rapport le cite ; un gain de vitesse ne justifie un `unsafe` que mesure rejouable à l'appui, en dernier recours. Amende DEC-042 et DEC-080. Détail : archive.
- **DEC-087** (remplacée par DEC-322) : un design « AMENDÉ » pas revalidé bloque le code (`tools/check.sh conformity`, R-29). Détail : archive.
- **DEC-088** : toute question pour le mainteneur se pose par questionnaire avec options ; portes STOP au mainteneur ; « Mesurer avant la porte ». Détail : archive.
- **DEC-089** : `develop` pour le développement, `main` branche de la CI : `develop` poussée après chaque lot ; à la fin de chaque chantier, avant la porte, fusionner `develop` dans `main`, pousser, regarder la CI et corriger ; jamais de push forcé ni de branche de lot poussée. Amende DEC-062, 079, 082, 085. Détail : archive.
- **DEC-090** : mainteneur absent : l'agent ne pose pas de question, cherche dans les specs, à défaut comment font les autres applications 3D, choisit et consigne dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et le rapport ; portes STOP inchangées. Détail : archive.
- **Licence de l'app de référence** : la question ne se pose pas (on ne copie pas, on fait mieux) ; les agents n'y reviennent pas (R-1).

### À la porte de P0 et au lancement de P1 (2026-11-17)
- **DEC-091** : accord sur le rapport de P0 : STOP-P0 franchie, P1 lancé. Détail : archive.
- **DEC-092** : séries de C-1 de P0 non reprises, écart accepté ; C-1 refait en P1. Détail : archive.
- **DEC-093** : exceptions d'instrumentation admises pour les seuls builds instrumentés, jamais dans un build publié ni qui produit un chiffre publié. Détail : archive.
- **DEC-094** : un chiffre d'exécution publié se mesure sur un build sans instrumentation ; aucune crate n'a de script de build sans justification. Détail : archive.
- **DEC-095** : les chemins de sources gardés par l'exécutable `release` se corrigent en P7. Détail : archive.
- **DEC-096** : la sélection du niveau de CPU au lancement se livre en P7. Détail : archive.
- **DEC-097** : compilateur sur le canal stable ; l'expérimental se remesure en P1. Applique DEC-045. Détail : archive.
- **DEC-098** : `tools/check.sh conformity` se traduit en anglais, comportement inchangé. Détail : archive.
- **DEC-099** : un SDK propre à une plateforme s'isole par `cfg` ; toute feature Cargo compile sur les trois systèmes. Détail : archive.
- **DEC-100** : la logique du banc se porte en Rust (`cargo xtask`) en P1 ; scripts bash admis d'ici là. Détail : archive.
- **DEC-101** : chaque fonctionnalité est un module que le projet choisit : non choisi, ni compilé ni chargé dans le jeu livré ; choisi mais éteint, il ne coûte rien ; un nouveau projet part de modules actifs par défaut ; chaque design dit son statut, son coût éteint, son poids. Détail : archive.
- **DEC-102** : une bibliothèque se choisit sur trois critères : capable, rapide (mesuré), réversible (derrière notre interface) ; sans gagnant partout, chacune sert où elle est la meilleure. Détail : archive.
- **DEC-103** : les bancs préparatoires de P1 se mesurent dès qu'ils sont prêts même machine chargée ; un seul banc à la fois, pas de compilation pendant une mesure, dispersion publiée, un écart sous deux fois le plus grand écart interquartile = « dans le bruit ». Détail : archive.
- **DEC-104** : exception unique et passée : les commits locaux non poussés de `develop` ont été nettoyés avant push ; la règle d'historique reste entière. Détail : archive.
- **DEC-105** : le moteur ne suppose jamais la machine : cœurs et dérivés se lisent et suivent les changements en marche ; défaut d'un réglage matériel = règle (`auto`), pas nombre ; chaque design dit son comportement sur très petite et très grosse machine. Détail : archive.
- **DEC-106** : remplacée par DEC-238.


### À la porte des designs de P1 (2026-11-17)
- **DEC-107** : remplacée par DEC-223 sur l'ordre (bancs avant la porte). Détail : archive.
- **DEC-108** : les 41 questions des sept designs de P1 tranchées, conseil de l'architecte suivi sauf DEC-109 à 114 et 116 ; réponses écrites sous chaque question (§13) des designs. Détail : archive.
- **DEC-109** : remplacée par DEC-122.
- **DEC-110** : un projet choisit ses modules dans une fenêtre de l'éditeur (interrupteur par module), chaque clic une commande `project.module.*`. Détail : archive.
- **DEC-111** : aucun temps de compilation promis avant mesure ; objectif « le plus rapide possible » ; C-1 reste le critère du brief. Détail : archive.
- **DEC-112** : un nouveau projet prend la liste de modules conseillée plus la lumière indirecte active par défaut. Détail : archive.
- **DEC-113** : deux sorties de préparation d'un jeu : « test » (module `link` présent mais éteint, explications incluses) et « production » (retirés). Détail : archive.
- **DEC-114** : si notre ECS est plus lent sur une opération chaude, le stockage est pris à une bibliothèque éprouvée derrière nos types ; le seuil de 10 % est tombé (lire avec DEC-130). Détail : archive.
- **DEC-115** : `Arc` admis pour l'infrastructure d'un monde, à trois conditions (un par monde, pris hors image, visible par commande) ; interdit pour les données de jeu. Détail : archive.
- **DEC-116** : le monde d'un nouveau jeu avance 120 fois par seconde (réglable) ; l'export web adapte la cadence à ce que tiennent le moteur web et le navigateur. Détail : archive.
- **DEC-117** : toute feature Cargo compile sur macOS, Linux et Windows sauf celles marquées « propre à une plateforme ». Précise DEC-099. Détail : archive.
- **DEC-118** : la toolchain passe à Rust 1.100. Détail : archive.
- **DEC-119** : l'outil de conformité est le seul code qui nomme l'app de référence ; l'historique en ligne n'est pas réécrit ; autres choix du 2026-11-17 gardés. Détail : archive.
- **DEC-120** : dans OpenCode, les sous-agents de code et relecture tournent sur Opus 5.5 même si la session aussi ; jamais de fork. Précise DEC-084. Détail : archive.
- **DEC-121** : hors Claude Code, la relecture complète est lancée par le mainteneur dans Claude Code ; aucune relecture « à la main ». Précise DEC-078. Détail : archive.
- **DEC-122** : maths du cœur : la forme la plus rapide mesurée calcul par calcul (glam, `wide`), la bibliothèque de Trillion3D n'est pas versée (méthodes gagnantes réécrites si hors du bruit) ; l'égalité au bit près avec le web se traite à l'export. Remplace DEC-109. Détail : archive.
- **DEC-123** : `wide` pris partout où il gagne hors du bruit ; nos types cachent la forme par paquets. Précise DEC-122. Détail : archive.
- **DEC-124** : résultat de `prep-scene-formats` publié sous le commit de départ malgré un changement de commit pendant la mesure ; l'agent qui conduit ne committe rien pendant une mesure. Détail : archive.
- **DEC-125** : réexaminée par DEC-219 (`scene.md` repasse devant le mainteneur) ; ses réponses Q8 à Q11 restent. Détail : archive.
- **DEC-126** : le poids de `toml_edit` se compte par rapport à `serde_json` seul (règle 2 de `prep-reglages-formats`). Détail : archive.
- **DEC-127** : le fichier de réglages du joueur d'un jeu livré est en JSON, lu par un petit lecteur du moteur ; les fichiers de l'auteur restent en TOML. Détail : archive.
- **DEC-128** : ECS : second tour de `prep-ecs`, stockage pris à `hecs` si l'écart reste trop grand ; seuils de 10 % et 25 % tombés (lire avec DEC-130). Détail : archive.
- **DEC-129** : cœur : mimalloc 3 gardé et remesuré, retour de la mémoire par voies sûres d'abord, pool « à plat » gardé et corrigé. Détail : archive.
- **DEC-130** : tout gain lisible compte : plus de seuil de 10 % entre deux options mesurées ; l'option plus rapide au-delà du bruit est prise, sinon l'en-place reste ; si chacune gagne ailleurs, on combine ; budgets absolus inchangés. Détail : archive.
- **DEC-131** : rien ne traîne sur la machine : code mort retiré à chaque livraison, résultats de banc périmés, sorties brutes, journaux et fichiers d'essai effacés, un lot fusionné perd son arbre, son `target/` et sa branche locale. Détail : archive.
- **DEC-132** : une IA crée puis joue pour tester : toute action en jeu est une commande (PIL-13), en mode Play et dans un jeu livré en sortie « test » ; « production » n'embarque rien de cela. Détail : archive.
- **DEC-133** : ragdoll actif à nous, en Rust sûr sur Jolt (modes animé, actif, inerte, muscles, réflexes réglables), au moins tout ce que fait Trillion3D en mieux (`animation.md`, P6). Détail : archive.
- **DEC-134** : physique : banc Jolt contre PhysX 5 et Rapier en P5, Jolt gardé sauf si un autre gagne au-delà du bruit ; le ragdoll actif prend les valeurs de Trillion3D au moment de P6. Détail : archive.
- **DEC-135** : l'éditeur télécharge et exécute des modèles d'IA en local (P8, après P8, outil de l'éditeur seulement, jamais dans un jeu livré) : aucun poids livré, catalogue montrant licence et provenance, formats sans code exécutable (GGUF, safetensors, jamais pickle), jamais de téléchargement sans geste, processus séparé sans réseau, algorithme d'abord pour squelette et poids de peau. Détail : archive.
- **DEC-136** : tout est multijoueur par défaut : le solo est une partie en réseau à réseau éteint avec un monde qui fait foi ; la logique de jeu est la même en solo, serveur et client ; client prédictif avec retour en arrière ; un jeu solo retire les modules serveur et réseau sans les payer. Détail : archive.
- **DEC-137** : infrastructure de serveurs à l'échelle de millions de joueurs (P9 après P9) : serveur de simulation dans Desktop (même code que le solo), services en ligne dans un projet à part, Trillion3D Server ; module serveur générant une base modifiable ; services remplaçables par interfaces. Détail : archive.
- **DEC-138** : rendu ultra réaliste : lumière indirecte dynamique sans rayons dès P3, niveau rayons en P10 ; niveaux de détail classiques et simplificateur à nous ; moteur de ciel plus puissant que celui du web ; étude de l'état de l'art avant P2. Détail : archive.
- **DEC-139** : P6 « Terrain et végétation » après P6, particules comme design de P6. Remplace DEC-051 pour ces sujets. Détail : archive.
- **DEC-140** : sixième rôle `recherche` (sonnet, `/recherche`) : études datées et sourcées dans `docs/specs/P#-…/NNN-<sujet>/NNN-etude-<sujet>.md`, ni design ni spec ni code ; une étude précède désormais la lecture des specs de chaque chantier. Détail : archive.
- **DEC-141** : la machine de référence est un plancher, jamais un plafond : chaque design dit comment son système monte avec la machine ; limite en dur = défaut. Détail : archive.
- **DEC-142** : aucune fonction n'est absente parce que la machine ne la porte pas : tous les chemins sont écrits, choisis au démarrage d'après les capacités lues, bloqués visiblement là où le matériel manque, « conçus sans être mesurés ». Détail : archive.
- **DEC-143** : fusion des scènes champ par champ (`scene.merge`) dès P1, branchée dans git. Détail : archive.
- **DEC-144** : la console de commandes est un module `console` : présente en sortie de test, absente par défaut du jeu livré. Détail : archive.
- **DEC-145** : `project.create` prépare le travail en équipe d'office (fichiers ignorés, fichiers lourds en Git LFS verrouillables, pilote de fusion des scènes). Détail : archive.
- **DEC-146** : rendu : brevets lus avant ReSTIR et voisines ; carte de la Voie lactée à nous ; simplificateur et paquets de triangles à nous (meshoptimizer en étalon) ; débruiteur MetalFX en option jamais seul chemin. Détail : archive.
- **DEC-147** : un nouveau projet prend le module réseau `net` par défaut, pas `server`. Détail : archive.


### Règle d'or et revue de recherche (2026-11-18)
- **DEC-148** : la machine du mainteneur n'est pas une référence : toutes plateformes et tous matériels à égalité ; aucun trait de machine supposé, tout se lit au démarrage ; « machine de référence » = « machine de mesure du moment » ; les trois backends (Metal, Vulkan, D3D12) s'implémentent en P2. Généralise DEC-141, 142. Détail : archive.
- **DEC-149** : la famille ReSTIR est écartée (brevets) ; on fait mieux par arbre de lumières, caches monde, sondes à nous, passes à l'écran. Précise DEC-146 (1). Détail : archive.
- **DEC-150** : tour complet de recherche sur tout le plan (chaque spec et module a son étude, 120 images par seconde sans céder sur l'image) ; une étude est « verrouillée » quand ses recommandations sont dans `regles/03` et ses questions tranchées. Applique DEC-140. Détail : archive.
- **DEC-151** : le monde de P1 gagne liens entre entités, opérations en masse, regroupement par clé et passage d'entités d'un monde à l'autre. Détail : archive.
- **DEC-152** : tout texte venu d'un document est marqué « non fiable » dans les résultats de commandes ; un agent ne se sert d'un outil nouveau qu'avec l'accord de l'utilisateur. Détail : archive.
- **DEC-153** : sur téléphone et tablette le jeu livré prend l'allocateur du système ; mimalloc ailleurs. Détail : archive.
- **DEC-154** : les autres questions des quatre études de P1 prennent l'option recommandée (mimalloc 3.x, `deterministic` testé ARM/x86-64, cadence 120, `rmcp` derrière un trait à nous…). Détail : archive.
- **DEC-155** : la génération d'images ne compte jamais pour C-10 : les 120 images par seconde se comptent en images rendues. Détail : archive.
- **DEC-156** : les outils fermés des fabricants (Reflex, Anti-Lag 2, XeLL) passent par le pilote, jamais liés au moteur. Détail : archive.
- **DEC-157** : la latence se mesure par les marqueurs du moteur seuls, pas de capteur d'écran ; C-7 = latence mesurée par le moteur. Détail : archive.
- **DEC-158** : autres questions GPU et affichage : option recommandée (plancher D3D12 SM 6.6, Vulkan 1.3, Metal 4 voie principale avec chemin Metal 3, FIFO piloté à l'heure par défaut, aucun plafond d'écran en dur). Amende T-LAT-1. Détail : archive.
- **DEC-159** : chantier P3 « personnages » (peau, cheveux, yeux, tissu) entre P3 et P4. Détail : archive.
- **DEC-160** : toutes les lumières portent une ombre, à coût plafonné (atlas à cache puis rayon stochastique sous budget réglable, ombre de contact en repli). Détail : archive.
- **DEC-161** : un conseil en brevets relit les techniques d'ombre avant le design de P10. Détail : archive.
- **DEC-162** : autres questions matières-éclairage et ombres : option recommandée (OpenPBR en import, modèle interne à nous, cheveux en brins, FLIP en Rust…). Détail : archive.
- **DEC-163** : image dans le temps : option recommandée sauf matériel d'entraînement (DEC-165) ; agrandissement analytique en P3, réseau à nous en P3 ; DLSS, FSR, MetalFX, XeSS en modules éteints. Détail : archive.
- **DEC-164** : une seule étude de recherche à la fois (200 recherches web par session, ≈ 100 rechargées par heure). Détail : archive.
- **DEC-165** : le réseau d'agrandissement s'entraîne sur un GPU loué le moment venu, sur des scènes à nous ou à licence libre vérifiée. Détail : archive.
- **DEC-166** : la peau suit une méthode à nous hors des brevets Disney US 9,659,404 et NVIDIA US 8,064,726, module éteint jusqu'à l'avis d'un conseil. Détail : archive.
- **DEC-167** : autres questions assets-streaming et brevets du rendu : option recommandée (codec neuronal réservé, zstd/LZ4/GDeflate sans Oodle, texture virtuelle à deux chemins dès P4, `symphonia` exclu car MPL-2.0). Détail : archive.
- **DEC-168** : en P1 une paire locale = un serveur et un client ; deux ordinateurs doivent pouvoir jouer ensemble sans serveur externe (`host`/`join`, P9). Détail : archive.
- **DEC-169** : en P1 un niveau se charge dans une paire en pause ; chargement daté en P9. Détail : archive.
- **DEC-170** : chantier P6 « PNJ, navigation et foules » après P6, avant P7. Remplace DEC-051 pour navigation et IA ; tranche O-3. Détail : archive.
- **DEC-171** : pas de cible fixe de PNJ : budget de temps d'IA par pas réglable (≈ 1 ms, banc `foule-120`), niveaux d'IA plus simples au-delà. Détail : archive.
- **DEC-172** : autres questions PNJ : option recommandée (PNJ à modèle de langage en module éteint, conseil sur brevets avant P6, déterminisme « même binaire, même machine »). Détail : archive.
- **DEC-173** : un répartiteur CPU/GPU mesure la charge, déplace le travail à deux versions et donne au GPU des travaux de fond sans dépasser le budget d'image (place en P1, code en P2) ; jamais de relecture GPU dans la même image. Détail : archive.
- **DEC-174** : la physique de jeu tourne sur le processeur ; la physique d'effets va sur le GPU sans retour, avec repli visible. Détail : archive.
- **DEC-175** : le moteur physique se choisit par un banc avant P5 (Rapier, Box3D, Jolt, PhysX), Rust sûr d'abord ; écrire le nôtre reste ouvert. Détail : archive.
- **DEC-176** : autres questions physique : option recommandée (pas à 120 Hz, déterminisme même binaire par défaut, contrôleur de personnage à nous, véhicules en module éteint). Détail : archive.
- **DEC-177** : le moteur ne sert pas qu'au jeu (cinéma, vidéo, architecture, industrie, production virtuelle, VR/AR) ; chaque usage est un module ; une étude précède les chantiers. Détail : archive.
- **DEC-178** : données de mouvement seulement de bases à licence libre permettant l'usage commercial (100STYLE admise ; LAFAN1, AMASS écartées). Détail : archive.
- **DEC-179** : format de clips d'animation compressés écrit par nous ; ACL en étalon de banc, jamais en dépendance. Détail : archive.
- **DEC-180** : autres questions animation : option recommandée (motion matching en module, classes d'état A autorité / B cosmétique dès P1, visages par visèmes cuits). Détail : archive.
- **DEC-181** : le temps du cinéma et de la vidéo est posé dès P1 (cadence rationnelle, code temporel, horloge image par image, horloge extérieure, commandes longues et annulables). Détail : archive.
- **DEC-182** : chantiers P6 « séquenceur et film », P9 « production virtuelle », P11 « configurateurs, jumeaux numériques, revue » ; CAO/BIM en P4. Tranche O-3 pour le séquenceur. Détail : archive.
- **DEC-183** : la licence TOSL 1.0 d'OpenUSD est admise (amende la liste blanche de DEC-061 pour elle seule). Détail : archive.
- **DEC-184** : autres questions hors jeu : kits fermés de la vidéo pro chargés à l'exécution et éteints, protocoles ouverts en Rust sûr, aucun codec propriétaire. Détail : archive.
- **DEC-185** : le mélangeur audio est écrit par nous sur `cpal` sans `realtime` ; idées de kira et Firewheel, pas leur code (MPL-2.0). Remplace DEC-064 ; ferme O-17. Détail : archive.
- **DEC-186** : outils de conception sonore à nous dans l'éditeur ; aucun pont vers Wwise ou FMOD. Détail : archive.
- **DEC-187** : autres questions audio : option recommandée (audio spatial par API système, pas de HRTF personnalisée en v1, décodeurs en Rust sûr, jamais `symphonia`). Détail : archive.
- **DEC-188** : un conflit de fusion se garde dans le fichier, table `[[merge_conflict]]`, fichier valide ; `project.validate` refuse un conflit gardé. Détail : archive.
- **DEC-189** : autres choix de l'architecte : modules PNJ en anglais, `tomllib` en outil de contrôle du TOML, AF_UNIX sous Windows mesuré contre TCP. Détail : archive.
- **DEC-190** : le moteur fournit le système des PNJ, le jeu écrit leurs comportements (quelques comportements de base en module éteint et en exemples) ; aucun script visuel. Détail : archive.
- **DEC-191** : texte de l'interface à deux chemins : atlas calé sur les pixels pour le courant, courbes exactes sur GPU (méthode Slug) pour grandes tailles, monde 3D et VR. Détail : archive.
- **DEC-192** : autres questions interface : option recommandée (arbre dans l'ECS, Taffy, Parley, AccessKit, Fluent/ICU4X, Slint et Blitz écartés). Détail : archive.
- **DEC-193** : deux types d'heure murale : `WallTime` (se caler sur une horloge extérieure) et `UtcTime` (journal d'audit). Détail : archive.
- **DEC-194** : `memory.prefault` allumé par défaut jusqu'au banc B2. Détail : archive.
- **DEC-195** : une cellule de monde se partage en autorité (dans le monde simulé, rejouée comme commande datée) et présentation (hors de la photo du monde). Détail : archive.
- **DEC-196** : génération des mondes déterministe en deux étages : lourd au cook, léger sur GPU ; même graine, mêmes résultats sur toutes les architectures. Détail : archive.
- **DEC-197** : brevet de l'océan en couches de fréquence lu avant P6 (repli Gerstner) ; le brevet de « visibilité par région de vue » n'est jamais conçu. Détail : archive.
- **DEC-198** : monde réel : lecteur 3D Tiles 1.1 à nous (`geo`, P11), tuiles Google en ligne seulement ; serveurs par zones conçus en P9 ; origine flottante en option ; IA générative du monde en outil P8. Détail : archive.
- **DEC-199** : brevets des effets visuels lus par le conseil avant P3 ; d'ici là la conception les évite. Détail : archive.
- **DEC-200** : fumée et feu en grille 3D creuse dès P6 avec version processeur à grille réduite. Détail : archive.
- **DEC-201** : rendu image par image des effets : identique au bit près sur une même machine, tolérance bornée entre GPU. Détail : archive.
- **DEC-202** : autres choix des effets : particules éclairées par la grille de lumières, décalques en UV, fluides MLS-MPM éteints, quatre niveaux de détail d'effets. Détail : archive.
- **DEC-203** : itération du code de jeu en trois couches : données rechargées partout, code Rust rechargé sur le poste de développement (`subsecond`), mods en WebAssembly seulement ; jeu livré statique. Détail : archive.
- **DEC-204** : une panique dans un système du jeu livré est attrapée : le système est suspendu et signalé, le jeu continue ; accepté si le surcoût reste dans le bruit au banc, sinon le choix revient au mainteneur avec la mesure. Détail : archive.
- **DEC-205** : P7 : design `mecaniques-de-jeu.md` ; entrées, caméra de base, sauvegarde actives par défaut ; inventaire, dialogues, quêtes, capacités éteints. Détail : archive.
- **DEC-206** : autres choix du code de jeu : caméra par ressort amorti, accessibilité XAG 107, dialogues sans langage embarqué. Détail : archive.
- **DEC-207** : « Jouer » dans l'éditeur lance un processus enfant depuis un instantané de la scène ; seul chemin ; l'éditeur complet n'entre jamais dans un jeu livré. Détail : archive.
- **DEC-208** : édition en direct à plusieurs : un hôte ordonne, dernier arrivé gagne champ par champ, aucun verrou de région. Détail : archive.
- **DEC-209** : extensions de l'éditeur sur deux étages : Rust de confiance et WebAssembly isolé, interface versionnée. Détail : archive.
- **DEC-210** : autres choix de l'éditeur : conseil sur brevets élargi, manipulateurs à nous, assistant d'IA en lecture seule par défaut, pas d'éditeur dans le navigateur. Détail : archive.
- **DEC-211** : l'export web livre deux binaires (fils et SIMD si page isolée, un seul fil sinon) ; le moteur tourne avec zéro fil. Détail : archive.
- **DEC-212** : la variante web à fils peut employer un Rust de nuit épinglé, isolé dans l'outil d'export ; le reste reste en stable. Détail : archive.
- **DEC-213** : navigateurs garantis : Chrome, Edge, Safari 26, Firefox (Windows, macOS) ; ailleurs le jeu dit que le navigateur bloque. Détail : archive.
- **DEC-214** : autres choix de l'export web : textures Basis par défaut, `wasm-pack` remplacé, conseil sur brevets avant P4 et P8. Détail : archive.
- **DEC-215** : deux chemins d'export web : l'export par Trillion3D (principal) et, plus tard, notre moteur dans le navigateur avec WebGPU (P8). Détail : archive.
- **DEC-216** : lecture seule par défaut pour tout agent d'IA connecté par MCP (`mcp.grants = observe`), chaque modification confirmée. Détail : archive.
- **DEC-217** : `CellKey` en 64 bits par défaut (6/20/18/20), option `cell-key-128`. Détail : archive.
- **DEC-218** : le domaine `world` reste au socle ; le module des grands mondes n'en reçoit que les sous-domaines cédés. Détail : archive.


### Le 2026-11-19 au 2026-11-30 : P1, premiers lots
- **DEC-219** : `scene.md` repasse devant le mainteneur (seulement `SOUMIS`) ; pas de code de `scene.md` avant son `Statut : VALIDÉ`. Détail : archive.
- **DEC-220** : le dossier de build de 456 Mo entré dans l'historique poussé y reste (pas de réécriture d'historique). Détail : archive.
- **DEC-221** : écriture des flottants de la scène : `ryu` pour les `f32` de scène, `zmij` ailleurs. Précise DEC-125. Détail : archive.
- **DEC-222** : mise d'accord de `AGENTS.md` et `.claude/commands` avec les décisions prises. Détail : archive.
- **DEC-223** : les designs de P1 sont validés sans attendre leurs mesures préparatoires ; un point dépendant d'une mesure porte « à trancher par la mesure » avec son défaut. Remplace DEC-107. Détail : archive.
- **DEC-224** : huit questions de P1 tranchées selon le conseil (marque des modules `all`/`test`/`development`, contrôle des valeurs en dur bloquant, conformité en Rust, section « Licences » retirée…). Détail : archive.
- **DEC-225** : les huit designs de P1 sont validés ; l'agent qui conduit écrit les lignes de validation à la demande du mainteneur et lance lui-même les commandes. Détail : archive.
- **DEC-226** : chaque lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` et régénère la carte des crates dans le même commit. Détail : archive.
- **DEC-227** : amendements des premiers lots validés (erreurs et journal du socle sans `unsafe`, `libm` sous `deterministic`, repère main droite y haut, profondeur inversée). Détail : archive.
- **DEC-228** : l'horloge combine `std::time::Instant` (instants comparés entre fils) et `quanta` (durées sur un même fil). Détail : archive.
- **DEC-229** : `workspace.md` amendement 3 et `core.md` amendement 4 validés (profilage complet, appels refusés pour le web, sortes `StableId` et `Float32`, `EncodeArg`). Détail : archive.
- **DEC-230** : `core.md` amendement 5 validé : `EncodeArg::slots`. Détail : archive.
- **DEC-231** : `workspace.md` amendement 4 validé : le contrôle des fuites de features couvre les déclarations de dépendances. Détail : archive.
- **DEC-232** : `workspace.md` amendement 5 validé : le design écrit ce que fait l'outillage fusionné. Détail : archive.
- **DEC-233** : les amendements qui corrigent un défaut ou accélèrent le moteur ne se demandent plus : l'agent qui conduit les écrit, les marque « validé par DEC-233 », les consigne au rapport et fait coder, après conformité ; restent au mainteneur les portes STOP et ce qui change ce que le moteur promet ; aucune promesse d'un design validé ne se retire ainsi (DEC-264). La liste des amendements ainsi validés est dans l'archive. Détail : archive.
- **DEC-234** : un manifeste grandit avec le code qui s'en sert : un lot n'écrit que les dépendances que son code emploie. Détail : archive.
- **DEC-235** : les lots de bancs du code final de P1 passent après les lots du moteur ; seuls `ecs-L9` et `frame-L8` précèdent la porte. Détail : archive.
- **DEC-236** : toutes les valeurs en dur trouvées par le contrôle de `core-LT5` sont levées avant sa fusion (comportement = réglage déclaré, constante = sorte et raison). Détail : archive.
- **DEC-237** : la façade est coupée : `core-L7a` (registre et son application) juste après les lots de levée, `core-L7b` garde le reste. Détail : archive.
- **DEC-238** : jamais plus de huit sous-agents en même temps (implémenteurs, relecteurs, conformité, mesures, agent interne de `code-review` compté avec son relecteur) ; l'agent qui conduit efface les dossiers de compilation finis (DEC-131). Remplace DEC-106. Détail : archive. Nombre d'agents remplacé par DEC-310.
- **DEC-239** : remplacée par DEC-258.
- **DEC-240** : les designs de P2 s'écrivent pendant la fin de P1 sur une neuvième place (agents qui ne compilent rien, un à la fois, jamais pour P1) ; aucun code de P2 avant `Statut : VALIDÉ`. Détail : archive.
- **DEC-241** : `gpu.md` validé avec ses réponses (`tracel-ash`, rouvrir la carte après perte, Apple7 au moins, macOS 15 / iOS 18, `offload` actif par défaut, seuils de C-5, contrôle des accès déclarés gardé en production). Détail : archive.
- **DEC-242** : le code des crates-frontière de `gpu.md` part avant la porte de P1 sur deux places de plus (un auteur ou une relecture, qui compte pour deux) ; Metal d'abord ; jamais pour P1. Détail : archive.
- **DEC-243** : après trois tours, la relecture complète s'allège : seul un défaut qui donne un résultat faux, un plantage ou un coût pendant le jeu relance un tour complet ; un défaut faible est corrigé et relu par l'agent qui conduit ; un défaut de performance se corrige toujours. Détail : archive.
- **DEC-244** : `event.subscribe` et `event.unsubscribe` passent en classe `observe` (un agent MCP s'abonne pour sa lecture, abonnements bornés). Détail : archive.
- **DEC-245** : `gpu.md` amendement 1 (sous DEC-233) : une cinquième précondition non tenue (P168) et dix-sept non vérifiées, table d'objets natifs sans `unsafe` sur `arc-swap`. Détail : archive.
- **DEC-246** : `gpu.md` amendement 2 : plancher des systèmes d'Apple inchangé (DEC-241), questions 10 à 12 au mainteneur, arrêt retenu au plus `gpu.device.close_wait_ms`, preuve « zéro allocation » de la frontière Metal par l'étape `bridge-alloc`. Détail : archive.
- **DEC-247** : `gpu.md` amendement 3 : lien d'affichage réglé sans prêter la surface, un `unsafe` minimal de plus après recherche écrite (classe de délégué). Détail : archive.
- **DEC-248** : `gpu.md` amendement 4 : le lien d'affichage réveille le fil qui présente ; aucune présentation à heure donnée tant qu'un lien sert la surface. Détail : archive.
- **DEC-249** : `gpu.md` amendement 5 : ordre des travaux de la carte sous Metal, une vingtaine d'`unsafe` retirés par des liaisons sûres, quatre dépendances directes de plus pour la couche Metal. Détail : archive.
- **DEC-250** : `gpu.md` amendement 6 : sous Metal 3 les lots de commandes tiennent eux-mêmes ce qu'ils nomment (sans `unsafe`, coût non mesuré). Détail : archive.
- **DEC-251** : `presentation.md` validé avec ses réponses (winit gardé, outils de faible latence des fabricants par défaut, seuil de C-7 : médiane ≤ 1,5 période, p99 ≤ 2,5, `libudev` admise comme bibliothèque du système, crates-frontière après la porte de P1 sauf lots de DEC-258). Détail : archive.
- **DEC-252** : tvOS 18 et visionOS 2 entrent au plancher des systèmes d'Apple ; limite de la vue macOS et délai d'image d'une grande ressource sous Metal acceptés. Détail : archive.
- **DEC-253** : P168 de `gpu.md` : mesurer puis décider ; motifs de la réflexion préparés à la compilation dans P1. Détail : archive.
- **DEC-254** : bibliothèques standard tvOS et visionOS téléchargées, chemin compilé à chaque lot Metal, non exécuté ; le contrôle des valeurs en dur lit les bancs neufs seulement. Détail : archive.
- **DEC-255** : Apple TV et casque d'Apple : attendre la version stable de winit qui les porte ; module des fenêtres bloqué par son nom d'ici là ; écran immersif du casque : étude d'abord. Détail : archive.
- **DEC-256** : le desktop d'abord ; plus aucun agent, étude, design, lot ni question sur Apple TV ou le casque d'Apple tant qu'aucune interface n'existe pour les essayer ; la règle d'or DEC-148 reste. Détail : archive.
- **DEC-257** : quatre choix de `gpu.md` amendement 8 (l'image la plus récente du lien gagne, vue de tampon seulement sur un tampon résident, réglages `gpu.readback.max_rings` et `gpu.bind.neutral_buffer_bytes`). Détail : archive.
- **DEC-258** : la fenêtre d'abord : les lots du chemin de la première fenêtre (liste dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`) passent avant tout autre pour places, relecteurs et contrôle complet, et partent avant la porte de P1 ; le reste de P1 continue derrière. Remplace DEC-239. Détail : archive.
- **DEC-259** : aperçu d'interface provisoire (`examples/p2-apercu`, branche jamais fusionnée ni poussée, retiré quand `exemple-L1` fusionne) ; ce n'est pas un début de code de P3. Détail : archive.
- **DEC-260** : les specs se respectent, aperçu compris : toute consigne d'un agent qui code nomme la spec, l'étude et le design de son sujet, son compte rendu dit section par section ce qui est suivi ; l'agent qui conduit compare lui-même le résultat à la spec et essaie chaque commande avant de montrer ou fusionner. Détail : archive.
- **DEC-261** : chaque écart du contrôle des specs est suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` jusqu'à sa fermeture ; son partage des places est remplacé par DEC-266. Détail : archive.
- **DEC-262** : téléchargement autorisé de la pile de texte de DEC-192 pour l'aperçu ; ne vaut pas pour d'autres crates. Détail : archive.
- **DEC-263** : remplacée par DEC-268.
- **DEC-264** : « changer le parent d'un objet dans une instance » rétabli ; règle : un amendement d'agent ne retire jamais une promesse d'un design validé, un retrait se demande au mainteneur. Détail : archive.
- **DEC-265** : l'interface s'écrit en composants sans doublon : chaque sorte de champ, bouton, liste, ligne n'a qu'une écriture ; un composant qui manque se demande ; un essai garde la règle. Détail : archive.
- **DEC-266** : on sèche ce qui est commencé : on finit l'en-cours, un agent place toute l'interface (fenêtre de configuration et tous les onglets, même vides ou de données d'exemple), un ou deux corrigent tous les retours, chaque code passe sa relecture complète ; aucun lot ni design neuf avant. Détail : archive.
- **DEC-267** : l'agent des composants écrit tous les composants de l'interface après un inventaire écrit ; deux agents d'interface (placement, composants). Précise DEC-266. Détail : archive.
- **DEC-268** : GameInput dès P2 pour les manettes sous Windows (XInput et gilrs en repli) ; si licence ou téléchargement bloque, la question revient au mainteneur. Remplace DEC-263 et la réponse « pas de GameInput » de DEC-251. Détail : archive.
- **DEC-269** : le design de l'interface (`interface-de-jeu.md`) s'écrit avant les sept grands composants, exception à DEC-266 pour ce seul sujet. Détail : archive.
- **DEC-270** : une action qui ne peut pas s'annuler est permise, avec avertissement et accord ; celle qui fait perdre le travail d'une personne attend son accord, qu'une IA ne peut pas donner à sa place. Exception à PIL-9. Détail : archive.
- **DEC-271** : recompilation des modules dépendants : bonnes pratiques de Rust (DEC-203), écart à la spec (EX-6) mesuré et publié, rien de réorganisé. Détail : archive.
- **DEC-272** : le menu de l'application est le menu natif du système sur chaque système, jamais dessiné dans l'en-tête. Remplace la lecture de DEC-081 sur Windows et Linux. Détail : archive.
- **DEC-273** : les deux fichiers de GameInput de Microsoft sont livrés avec chaque jeu Windows (exception à DEC-061 pour eux), retirables par réglage ; le repli XInput/gilrs reste le cas général d'ici P8. Détail : archive.
- **DEC-274** : l'accord pour une action qui fait perdre le travail de quelqu'un ne se donne jamais à l'avance : toujours sur le moment, par une personne. Complète DEC-270. Détail : archive.
- **DEC-275** : l'éditeur est une application native, pas une page web : ce que le système sait faire vient du système (fenêtres, menu, clic droit, notifications, boîtes de fichiers, alertes) ; ce qui s'ouvre par-dessus le contenu est une fenêtre du système à notre contenu, jamais un flottant dessiné ; chaque fenêtre est sans barre de titre native, en-tête dessiné par nous avec les boutons du système ; apparence = éditeur web, comportement = application de bureau comme l'app de référence ; vérifier avant de montrer. Détail : archive.
- **DEC-276** : réponses sur les deux designs de l'interface : éditeur dessiné par le processeur d'ici la carte graphique ; bulles d'aide du système sur macOS et Windows ; barres de défilement à nous suivant le réglage de l'ordinateur ; bibliothèques lot par lot redemandées avant chaque téléchargement ; sept sujets lus dans l'app de référence avant validation. Détail : archive.
- **DEC-277** : en cas de doute sur un comportement, chercher comment fait l'app de référence et prendre la même logique (ce que voit la personne, jamais le code, les noms ni la structure), au moins aussi bien ; une règle écrite par le mainteneur passe avant ; on consigne le choix dans le design et `docs/specs/A-FAIRE-DANS-L-ORDRE.md` ; ne se pose au mainteneur que ce qui est à lui (téléchargement, promesse d'un design validé, priorité, coût). Détail : archive.
- **DEC-278** : l'arrêt du moteur demandé depuis un de ses travaux n'attend pas la fin des autres (exception à deux phrases de `ordonnanceur.md`, comme l'app de référence). Détail : archive.
- **DEC-279** : les touches et boutons vont à qui a la main, comme l'app de référence : livrés un par un, aucun perdu ni mal dirigé, au prix d'une image de plus possible (exception acceptée à EX-11). Détail : archive.
- **DEC-280** : le pont vers Metal reçoit une couche d'affichage non opaque (fenêtre à fond transparent), éteinte par défaut ; lot `metal-pont-opacite`. Détail : archive.
- **DEC-281** : le pont vers Metal place les trois boutons du système sur la ligne de l'en-tête (lot `metal-pont-boutons`). Détail : archive.
- **DEC-282** : placer les boutons du système : une copie d'une liste de vues si en place, deux s'ils bougent. Détail : archive.
- **DEC-283** : l'accueil de l'éditeur montre la bibliothèque des modèles comme le web plus les documents récents (le web est prévenu). Détail : archive.


### Décembre 2026
- **DEC-284** : le sol de la vue 3D s'efface au loin (deux échelles, lignes fines effacées en douceur, comme la logique de l'app de référence) ; écart voulu au web. Détail : archive.
- **DEC-285** : moteur optimisé dès le départ sans dette technique, vérifié par des mires (mouvement, lumière directe et indirecte, fantômes, reflets, ombres, LOD, HLOD) ; trois agents (éditeur, optimisation du moteur existant, avancée du moteur) ; toute cadence de l'éditeur se mesure en plein écran. Détail : archive. Nombre d'agents remplacé par DEC-310.
- **DEC-286** : touches comme l'app de référence (après un clic de barre d'outils la vue perd ses lettres d'outil, Retour arrière supprime la sélection) ; trois agents par session. Détail : archive. Nombre d'agents remplacé par DEC-310.
- **DEC-287** : bulle d'aide à 1 000 ms (réglage) ; le compteur de la barre d'état bascule au clic. Détail : archive.
- **DEC-288** : `editeur.md` §16 = bloc « Validation » que seul le mainteneur remplit ; réglage `gpu.objects.table_chunk_slots` retiré quand plus rien ne le lit ; essai de la table plate. Détail : archive.
- **DEC-289** : `editeur.md` validé, lot E1 part ; après la première fenêtre, le moteur finit P1 puis P2 avant tout chantier neuf. Détail : archive.
- **DEC-290** : les specs se finissent : une place de plus pour un agent `sonnet` d'écriture de specs (quatre au plus), dans l'ordre des chantiers P3 à P11. Détail : archive.
- **DEC-291** : six choix éditeur et interface : sélection hors historique d'annulation, caméra des vues dans les réglages de l'utilisateur, scène neuve sur une vue en perspective, copies décalées d'un petit écart, migration d'une disposition ancienne, molette continue. Détail : archive.
- **DEC-292** : neuf choix interface et éditeur : focus clavier visible et survol de liste, écrans d'interface du monde redessinés à chaque image, monde de l'éditeur continu pendant un geste, suppression qui libère les enfants, signets de caméra dans la scène, restauration après plantage par défaut… Détail : archive.
- **DEC-293** : quatre choix rendu : chaque dessin a un repli toujours prêt, constantes de spécialisation d'abord sous Vulkan/D3D12 mesurées, variante G-buffer pour GPU à tuiles, éclairage groupé par grille en option. Détail : archive.
- **DEC-294** : sept choix image complète : budget de temps de carte et réserve mémoire pour les ombres (repli ordonné, jamais une ombre qui disparaît sans être dite), méthode d'ombre par lumière et distance, ciel immobile sans coût, exposition automatique sur la carte, HDR lu sur l'écran, précalcul par la même interface. Détail : archive.
- **DEC-295** : quatre choix assets : deux états (source, version cuite), surveillance de fichiers macOS avec passage de rattrapage, source inchangée par date et taille, attente d'un fichier en cours d'écriture. Détail : archive.
- **DEC-296** : physique : module Jolt du moteur web extrait dans un dépôt partagé web/natif avec ajouts (lien qui casse, déformation, mélange animation-physique) ; exceptions du mainteneur à « aucun C++ » et « Trillion3D ne se modifie pas » pour ce seul module ; collisions à trois réponses par canal ; deux systèmes de mouvement de personnage ; prédiction physique dans les modules réseau. Détail : archive.
- **DEC-297** : quatre choix particules et son : un seul langage d'effet compilé processeur et carte, budget des effets actif par défaut, plusieurs écouteurs au choix du jeu, binaural intégré. Détail : archive.
- **DEC-298** : quatre choix physique et monde : déterminisme Jolt dans les modules qui prédisent ou rejouent, un seul système physique en double précision, chargement de régions en fond, cinq sortes de versions lointaines. Détail : archive.
- **DEC-299** : quatre choix terrain et végétation : champ de vent commun, herbe générée sur GPU, terrain modifiable en jeu, arbres suivant le sol retouché. Détail : archive.
- **DEC-300** : huit choix jeu livré : build de développement par défaut, signature sans clé lisible par défaut, commandes du joueur par liste explicite, sauvegarde jamais détruite, notarisation dans la production, un seul format d'archive, symboles par version, configuration non classée publiée avec avertissement. Détail : archive.
- **DEC-301** : quatre choix éditeur complet : éditeur d'asset sur une copie, une pile d'annulation par document, extensions isolées hors processus, jouer ne demande pas d'enregistrer. Détail : archive.
- **DEC-302** : quatre choix réseau : le serveur confirme chaque zone chargée, un seul découpage du monde pour tous les usages, appel distant refusé compté sans expulsion hors quota, identité retrouvée après coupure. Détail : archive.
- **DEC-303** : quatre choix rendu avancé : lumières directes nombreuses par rééchantillonnage par réservoirs (repli tirage par pixel), arbre de lumières avec budget, formes de déformation sur la géométrie virtualisée, débruitage à cadre commun. Détail : archive.
- **DEC-304** : quatre choix serveurs : zones fixes de cellules et jeton de transfert signé, canal saturé refuse d'abord les arrivées, cacher au joueur ce qu'il ne doit pas voir en option, reprise par photo périodique. Détail : archive.
- **DEC-305** : le réglage `gpu.objects.table_chunk_slots` est retiré (accordé par le mainteneur, DEC-264) ; attend la réalisation de DEC-306. Détail : archive.
- **DEC-306** : la table des objets de la frontière Metal devient plate, la réalisation garde ses tranches ; DEC-305 attend. Détail : archive.
- **DEC-307** : seules les vues d'une ligne ou d'une suite disent la ligne d'un enregistrement différé ; `get` et `get_mut` ne la disent plus (promesse retirée par le mainteneur). Détail : archive.
- **DEC-308** : le niveau de journal qu'un module déclare devient le défaut de sa clé par profil : développement = niveau déclaré ; jeu livré = le moins bavard du déclaré et du défaut de l'hôte (`warning`). Décidée par le conducteur, mainteneur absent (DEC-090). Détail : archive.
- **DEC-309** : chaque sujet fini à 100 % reçoit une documentation technique claire dans `docs/` rangée par langue (anglais d'abord), qui sert l'espace d'aide l'application ; une fois validée, la spec, l'étude et le plan du sujet sont supprimés ; rien n'est supprimé avant la validation d'une première documentation ; le contrôle exigeant un design `VALIDÉ` pour coder accepte « documentation faite » à la place d'un design supprimé. Détail : archive.
- **DEC-310** : jusqu'à dix agents en même temps, comptés dans chaque session séparément (remplace les huit de DEC-238 et les « trois agents » de DEC-285 et DEC-286) ; les nouveaux lots sont ceux de P1 ; la qualité ne baisse jamais (relecture complète, conformité, contrôle complet). Chaque session mène sa propre mission de bout en bout ; les messages entre sessions servent seulement à informer. Décision du mainteneur le 2026-12-08. Détail : archive.
- **DEC-311** : `unsafe` admis quand il est justifié ; on l'évite si une voie sûre fait aussi bien, sinon on prend la voie la plus rapide, dossier fait (DEC-083, DEC-086) ; la performance prime. Remplace la réponse à la question 8 de DEC-108 (« sans aucun `unsafe` » pour la pression mémoire d'Apple) : la crate-frontière `t3dd_apple_pressure_signal` (`core.md` amendement 47). Décision du mainteneur le 2026-12-08. Détail : archive.
- **DEC-312** : `editeur-reglages.md` est validé par le mainteneur (questionnaire du 2026-12-11, « Validé, on code ») ; ses lots partent, L1 (l'hôte du moteur dans l'éditeur) d'abord, sur la place unique de l'éditeur. Le même questionnaire décide : l'architecte écrit `render-graph.md` maintenant (DEC-240), puis `shaders-et-pipelines.md` et `renderer.md` l'un après l'autre, chacun soumis au mainteneur ; une nuit, les agents s'arrêtent environ une heure pour la mesure au calme qui retient `P1-audit-macros` ; `interface-de-jeu.md` et `mires.md` lui sont résumés avant sa décision. Détail : archive.
- **DEC-313** : toujours vérifier sur internet qu'on emploie la meilleure technique connue, pour faire plus performant et optimiser : chaque design, amendement de méthode et lot qui écrit un algorithme cherche l'état de l'art, cite ses sources et prend une technique plus performante trouvée en route ; la conformité le vérifie. S'applique partout. Règle : `docs/regles/03-techniques-de-pointe/00-sommaire.md`. Détail : archive.
- **DEC-314** : `render-graph.md` est validé par le mainteneur (questionnaire du 2026-12-11) : passes réordonnées pour la mémoire avec des ancres ; mémoire de travail commune à une carte puis mesurée ; techniques qui dépendent de la carte décidées par une table mesurée par carte ; les autres recommandations du §13.4 retenues ; le code attend la porte de P1. Détail : archive.
- **DEC-315** : questionnaire du mainteneur du 2026-12-12 (huit réponses, toutes la recommandation) : le calibreur des mires validé (`mires.md` amendement 1), `lot/composants-calibreur` fusionné après contrôle ; les trois promesses de `commandes.md` amendement 75 changées (le nouveau point de reprise écrit avant l'effacement de l'ancien ; un refus d'arrêt finit `cancelled` en gardant ses points ; les points tenus hors de la borne) ; le rangement des événements au retour des lots de l'hôte à conducteur (B1, `core.md` 66, `frame.md` 48, `reglages.md` 44, `commandes.md` 78) ; la mesure C-1 de `P1-audit-macros` faite dans un créneau calme que le mainteneur ouvre (Docker et moteur web arrêtés) ; les outils des bancs vérifient l'heure de départ d'un programme avant de l'arrêter ; les réglages que l'éditeur n'applique pas restent visibles et grisés ; les réglages `dev.*` dans une page « Développement » de la fenêtre Réglages ; le verbe `copy` ajouté à la grammaire des commandes (`editor.setting.copy_name`). Détail : archive.
- **DEC-316** : le mainteneur veut voir le moteur 3D dans l'éditeur au plus vite (questionnaire du 2026-12-13 soir, « fais les 1 et le 2 il doit y avoir un agent pour l'editor et un pour le moteur ») : (1) **P3 s'ouvre tout de suite**, pendant la fin de P1, comme P2 par DEC-240 : l'architecte écrit `renderer.md`, découpé pour qu'un premier lot donne tôt une image 3D (objets, caméra, lumière simple, sur Metal) ; son code attend sa validation (STOP-design, le mainteneur) ; (2) **la mire du moteur dans l'éditeur** d'abord, par les temps 0, 1 et 2 du calibreur (`mires.md` amendement 1, validé par DEC-315) ; un agent pour l'éditeur, les autres pour le moteur, trois au plus. Détail : archive.
- **DEC-317** : nuit du 2026-12-13 au 14, le mainteneur absent (questionnaire, trois recommandations prises) : l'agent qui conduit **valide lui-même `renderer.md`** après trois relectures de conformité (porte STOP-design déléguée pour ce design, chaque choix consigné ; le mainteneur le relit à son retour) ; **cinq agents au plus** pour la nuit ; **nouvelles bibliothèques permises** si leur licence est dans la liste blanche de `deny.toml`, version épinglée, raison écrite dans le design. Détail : archive.
- **DEC-318** : matin du 2026-12-14, questionnaire, quatre recommandations prises : les lots du chemin de la première image 3D se fusionnent avant la porte de P1 (question 10 de `renderer.md`) ; tonalité par défaut **neutre**, « film » en réglage du projet (question 12) ; l'agent qui conduit valide `shaders-et-pipelines.md` après trois conformités ; `--open` et `--snapshot` restent dans l'éditeur livré.
- **DEC-319** : 2026-12-14, second questionnaire : **la géométrie massive est avancée** (une part de P10) pour ne jamais perdre face à l'app de référence sur CMP-2, au prix d'une première image 3D plus tardive ; téléchargements de la nuit gardés ; Ctrl-C sous Windows dans son lot ; traductions des mires gardées, à relire avant une sortie publique.
- **DEC-320** : 2026-12-14, l'agent qui conduit (DEC-233, DEC-090) : écart à T-IO-6 pour la géométrie dense — un bloc de taille variable par groupe de paquets, une variante du conteneur sous Apple ; `renderer.md` amendement 3 validé
- **DEC-321** : 2026-12-15, le mainteneur : les vrais fichiers dans l'éditeur avancés avant la vue 3D sur le rendu — ouvrir un projet du disque, ses scènes, modifier, enregistrer (état modifié), recharger, sur la vue provisoire ; le prochain lot de l'éditeur après la grille ; partie « document de scène » du pas 11 d'`editeur.md`. Détail : archive
- **DEC-322** : 2026-12-18, le mainteneur (questionnaire de l'audit des consignes) : plus aucun amendement ; le statut `AMENDÉ` disparaît du gabarit, de `/implementer` et de l'outil de contrôle (remplace DEC-087) ; une précision s'écrit dans le texte du design, un changement de promesse repasse par `SOUMIS` puis `VALIDÉ` (DEC-264). Un sous-agent n'est jamais lancé sur `fable` (précise DEC-084 : `opus` reste permis quel que soit le modèle de la session). Les règles ne nomment aucun produit de l'app de référence (« script visuel », pas son nom).
- **DEC-323** : 2026-12-18, le mainteneur : les specs restantes se finissent sur la branche `docs/specs-restantes`. Pour chaque sujet : étude d'Unreal finie, recherche sourcée sur internet, questions au mainteneur, puis la spec au format de P1. Tout est sourcé. Un doublon fait échouer la spec. Cinq agents Sonnet au plus. Unreal est le concurrent à battre, jamais un modèle. Pas de lettre après le numéro de chantier. L'agent qui conduit passe la spec à RELUE ; VALIDÉ reste au mainteneur. Détail : archive.
- **DEC-324** : 2026-12-18, le mainteneur (questionnaire, sept recommandations prises) : image temporelle (032) — masque des objets fins éteint aux niveaux bas ; transparence en image séparée et masque ; profondeur de champ avant l'agrandissement, banc B7 juge ; mémoire des agrandisseurs des fabricants tenue par le moteur ; agrandissement simple comme les autres ; une mémoire par joueur ; téléportation par signal du jeu et détection. Détail : archive.
- **DEC-325** : 2026-12-18, le mainteneur (questionnaire) : éclairage et matières (015) — image des surfaces en format compact unique ; lumières gardées d'une image à l'autre avec un numéro de version ; décalcomanies dans la grille de lumières ; une table GPU unique pour les valeurs des matières ; coûts par matière et par lumière lisibles par commande et en vues de débogage ; DEC-149 prime sur DEC-303 (1) : pas de réservoirs. Détail : archive.
- **DEC-326** : 2026-12-18, le mainteneur (questionnaire) : ombres, ciel et image (024) — netteté d'ombre constante par tranche ; ombres du soleil, atmosphère et ombre des nuages partagées entre les vues ; nuages en couches, volume en module éteint ; un seul calcul pour le voile lointain ; flou de mouvement après l'agrandissement ; lumière du ciel recalculée seulement au changement. Détail : archive.
- **DEC-327** : 2026-12-18, le mainteneur (questionnaire) : image temporelle (032), suite — la mémoire cachée brevetée d'Arm est écartée et une autre solution, meilleure, est cherchée ; aucun module génératif en P3 ; l'ajout d'images sans réseau est essayé au banc seulement ; un code fuité peut être lu pour comprendre un principe, jamais copié. Chargement (017) — une référence imprévue se charge en fond ; un chargement qui gèle l'image est une erreur nommée ; le tri des lectures sur le disque est un réglage choisi par banc ; le contenu téléchargé pendant le jeu entre complet dans P4. Détail : archive.
- **DEC-328** : 2026-12-18, le mainteneur (questionnaire, dix recommandations prises) : registre et préparation des assets (018) — numéro unique et nom lisible à part ; cuisson par paquet ; dépendances captées automatiquement ; résultat identique octet pour octet ; suivi et annulation par commandes et événements ; un seul index ; poignées qui suivent le rechargement ; cache local intégré et séparable ; vignettes dans un cache à part ; un seul chemin d'import, recette gardée. Détail : archive.
- **DEC-329** : 2026-12-18, le mainteneur (questionnaire) : assets (017, 018), suite — aucune copie optimisée pour l'éditeur ; début des sons dans le paquet ; traductions en fichiers par langue ; décompression par le processeur pendant le jeu et par la carte graphique pendant les chargements, choix mesuré au démarrage ; taille des blocs fixée par banc ; étage « froid » sur SSD écrit dès P4, après lecture des brevets ; décodeur zstd choisi par banc. Détail : archive.
- **DEC-330** : 2026-12-18, le mainteneur (questionnaire) : physique (027) — nombres 32 bits dans chaque cellule, 64 bits pour placer les cellules (DEC-176 prime sur DEC-298 (2)) ; un pas de retard d'affichage avec prédiction pour le joueur ; deux copies légères des corps ; requêtes des personnages en lots parallèles ; test de balayage pour les objets rapides ; rejeu par groupe d'objets dès P5 ; déplacement direct d'un corps seulement par commande datée. Index des requêtes, forme des événements et matériaux : à trancher par la recherche, le meilleur choix sourcé. Détail : archive.
- **DEC-331** : 2026-12-18, le mainteneur, après la contre-vérification sourcée de DEC-324 à DEC-329 (sept révisions prises) : profondeur de champ après l'agrandissement, le banc B7 compare (révise DEC-324 Q-4) ; mémoire des agrandisseurs des fabricants mesurée, affichée, libérée par commande, sous un budget qui baisse la qualité ou éteint l'agrandisseur (révise DEC-324 Q-8) ; tampon de visibilité de 64 bits, triangle et objet, une classe de matière par tuile (révise DEC-325 Q-2) ; ombres du soleil par vue, atmosphère et ombre des nuages partagées (révise DEC-326 Q-5) ; trois décodeurs zstd de plus au banc ; préparation des textures avant compression au banc ; tables du ciel recalculées d'un coup, seule la capture des reflets répartie (précise DEC-326 Q-13). Détail : archive.
- **DEC-332** : 2026-12-18, le mainteneur (questionnaire) : assets (018) — cuiseur en programme à part ; livraison incrémentale si une cuisson complète de contrôle donne les mêmes octets ; encodeurs C/C++ par pont natif (crate-frontière, DEC-083, DEC-086) ; règle de Git pour un fichier changé dans la même seconde ; aperçu des textures en trois niveaux dont un sur GPU ; projets hors des dossiers protégés de macOS. Rendu (015, 024) — fusion texture et lumière sans image intermédiaire mesurée au banc d'abord ; pas de second poste de mesure M5. Brevets : on n'emploie jamais une technique brevetée ; on peut s'en inspirer pour faire mieux par une autre voie. Compression neuronale des textures : chercher une autre solution aussi performante. Détail : archive.
- **DEC-333** : 2026-12-18, le mainteneur (questionnaire) : audio (020) — Doppler actif sur toute source qui bouge ; distance en inverse de la distance ; panoramique à puissance constante ; limiteur doux qui anticipe sur la sortie ; fréquence du périphérique lue ; vitesse des sources calculée par l'audio ; même chaîne pour le jeu et le rendu hors temps réel ; surcharge : couper d'abord les voix les moins audibles. Décodage des sons courts : la recherche tranche, le meilleur choix prouvé. Détail : archive.
- **DEC-334** : 2026-12-18, le mainteneur (questionnaire) : la météo locale et persistante (champ météo, pluie, vent, sol mouillé, flaques) vit dans le ciel de P3, lue par le ciel, le brouillard, le sol et les particules ; nuages en couches et en volume dès P3 ; textures en formats ouverts avec RDO et textures virtuelles ; physique : index des requêtes à nous à deux niveaux, arbre du moteur en repli selon le banc ; événements en tableaux triés par paire, contact continu éteint par défaut ; table de matériaux prouvée (moyenne pondérée, exceptions par paire, un seul frottement, zones cuites, sommeil en secondes) ; grille de perception des foules en P6. Détail : archive.
- **DEC-335** : 2026-12-18, le mainteneur (questionnaire) : données du ciel sous licences libres seulement (domaine public, CC0, CC BY, MIT), étoiles calculées en attendant ; animation (019) — personnages calculés par lots, même format du héros à la foule ; aucun retard avec la physique près du joueur, une image au loin, réglable ; bornes cuites par clip ; reciblage à la cuisson pour la foule, en jeu pour les héros ; peau compacte à 8 influences ; un seul outil de séquence et de clip ; réglages du montage recommandés. Courbes et événements, organisation des solveurs : la recherche compare et tranche, preuves à l'appui. Détail : archive.
- **DEC-336** : 2026-12-18, le mainteneur (questionnaire) : image temporelle (032) — résolution dynamique active par défaut en jeu, fixe pour les films ; cible publiée : au plus la moitié du temps de l'agrandisseur d'Unreal ; le réseau en deux variantes, avec et sans lecture du poids accumulé, mesurées. Chargement (017) — la version C de zstd est livrée si elle gagne le banc (crate-frontière) ; aucun décodeur en préversion livré ; textures éparses dans le chargement dès P4 ; téléchargement et étage froid attendent la lecture des brevets, le reste avance ; HTTPS par rustls ; mappage mémoire interdit ; la géométrie dense passe par le même module de lecture et le budget unique. Détail : archive.
- **DEC-337** : 2026-12-18, le mainteneur (questionnaire) : audio (020), suite — les paramètres précalculés de la réverbération règlent un réverbérateur à retards par groupe ou par auditeur, précalcul par rayons (voie hors de US 9,510,125) ; curseur de réalisme par catégorie de son, défaut physique ; rayons du son sur la scène de rayons du rendu, repli sur le processeur ; export IAMF en module éteint, WAV multipiste toujours. Détail : archive.
- **DEC-338** : 2026-12-18, le mainteneur (questionnaire) : chargement (017) — la poignée d'asset vit dans `t3dd_asset` (018), la table des résidents dans `t3dd_streaming` (017) ; petunia-zstd (MPL) reste hors du banc ; si le format de GACL bat nettement le nôtre au banc, on prend le format de GACL (MIT). Détail : archive.
- **DEC-339** : 2026-12-18, le mainteneur (questionnaire) : animation (019), suite — courbes en trois niveaux d'identité, prouvés au banc ; événements en messages triés par intervalle de pas ; solveurs sans état par lots, visage en module séparé, précision d'un pixel, sol lu avant le calcul ; codec à deux niveaux ; interface des contrôleurs appris dès P6 ; importeur facultatif d'OpenRigLogic (MIT) ; personnages secondaires évalués à 30 ou 60 Hz, lissés à 120 Hz ; bases de mouvements CMU et ACCAD admises avec mention (complète DEC-178). Détail : archive.
- **DEC-340** : 2026-12-18, le mainteneur : aucun SDK d'agrandisseur d'un fabricant (DLSS, FSR, XeSS) n'est chargé dans le processus de l'éditeur ; il tourne seulement dans le processus enfant de « Jouer ». Détail : archive.
- **DEC-341** : 2026-12-18, le mainteneur (questionnaire, dix recommandations prises) : particules (026) — transparence sans ordre par une voie à nous inspirée d'AVBOIT, hors revendications, WBOIT en repli ; fumée et feu en grilles emboîtées, briques décidées par le GPU seul pour les grands panaches, version réduite sur processeur ; programmes d'effet par famille, réglages en données ; 32 à 40 octets par particule ; cache de simulation à nous, sans réseau ; travail processeur par tranches ; bornes et comptes calculés par le GPU ; collision par contrat unique ; lumières de particules fusionnées au-delà du plafond ; export web par dégradation et rapport. Détail : archive.
- **DEC-342** : 2026-12-18, le mainteneur (questionnaire) : terrain et végétation (030) — toutes les recommandations prouvées de la recherche (partie 019 de l'étude) ; hauteur en 16 bits avec plage par tuile, copie 32 bits pour la physique ; indice de matière sur 16 bits ; végétation basse lointaine peinte dans le sol ; arbre sur sol creusé en jeu : réglable par l'utilisateur, il suit le sol et tombe au-delà d'un seuil, ou il reste en place ; animation des arbres arrêtée au loin ; ombre de l'herbe lointaine posée sur le sol. Précision de l'agent qui conduit sur DEC-338 : `AssetHandle` existe déjà dans `t3dd_ecs` (design validé) ; `t3dd_asset` le réexporte, sans le redéfinir. Détail : archive.
- **DEC-343** : 2026-12-18, le mainteneur (questionnaire) : jeu livré (023) — toutes les recommandations prouvées (zstd 19, assets du démarrage peu compressés, index racine et index par partie, un binaire en trois niveaux, notarisation vérifiée en local, rapport de plantage local et envoi après accord, profil Mac « direct », liste blanche des réglages du joueur) ; signature Windows : un réglage du projet, les deux voies (Azure Artifact Signing, certificat classique) prises en charge ; mods interprétés sur Mac ; plantages couverts sur Windows ARM et Linux ARM ; outils d'Apple enveloppés ; données hors de l'application sur Mac. Correctifs : la recherche compare les méthodes modernes et sûres. Détail : archive.
- **DEC-344** : 2026-12-18, le mainteneur (questionnaire) : correctifs du jeu par parties immuables lues par-dessus l'ancien jeu (recouvrement à la lecture), index séparé, racine signée, fusion rare ; `zstd --patch-from` pour l'exécutable seul ; aucune voie des brevets Valve et Sony. Registre (018) — C et C++ des ponts construits par `cc` ; astc-encoder épinglé au commit qui porte le RDO ; textures HDR en BC6H et ASTC HDR ; programme de cuisson actif 30 min après la fermeture de l'éditeur, réglable. Détail : archive.
- **DEC-345** : 2026-12-18, le mainteneur (questionnaire) : physique (027) — ragdolls stabilisés par sous-pas par îlot, sans correction après le calcul ; la lecture « au pas k » du monde avancée en P5, un seul historique ; véhicules appelés à chaque sous-pas ; contact entre corps rejoué et non rejoué compté et surveillé. Le moteur physique doit fonctionner sur toutes les plateformes (DEC-148) : question reformulée au mainteneur. Détail : archive.
- **DEC-346** : 2026-12-18, le mainteneur (questionnaire) : physique — tout moteur physique comparé doit déjà tourner sur toutes les plateformes ; DEC-296 reste : le module Jolt partagé avec le web, le banc pour les chiffres ; Box3D hors du choix. Éclairage (015) — grille en grappes décrite hors des revendications d'AMD (US 10,803,655, US 12,136,165), arbre de lumières en voie complète de repli ; la grille est le seul chemin, aucune passe par lumière ; image intermédiaire de 16 octets par défaut avant le banc de fusion ; sous-tuiles seulement par une voie hors de US 12,299,801, sinon absentes. Le retrait de la correction des ragdolls après le calcul est accordé (DEC-345, DEC-264). Détail : archive.
- **DEC-347** : 2026-12-18, le mainteneur (questionnaire) : audio (020) — retard de propagation physique par défaut, adoucissable par le curseur de réalisme ; ambisonique en option, binaural actif au casque ; sons décodés en entiers de 16 bits. Sons courts décodés une fois sous budget (choix prouvé de l'auteur, Q-5). Le limiteur prend une voie hors des revendications de US 7,391,875 (DEC-332). Détail : archive.
- **DEC-348** : 2026-12-18, le mainteneur (questionnaire) : ombres, ciel, météo et image (024) — cinq crates, un module par fonction ; cinq niveaux de rendu partout (T-RND-40), 032 s'aligne, plus le niveau sans plafond du film (DEC-146) ; courbe de sortie adaptée à la crête de l'écran si le banc B-oci-10 la valide, neutre d'ici là ; arcs-en-ciel et éclairs dès P3 aux niveaux hauts. Détail : archive.
- **DEC-349** : 2026-12-18, le mainteneur (questionnaire) : le rendu de la scène (014, validé) dessine chaque vue à deux tailles, rendu et sortie, pour l'agrandisseur (précision au texte, aucune promesse retirée). Animation (019) — courbes à clés évaluées dans `t3dd_scene` ; peau à quaternions duaux active par défaut sur les régions détectées, désactivable ; pose partagée des figurants éteinte sauf preuve ; pas des figurants lointains remplacés par une ambiance. Particules (026) — ordre stable par défaut, méthode rapide en jeu si elle gagne au banc, toujours stable en film ; champ de distance construit par l'éclairage global (P10), profondeur à l'écran en attendant ; crates `t3dd_effects*` ; positions en 16 bits, 32 bits au-delà de 2 mm ; décalques sur personnages dans l'animation. Propriétaires entre 015 et 024 (agent qui conduit) : 024 possède le soleil, la demande d'ombre `LightShadow` et le nom `LightId`. Détail : archive.
- **DEC-350** : 2026-12-18, le mainteneur (questionnaire) : éclairage (015) — arbre de lumières codé dès maintenant, seul chemin, aucune liste de lumières (hors US 10,803,655) ; mode exact sous 16 lumières de vue, seuil fixé par banc ; image intermédiaire par défaut confirmée. Jeu livré (023) — Rust 1.101 et `trim-paths` au premier jeu livré ; Apple Silicon seul par défaut, Intel sur demande ; mods compilés à la volée en réglage éteint. Physique (027) — origine par région (écart à DEC-330 accordé). Détail : archive.
- **DEC-351** : 2026-12-18, le mainteneur (questionnaire, six recommandations prises) : terrain et végétation (030) — sol, arbres et herbe écrivent dans le tampon de visibilité de 014 par des sources de paquets (précision au texte de 014) ; cratères et creusements prédits et rejoués par commandes datées ; un seul générateur aléatoire (Philox), densité baissée s'il coûte trop ; les cinq niveaux de rendu, aucun profil propre ; outils de sculpture en module au choix du jeu ; neige au sol dans la météo de 024. Détail : archive.
- **DEC-352** : 2026-12-18, le mainteneur (questionnaire, sept recommandations prises) : code de jeu (029) — mods WebAssembly sous trois plafonds déclarés (objets, temps par pas, mémoire), arrêt du mod seul ; minuteries, reprises et services liés par poignées typées ; modèles d'objets en données lues à la création ; l'éditeur lit dans le registre tout ce qu'un module déclare ; un seul module d'entrées, remappage compris ; sauvegarde des seuls champs marqués ; une sentinelle de fond pour un système qui ne rend plus la main (signale, suspend, puis arrêt avec rapport). Détail : archive.
- **DEC-353** : 2026-12-18, le mainteneur (questionnaire, sept recommandations prises) : code de jeu (029), suite — plafond de temps des mods compté en instructions (carburant), minuteur en filet ; aucun état propre d'un mod, tout dans le monde, instance neuve par appel ; aucune zone d'écran pour la caméra (hors US 11,508,116) ; interpréteur des mods choisi par banc, Pulley par défaut ; interface des mods en composants WebAssembly standard ; migrations de sauvegarde par squelette généré ; en développement, systèmes en WebAssembly interprété sur iPhone, jeu livré natif. Détail : archive.
- **DEC-354** : 2026-12-18, le mainteneur : les lumières d'effets (026) comptent dans le seuil du mode exact de l'éclairage (015), avec des plafonds bas (12 lumières individuelles, 4 de grappe), tenus seulement quand un effet lumineux vit. Détail : archive.

## Décisions de préparation

Aucune en attente : toutes ont été confirmées ou remplacées par le mainteneur.

## Décisions renversées ou remplacées (hors des tables ci-dessus)

- DEC-011 : renversée par DEC-017.
- DEC-007 : renversée par DEC-059.
- DEC-008 : renversée par DEC-058.
- DEC-054 : remplacée par DEC-060 (fermait O-16).
- DEC-114, DEC-128 : pas renversées, elles se lisent avec DEC-130.

## Questions ouvertes

- **O-18** : qualité d'image (C-11) : quelle mesure d'écart perceptuel et quelle mesure de stabilité d'une image à l'autre, et quelle référence si le rendu hors temps réel de l'app de référence ne tourne pas sur la machine de mesure. Bloque la porte de `image-finale.md` (P3) ; la référence s'essaie en P2. Principe : DEC-069 ; calendrier : DEC-074 ; référence : DEC-075 ; l'écart du moteur doit être plus faible que celui de l'app de référence. Détail : archive.

La question de l'étude de géométrie de Trillion3D (quelle part de ses crates reprendre) est close par DEC-071. Les questions O-1 à O-17 sont closes : chacune est devenue une décision (O-8 fermée par DEC-046, remplacée par DEC-084 ; O-16 fermée par DEC-054, remplacée par DEC-060 ; O-3 par DEC-170, DEC-182, DEC-139 ; O-17 par DEC-185). Les numéros ne sont pas réutilisés.

## Comment ajouter une décision

Une décision neuve s'écrit **courte ici** (une ligne : son numéro, ce qu'elle décide en une ou deux phrases, où elle s'applique, « Détail : archive ») et **en entier dans `docs/regles/14-decisions-texte-complet.md`** (justification, mots du mainteneur, effets, historique). Si elle remplace une décision, la ligne de l'ancienne devient « DEC-xxx : remplacée par DEC-yyy » et son texte intégral reste dans l'archive. Si la décision amende le brief, l'indiquer aussi en tête de `docs/regles/00-brief.md` et corriger les règles concernées. Une question tranchée quitte la liste des questions ouvertes et devient une décision. Les numéros ne sont jamais réutilisés. La ligne neuve se range à la fin de la dernière époque de ce fichier.
