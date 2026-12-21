# Étude R&D : animation (évaluation, mélange, motion matching, cinématique inverse, visages, déformation, foules) — partie 1/3
Index : [etude-animation.md](002-etudes-etude-animation.md)

## 1. Ce qui est décidé, et la question que l'étude tranche

**Décidé.** Le moteur vise 120 images par seconde ; le monde d'un nouveau jeu avance 120 fois par
seconde (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-116). La machine du mainteneur n'est pas une référence
(DEC-148) : toutes les plateformes et tous les matériels à égalité. Aucune fonction n'est absente
parce qu'une machine ne la porte pas ; un chemin qui manque de matériel est écrit et bloqué,
visible (DEC-142). Tout est multijoueur par défaut, serveur qui fait foi (DEC-136). Un répartiteur
CPU/GPU déplace le travail qui sait tourner des deux côtés ; la simulation qui doit être
identique entre machines reste sur le CPU ; jamais de relecture GPU dans la même image (DEC-173).
Les licences sont permissives seulement (DEC-061 : `deny.toml` admet MIT, Apache-2.0, BSD-2/3,
ISC, Zlib, BSL-1.0, CC0, Unicode ; ni GPL, ni LGPL, ni MPL, ni CDLA). L'animation est « complète
et avancée » (DEC-024) ; le ragdoll actif est voulu (DEC-133, DEC-134) ; les modèles d'IA locaux
sont réservés à l'éditeur, au chantier P8 (DEC-135).

**Déjà traité ailleurs.** Raccord ragdoll-solveur : `etude-physique.md` §2.14. Interface IA vers animation et quatre niveaux de détail : `etude-pnj-navigation.md` §3.8 (T-IA-1). Rendu de la peau, des cheveux, des yeux : P3.

**La question.** Quelle est la meilleure combinaison connue pour animer des personnages et des
foules d'un réalisme extrême **à 120 images par seconde**, sur tous les matériels, avec un
résultat prévisible en multijoueur ? Réponse courte, développée plus bas :

1. **Une seule donnée de pose et un seul format de clip**, évalués par lots en parallèle sur le
   CPU (SIMD) pour les personnages proches, et par le même format sur GPU pour les foules ;
2. **Des transitions par inertialisation** (un seul état évalué), pas de fondu à double
   évaluation ;
3. **Le motion matching classique** comme chemin des héros, en module, et **les modèles appris
   comme options éteintes** (brevet, données, matériel : section 3.4) ;
4. **Un budget d'animation en millisecondes** qui dégrade avant de ralentir, aligné sur le
   marché de budget de l'IA (T-IA-1) ;
5. **Deux classes d'état d'animation** pour le réseau : ce qui doit être identique (autorité) et
   ce qui est cosmétique (section 3.12).

## 2. Le cadre chiffré

- 1 s / 120 = **8,33 ms** pour toute la frame, rendu, physique, animation et IA compris
  **[inférence : arithmétique]**.
- Un seul chiffre publié de coût de motion matching par personnage est ressorti : environ
  **0,25 ms de CPU pour la seule sélection de locomotion** d'un personnage, contre 0,008 ms pour
  une machine d'état, dans une démonstration de l'app de référence ; la machine n'est pas nommée, la scène
  ne contient qu'un personnage **[source : message de forum d'un utilisateur de l'app de référence, « State
  Machine vs. Motion Matching - Demo Performance Analysis Share », 2026 ; non reproductible]**.
  Cela fait 30 % d'une image de 8,33 ms pour trente personnages sur un seul cœur
  **[inférence]**. La conclusion : à 120 Hz, la recherche de motion matching doit être **étalée
  dans le temps** (5 à 20 Hz, comme la décision d'IA) et **partagée** (section 3.3).
- Le plus gros clip testé par la bibliothèque de compression ACL se décompresse en pose complète
  en **28,8 µs** (médiane, cache froid, iPad Pro 10,5 pouces, version 2.1.0) ; un petit clip en
  0,9 µs **[source : documentation d'ACL, page « decompression_performance »]**. Le nombre d'os de
  ces clips n'est pas donné sur cette page **[non vérifié]**. Si un héros fait un mélange de trois
  clips plus des transitions, on est à l'ordre de 100 µs par personnage avant toute cinématique
  inverse **[inférence]**. Mille personnages à ce prix feraient 100 ms de CPU, soit 8 ms sur
  12 cœurs : **tout le budget**. Voilà pourquoi la foule ne peut pas passer par le chemin des
  héros, et pourquoi les niveaux de détail d'animation sont obligatoires, pas facultatifs.
- Un trait connu du chemin des foules sur CPU : le travail d'animation d'un PNJ lointain ne se
  voit pas, donc le meilleur coût est zéro (D16). Ubisoft l'a dit pour Assassin's Creed Unity :
  l'animation par niveaux de détail aide parce que le mouvement coûte surtout du CPU **[source :
  compte rendu japonais de la présentation GDC 2015 « Massive Crowd on Assassin's Creed Unity : AI
  Recycling », via recherche ; la page de GDC Vault demande une connexion]**.

### Ce que nos documents prévoient aujourd'hui

La spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` pose déjà vingt-deux exigences (EX-1 à EX-22) : évaluation par lots sans
allocation (EX-1 à EX-4), compression à erreur en distance de sommet (EX-6), machines d'état en
données et inertialisation (EX-8), solveurs de cinématique inverse (EX-11), reciblage unifié
(EX-12), skinning GPU à tampons persistants (EX-13), morphs creux (EX-14), chemin foule continu
avec le héros (EX-19, Q-10). **Écarts communs** : aucune cible chiffrée ; aucun choix de codec ni
de forme de données ; le corps des solveurs, du reciblage et des visages n'a pas été lu (spec §15) ;
rien sur la parole, la capture, le motion matching ni les modèles appris ; et rien sur ce que
l'animation décide en réseau (DEC-136 classe l'animation de pose hors de la photo, ce qui laisse
les tirs rembobinés et les fenêtres d'attaque sans réponse).

