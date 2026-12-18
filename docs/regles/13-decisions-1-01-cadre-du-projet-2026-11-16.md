# Décisions du mainteneur — Cadre du projet (2026-11-16) … À la porte de P0 et au lancement de P1 (2026-11-17)
Index : [decisions.md](052-decisions.md)

## Décisions du mainteneur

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
- **DEC-010** : tout en Rust : ni Blueprint, ni script visuel, ni C++ ; moteur, outils et jeux en Rust. Détail : archive.
- **DEC-042** : Rust propre : aucun `unsafe` hors petites crates-frontière inscrites sur `tools/frontieres-autorisees.txt`. Complétée par DEC-083, amendée par DEC-086. Détail : archive.
- **DEC-026** : deux langages de shader au choix, Slang et Rust, un réglage choisit. Détail : archive.
- **DEC-031** : les shaders du moteur sont écrits une fois en Slang ; Rust ouvert aux shaders des projets. Détail : archive.
- **DEC-052** : le graphe de matière est admis : matériau en graphe de nœuds compilé en shader au cook ; apparence seulement, la logique reste en Rust (P3, éditeur P8). Ferme O-4. Détail : archive.

### Plateformes
- **DEC-047** : remplacée par DEC-148 (5).
- **DEC-048** : Reflex, Anti-Lag 2, DLSS, XeSS, DirectStorage, io_uring restent obligatoires pour leur plateforme : conçus, écrits « spécifié, non mesuré ». Ferme O-2. Détail : archive.
- **DEC-049** : Metal 3 est le plancher ; P2 mesure Metal 4, adopté seulement si le gain est mesurable. Ferme O-7. Détail : archive.

### Périmètre
- **DEC-022** : chantier P6b « animation, audio, interface en jeu » entre P6 et P7 ; le socle d'interface est remonté en P3b (DEC-063). Détail : archive.
- **DEC-023** : audio : lecture, mixage par bus, son 3D, streaming, thread dédié basse latence (le choix de kira est remplacé, DEC-064, DEC-185). Détail : archive.
- **DEC-024** : animation complète et avancée : squelettes, skinning GPU, mélange, machines d'état en données, événements, IK, reciblage, procédural, ragdoll, visages (P6b). Détail : archive.
- **DEC-025** : interface en jeu la plus performante et la moins gourmande ; le web ne contraint pas ce choix. Détail : archive.
- **DEC-040** : l'éditeur est bâti sur notre système d'interface `t3dd_ui`, le même que celui des jeux, pas sur egui ; premier éditeur P3b, achevé P8. Détail : archive.
- **DEC-039** : l'éditeur ne coûte rien au rendu 3D (`bench/editeur-vue-3d`, P3b, remesuré P8). Détail : archive.
- **DEC-051** : remplacée par DEC-139, DEC-170, DEC-182.
- **DEC-020** : deux exports : application native (P7) et web par Trillion3D (P8b). Détail : archive.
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
- **DEC-015** : `docs/regles/crates.md` est provisoire, chaque design peut l'amender. Détail : archive.
- **DEC-016** : wasmtime reste dans la stack comme cible possible pour du code de jeu Rust isolé ; le design P7 tranche. Détail : archive.
- **DEC-030** : l'interface en jeu est à nous : éléments dans l'ECS, dessin par le renderer, rien redessiné sans changement ; `t3dd_ui`. Détail : archive.
- **DEC-032** : l'export web est le chantier P8b, après l'éditeur. Détail : archive.
- **DEC-033** : le build d'une application native est conçu en P7 (`application-native.md`, `t3dd_bundle`). Détail : archive.
- **DEC-034** : registre de réglages en P1 (`t3dd_settings`), niveaux de rendu en P3 (`t3dd_render_levels`) ; un niveau est un jeu nommé de valeurs de réglages. Détail : archive.
- **DEC-036** : études de Trillion3D dans `docs/references/` ; son chemin local dans `.ue-ref/chemins.md`, aucun chemin personnel dans le dépôt. Détail : archive.

### Seconde et troisième revues de préparation
- **DEC-060** : Trillion3D est une cible d'export, pas une source de noms ; la correspondance des actions se fait à l'export (`export-web.md`). Remplace DEC-054. Détail : archive.
- **DEC-061** : licences : MPL-2.0 et CDLA-Permissive-2.0 refusées, liste blanche de `deny.toml` inchangée ; chaque dépendance concernée se traite au cas par cas dans son design. Détail : archive.
- **DEC-062** : un lot, un arbre git, une branche ; l'implémenteur committe sur sa branche, jamais sur `main`, jamais de push ni de fusion. Amendée par DEC-079. Détail : archive.
- **DEC-063** : premier éditeur après P3 (P3b) : `t3dd_ui` remonte à P3b avec vue 3D, arbre de scène, inspecteur, annulation ; chaque chantier suivant arrive avec son panneau ; P8 = éditeur complet et mode Play ; section « Dans l'éditeur » dans chaque design dès P3c. Détail : archive.
- **DEC-064** : remplacée par DEC-185.
- **DEC-065** : chantier P3c « image complète » : ombres classiques, ciel et atmosphère, nuages et brouillard, post-traitement, transparence. Détail : archive.
- **DEC-066** : le format de scène est conçu en P1 avec l'ECS (`scene.md`) ; le format cuit suit en P4. Détail : archive.
- **DEC-067** : le code livré n'est pas lisible : exécutable natif sans interpréteur, symboles retirés, web en WebAssembly, moteur en dépôt privé. Détail : archive.
- **DEC-068** : lancer de l'app de référence est permis pour comprendre, lecture et exécution seulement : rien n'en sort (`regles/06`). Détail : archive.
- **DEC-069** : l'app de référence est le minimum : toujours plus d'images par seconde que lui, en moyenne comme sur le 1 % le plus lent (plancher « strictement plus » ; cible le double, lue sur la moyenne, publiée sans faire échouer un chantier) pour une image plus belle (C-10, C-11) ; la vitesse ne se compare qu'à qualité égale ou supérieure. O-18. Détail : archive.
- **DEC-070** : toutes les techniques les plus récentes : la liste du brief est un plancher ; chaque design fait l'état de l'art daté, sources citées, mesure à l'appui. Détail : archive.
- **DEC-071** : on ne copie pas, y compris à travers le code de Trillion3D : rien de ce qu'il tient de l'app de référence (nom, valeur, architecture, code) n'entre ; une crate partiellement reprise de l'app de référence ne s'importe pas telle quelle. Détail : archive.
- **DEC-072** : maths communes : une seule crate `t3dd_math`, aucune autre ne dépend d'une bibliothèque de maths. Détail : archive.
- **DEC-073** : une origine non établie est un indice permis (à mesurer) ; ce qui est établi venir de l'app de référence n'est jamais repris. Détail : archive.
- **DEC-074** : C-11 se mesure en P3c, P6 et P10 ; en P3 captures côte à côte et C-11 « non mesuré ». Détail : archive.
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
- **DEC-087** : un design « AMENDÉ » pas revalidé bloque le code (`tools/check-conformite.sh`, R-29). Détail : archive.
- **DEC-088** : toute question pour le mainteneur se pose par questionnaire avec options ; portes STOP au mainteneur ; « Mesurer avant la porte ». Détail : archive.
- **DEC-089** : `develop` pour le développement, `main` branche de la CI : `develop` poussée après chaque lot ; à la fin de chaque chantier, avant la porte, fusionner `develop` dans `main`, pousser, regarder la CI et corriger ; jamais de push forcé ni de branche de lot poussée. Amende DEC-062, 079, 082, 085. Détail : archive.
- **DEC-090** : mainteneur absent : l'agent ne pose pas de question, cherche dans les specs, à défaut comment font les autres applications 3D, choisit et consigne dans `ETAT.md` et le rapport ; portes STOP inchangées. Détail : archive.
- **Licence de l'app de référence** : la question ne se pose pas (on ne copie pas, on fait mieux) ; les agents n'y reviennent pas (R-1).

### À la porte de P0 et au lancement de P1 (2026-11-17)
- **DEC-091** : accord sur le rapport de P0 : STOP-P0 franchie, P1 lancé. Détail : archive.
- **DEC-092** : séries de C-1 de P0 non reprises, écart accepté ; C-1 refait en P1. Détail : archive.
- **DEC-093** : exceptions d'instrumentation admises pour les seuls builds instrumentés, jamais dans un build publié ni qui produit un chiffre publié. Détail : archive.
- **DEC-094** : un chiffre d'exécution publié se mesure sur un build sans instrumentation ; aucune crate n'a de script de build sans justification. Détail : archive.
- **DEC-095** : les chemins de sources gardés par l'exécutable `release` se corrigent en P7. Détail : archive.
- **DEC-096** : la sélection du niveau de CPU au lancement se livre en P7. Détail : archive.
- **DEC-097** : compilateur sur le canal stable ; l'expérimental se remesure en P1. Applique DEC-045. Détail : archive.
- **DEC-098** : `tools/check-conformite.sh` se traduit en anglais, comportement inchangé. Détail : archive.
- **DEC-099** : un SDK propre à une plateforme s'isole par `cfg` ; toute feature Cargo compile sur les trois systèmes. Détail : archive.
- **DEC-100** : la logique du banc se porte en Rust (`cargo xtask`) en P1 ; scripts bash admis d'ici là. Détail : archive.
- **DEC-101** : chaque fonctionnalité est un module que le projet choisit : non choisi, ni compilé ni chargé dans le jeu livré ; choisi mais éteint, il ne coûte rien ; un nouveau projet part de modules actifs par défaut ; chaque design dit son statut, son coût éteint, son poids. Détail : archive.
- **DEC-102** : une bibliothèque se choisit sur trois critères : capable, rapide (mesuré), réversible (derrière notre interface) ; sans gagnant partout, chacune sert où elle est la meilleure. Détail : archive.
- **DEC-103** : les bancs préparatoires de P1 se mesurent dès qu'ils sont prêts même machine chargée ; un seul banc à la fois, pas de compilation pendant une mesure, dispersion publiée, un écart sous deux fois le plus grand écart interquartile = « dans le bruit ». Détail : archive.
- **DEC-104** : exception unique et passée : les commits locaux non poussés de `develop` ont été nettoyés avant push ; la règle d'historique reste entière. Détail : archive.
- **DEC-105** : le moteur ne suppose jamais la machine : cœurs et dérivés se lisent et suivent les changements en marche ; défaut d'un réglage matériel = règle (`auto`), pas nombre ; chaque design dit son comportement sur très petite et très grosse machine. Détail : archive.
- **DEC-106** : remplacée par DEC-238.
