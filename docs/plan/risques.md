# Registre des risques

> Ce qui peut faire dérailler le projet, et la parade. À mettre à jour quand un risque
> apparaît, s'aggrave ou se lève. Chaque rapport de chantier y revient.

Probabilité et impact : faible · moyen · fort.

## Risques de fond

| Id | Risque | Prob. | Impact | Parade | Suivi |
|----|--------|:---:|:---:|--------|-------|
| **R-1** | **Licence du source Unreal.** Lire ce source pour concevoir un moteur concurrent peut être contraire à la licence sous laquelle il a été obtenu. Le dépôt ne peut pas le trancher. | à établir | fort | Faire vérifier la licence avant toute diffusion (DEC-056). La règle n°1, la séparation des rôles et le contrôle de conformité réduisent le risque de copie ; ils ne changent rien à une clause contractuelle. | mainteneur |
| **R-2** | **Ampleur.** Treize chantiers, trente-deux designs, cinquante-six crates : le risque est de tout effleurer sans rien finir. | fort | fort | Portes STOP, un chantier à la fois, critères mesurés avant de passer au suivant. Un chantier non mesuré n'est pas terminé. | chaque rapport |
| **R-3** | **Une plateforme mesurée sur trois.** La machine de référence n'exécute que Metal. Plusieurs MUST du brief ne sont ni exécutables ni mesurables (Vulkan, D3D12, DLSS, Reflex, DirectStorage, io_uring). Une couche GPU conçue sur Mac seul peut être fausse ailleurs. | fort | fort | Concevoir l'API pour les trois backends dès P2 ; isoler chaque technologie de plateforme derrière une interface ; marquer honnêtement « non mesuré ». À revoir quand une seconde machine arrive (DEC-047, DEC-048). | P2, P3, P4 |
| **R-4** | **Comparaison biaisée.** Sur Mac, le backend d'Unreal est moins complet qu'ailleurs (file GPU unique, pas d'allocateur transitoire, plafond de workers). Battre Unreal ici ne dit pas grand-chose de Windows. | fort | moyen | Le dire dans chaque rapport ; ne pas transposer les écarts ; viser les critères absolus du brief, pas seulement l'écart avec Unreal. | P3 et suivants |

## Risques techniques

| Id | Risque | Prob. | Impact | Parade | Suivi |
|----|--------|:---:|:---:|--------|-------|
| **R-5** | **Build incrémental sous 5 s.** Facile sur un squelette vide, difficile avec des dépendances lourdes et des macros. Cranelift et la liaison rapide sont incertains sur Apple Silicon ; mold n'y existe pas. | moyen | fort | P0 mesure et choisit ; C-1 est remesuré à chaque chantier ; petites crates, pas de génériques dans les API publiques. | P0, puis chaque rapport |
| **R-6** | **Capacités Metal supposées.** Files multiples, mode de présentation, draws indirects, mesh shaders, textures éparses, atomics 64 bits, ray tracing sans accélération matérielle sur M2 : plusieurs points sont marqués `[à vérifier]`. | moyen | fort | Vérifier dans la documentation Apple à jour avant chaque design concerné ; ne jamais décider sur un `[à vérifier]`. | P2, P3, P10 |
| **R-7** | **Plancher M1 contre géométrie virtualisée.** La lecture d'Unreal situe les atomics 64 bits à partir du M2. Le brief demande « apple-m1+ ». | moyen | moyen | Trancher dans le design P10 : plancher relevé, ou chemin de repli. | P10 |
| **R-8** | **Dépendances jeunes.** Bindings Slang en 0.1, bindings Jolt en 0.3 sur une version ancienne de Jolt, UTCP en 0.3, winit en transition, wasmtime en version candidate. | moyen | moyen | Chaque design vérifie version, licence et maintenance ; prévoir des bindings maison si une crate ne tient pas. | P1, P2, P5, P7 |
| **R-9** | **Protocoles de pilotage mouvants.** MCP et UTCP évoluent ; UTCP est jeune. | moyen | moyen | Une seule déclaration de commande, des surfaces dérivées : changer de version ne touche qu'un générateur. | P1 |
| **R-10** | **Mesure sur un portable.** La régulation thermique et l'écran à fréquence variable ajoutent du bruit, face à un critère d'écart-type sous 0,5 ms. | fort | moyen | Protocole de `08-machine-de-reference.md` : secteur, mode d'énergie, état thermique, résolution et fréquence fixées, médianes. | chaque banc |
| **R-11** | **Zéro allocation et zéro mutex par frame.** Faciles à énoncer, faciles à violer par une dépendance. | moyen | moyen | Tests bloquants avec l'allocateur de test ; revue des dépendances sur le chemin chaud. | P1 et suivants |
| **R-12** | **Jolt sur l'ordonnanceur du moteur.** Le brief interdit à Jolt son propre pool de threads ; l'intégration dépend de ce que les bindings exposent. | moyen | moyen | À établir dans le design P5 avant de choisir les bindings. | P5 |

## Risques de méthode

| Id | Risque | Prob. | Impact | Parade | Suivi |
|----|--------|:---:|:---:|--------|-------|
| **R-13** | **Specs imparfaites.** Les 27 specs et les 6 études de Trillion3D ont été écrites par des agents, en une ou deux passes, sans relecture humaine. La seconde passe a corrigé des erreurs de la première ; il en reste. | fort | moyen | Relire les specs au début de chaque chantier ; faire lever tout `[à vérifier]` qui pèse sur une décision ; ne pas traiter une spec comme une vérité. | début de chaque chantier |
| **R-14** | **Faire pareil sans le vouloir.** Tout agent peut lire le source d'Unreal : le risque est de ressortir sa structure sous d'autres noms, ou de laisser passer un de ses noms dans le code. Ni l'un ni l'autre n'est toujours visible au contrôle automatique. | moyen | fort | Lire puis refermer avant d'écrire ; chaque design dit en quoi il fait mieux ; contrôle automatique des noms dans le code ; relecture de conformité ciblée sur la structure. | chaque design, chaque lot |
| **R-15** | **Tout-Rust sans script visuel.** Itérer sur du gameplay sans langage visuel repose entièrement sur le rechargement à chaud et sur les données. Si l'itération est lente, le moteur est pénible à utiliser. | moyen | fort | Mesurer le délai d'itération dès P7 ; traiter la composition comme de la donnée ; s'appuyer sur les commandes et l'éditeur. | P0, P7, P8 |
| **R-16** | **Agents en parallèle qui se gênent.** Deux agents sur le même fichier, ou deux bancs en même temps. | moyen | moyen | Lots disjoints fixés par le design, une branche par lot, un seul banc à la fois, un seul agent sur `ETAT.md`. | chaque chantier |
| **R-17** | **Sujets sans chantier.** Particules, navigation et IA, séquenceur, terrain, végétation : toujours sans chantier. Animation, audio et interface en jeu en ont un depuis DEC-022. | moyen | moyen | Question O-3 ; étudier d'abord ce que Trillion3D en fait. | avant P7 |
| **R-18** | **Portes contournées.** Sous la pression d'avancer, un agent code avant validation ou valide à la place du mainteneur. | moyen | fort | Contrôle automatique de la porte ; règle répétée dans chaque brief de rôle ; `ETAT.md` comme source unique de l'état des portes. | CI |
| **R-19** | **Le périmètre grandit.** Deux chantiers ajoutés, une animation complète et avancée, un export web, deux langages de shader. Chaque ajout est légitime ; leur somme éloigne la première démonstration jouable. | fort | fort | Un chantier à la fois ; chaque design découpe en lots et dit ce qui est dans la première version ; le mainteneur arbitre à chaque STOP. | chaque STOP |
| **R-20** | **Shaders en Rust.** L'outillage est expérimental et lié à une version du compilateur ; sa sortie vers Metal passe par une conversion. Deux langages, c'est aussi deux fois la surface à tester. | moyen | moyen | Une forme intermédiaire commune ; Slang reste le chemin des shaders du moteur ; le chemin Rust est mesuré en P2 avant d'être promis. | P2 |
| **R-21** | **Construire notre propre interface d'éditeur.** egui sort de la stack (DEC-040) : une vingtaine de composants, les panneaux ancrables et le texte dans quinze langues sont à construire. C'est plus de travail qu'une bibliothèque prête à l'emploi, et l'éditeur dépend désormais du socle de P6b. | fort | fort | L'inventaire et les valeurs viennent de l'étude de Trillion3D ; le socle est éprouvé en P6b avant P8 ; les composants sont livrés par lots, les plus utiles d'abord ; le banc `bench/editeur-vue-3d` garde la vue 3D intacte. | P6b, P8 |
| **R-22** | **L'export web dépend de changements dans Trillion3D.** Pas de chemin pour de la logique en Rust. | fort | moyen | DEC-055 ; les demandes sont listées dès le design ; l'application native n'en dépend pas. | P8b |
| **R-23** | **Tout réglable, donc tout à tester.** Des centaines de réglages, des combinaisons jamais essayées, et le risque qu'un réglage coûte sur un chemin chaud. | moyen | moyen | REG-8 (lecture sans coût) ; les niveaux de rendu sont les combinaisons testées ; C-9 ; chaque défaut a une provenance. | chaque design |
| **R-24** | **Trillion3D pris pour un modèle.** Ses études sont détaillées et tentantes : un design peut s'y aligner, brider le natif par des limites du navigateur, ou faire entrer par lui ce qu'il tient d'Unreal. Les études datent du 2026-11-16, avant la correction en cours, et n'ont pas été relues par un humain. | moyen | fort | DEC-057 : des notions, pas un plafond ; T3D-3 : on ne bride qu'à l'export ; T3D-10 et T3D-11 : rien de ce qui vient d'Unreal, études remises à jour avant usage ; la relecture de conformité le contrôle. | P3, P10 |
| **R-25** | **Zéro `unsafe` dans un moteur.** L'ECS, les allocateurs et les files sans verrou s'écrivent d'ordinaire avec du `unsafe` pour la vitesse. S'en passer peut coûter des vérifications à l'exécution, ou rendre le moteur dépendant de bibliothèques tierces qui, elles, en contiennent. | moyen | fort | Bibliothèques éprouvées, citées dans le design ; le coût est mesuré sur les bancs de P1 avant d'aller plus loin ; les frontières non Rust passent par des crates listées par le mainteneur ; si un critère de performance est manqué à cause de cette règle, le rapport le dit et le mainteneur arbitre. | P1, P2 |

## Risques levés

| Risque | Levé par |
|--------|----------|
| egui ne porte pas le style de Trillion3D (première forme de R-21) | DEC-040 : l'éditeur est bâti sur notre système d'interface |
