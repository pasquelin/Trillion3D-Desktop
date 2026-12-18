# Décisions du mainteneur — À la porte des designs de P1 (2026-11-17)
Index : [decisions.md](052-decisions.md)

## Décisions du mainteneur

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
- **DEC-119** : l'outil de conformité est le seul code qui nomme de l'app de référence ; l'historique en ligne n'est pas réécrit ; autres choix du 2026-11-17 gardés. Détail : archive.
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
- **DEC-133** : ragdoll actif à nous, en Rust sûr sur Jolt (modes animé, actif, inerte, muscles, réflexes réglables), au moins tout ce que fait Trillion3D en mieux (`animation.md`, P6b). Détail : archive.
- **DEC-134** : physique : banc Jolt contre PhysX 5 et Rapier en P5, Jolt gardé sauf si un autre gagne au-delà du bruit ; le ragdoll actif prend les valeurs de Trillion3D au moment de P6b. Détail : archive.
- **DEC-135** : l'éditeur télécharge et exécute des modèles d'IA en local (P8c, après P8, outil de l'éditeur seulement, jamais dans un jeu livré) : aucun poids livré, catalogue montrant licence et provenance, formats sans code exécutable (GGUF, safetensors, jamais pickle), jamais de téléchargement sans geste, processus séparé sans réseau, algorithme d'abord pour squelette et poids de peau. Détail : archive.
- **DEC-136** : tout est multijoueur par défaut : le solo est une partie en réseau à réseau éteint avec un monde qui fait foi ; la logique de jeu est la même en solo, serveur et client ; client prédictif avec retour en arrière ; un jeu solo retire les modules serveur et réseau sans les payer. Détail : archive.
- **DEC-137** : infrastructure de serveurs à l'échelle de millions de joueurs (P9b après P9) : serveur de simulation dans Desktop (même code que le solo), services en ligne dans un projet à part, Trillion3D Server ; module serveur générant une base modifiable ; services remplaçables par interfaces. Détail : archive.
- **DEC-138** : rendu ultra réaliste : lumière indirecte dynamique sans rayons dès P3c, niveau rayons en P10 ; niveaux de détail classiques et simplificateur à nous ; moteur de ciel plus puissant que celui du web ; étude de l'état de l'art avant P2. Détail : archive.
- **DEC-139** : P6c « Terrain et végétation » après P6, particules comme design de P6b. Remplace DEC-051 pour ces sujets. Détail : archive.
- **DEC-140** : sixième rôle `recherche` (sonnet, `/recherche`) : études datées et sourcées dans `docs/references/etude-<sujet>.md`, ni design ni spec ni code ; une étude précède désormais la lecture des specs de chaque chantier. Détail : archive.
- **DEC-141** : la machine de référence est un plancher, jamais un plafond : chaque design dit comment son système monte avec la machine ; limite en dur = défaut. Détail : archive.
- **DEC-142** : aucune fonction n'est absente parce que la machine ne la porte pas : tous les chemins sont écrits, choisis au démarrage d'après les capacités lues, bloqués visiblement là où le matériel manque, « conçus sans être mesurés ». Détail : archive.
- **DEC-143** : fusion des scènes champ par champ (`scene.merge`) dès P1, branchée dans git. Détail : archive.
- **DEC-144** : la console de commandes est un module `console` : présente en sortie de test, absente par défaut du jeu livré. Détail : archive.
- **DEC-145** : `project.create` prépare le travail en équipe d'office (fichiers ignorés, fichiers lourds en Git LFS verrouillables, pilote de fusion des scènes). Détail : archive.
- **DEC-146** : rendu : brevets lus avant ReSTIR et voisines ; carte de la Voie lactée à nous ; simplificateur et paquets de triangles à nous (meshoptimizer en étalon) ; débruiteur MetalFX en option jamais seul chemin. Détail : archive.
- **DEC-147** : un nouveau projet prend le module réseau `net` par défaut, pas `server`. Détail : archive.
