# P2 — Couche GPU bindless, render graph, présentation à faible latence

| | |
|---|---|
| **But** | Une couche GPU fine et bindless, un render graph qui automatise barrières et mémoire transitoire, tous les pipelines compilés au chargement, et une présentation à faible latence. |
| **Specs d'entrée** | `rhi.md`, `render-graph.md`, `shaders-et-pipelines.md`, `presentation-et-latence.md` |
| **Designs à produire** | `gpu.md`, `render-graph.md`, `shaders-et-pipelines.md`, `presentation.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P1 validé |

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `gpu.md` | API GPU bindless, modèle de threads, durée de vie des ressources, files multiples, lectures asynchrones, diagnostic ; les trois backends sont conçus, Metal est implémenté | `t3dd_gpu`, `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` |
| `render-graph.md` | Déclaration des passes, barrières automatiques, aliasing des ressources transitoires, ordonnancement du calcul asynchrone, enregistrement parallèle, graphe inchangé quand rien ne change | `t3dd_render_graph` |
| `shaders-et-pipelines.md` | Deux langages de shader au choix, Slang et Rust, derrière une même forme intermédiaire ; ubershaders et spécialisation tardive, compilation de tous les pipelines au chargement, cache sur disque, compteur de compilations | `t3dd_shader` |
| `presentation.md` | Fenêtrage, entrées brutes lues au plus tard, late latching, frames en vol, limiteur de FPS, marqueurs de latence | `t3dd_platform`, `t3dd_input`, `t3dd_present` |

## Deux langages de shader (DEC-026)

Le brief imposait Slang. Le mainteneur admet deux langages, choisis par un réglage :

| Langage | Rôle | État |
|---------|------|------|
| Slang | langage des shaders du moteur (DEC-031), et choix par défaut d'un projet | mûr ; compile directement vers Metal, Vulkan et Direct3D |
| Rust | ouvert aux shaders d'un projet qui veut rester tout en Rust | l'outillage est expérimental et lié à une version précise du compilateur ; la sortie vers Metal passe par une conversion `[à vérifier en P2]` |

Ce que `shaders-et-pipelines.md` doit établir :

- les deux langages aboutissent à la **même forme intermédiaire** ; tout ce qui suit
  (réflexion des données attendues, spécialisation, pipelines, cache) est commun ;
- les **mêmes garanties** valent pour les deux : aucun pipeline compilé après le
  chargement (C-3), aucune explosion de variantes (D6) ;
- le choix est un **réglage** (règle n°4), par projet et par shader, lisible et
  modifiable par commande ;
- le chemin Rust est mesuré sur la machine de référence avant d'être promis : temps de
  compilation, qualité du code généré, couverture des fonctions du GPU ;
- si le chemin Rust ne tient pas ces garanties sur Metal, le design le dit et propose
  quoi faire : c'est un risque suivi (R-20).

## Frontières non Rust (DEC-042)

Parler à Metal, à Vulkan, à Direct3D ou au compilateur de shaders, c'est appeler du code
qui n'est pas du Rust : Rust y impose le mot `unsafe`. Les designs de P2 demandent donc,
section « Frontières non Rust », les crates-frontière dont ils ont besoin. Chacune
n'enveloppe qu'une bibliothèque, n'abrite aucune logique du moteur, et n'existe qu'une
fois inscrite par le mainteneur dans `tools/frontieres-autorisees.txt`. Tout le reste de
P2 est du Rust sûr.

## Défauts visés

| Défaut | Ce que P2 doit montrer |
|--------|------------------------|
| D3 | Le troisième étage du pipeline (GPU N-1) est en place ; la simulation n'attend pas le rendu. |
| D6 | Zéro compilation de pipeline après le chargement, compteur à l'appui. |
| D7 | L'API de la couche GPU n'est pas centrée sur le draw individuel : elle rend le rendu piloté par le GPU naturel. |
| D8 | Aucune transition ni barrière écrite à la main par l'auteur d'une passe. |
| D4 | Pas d'allocation par commande ni par soumission. |
| D15 | Entrées lues au plus tard, deux frames en vol au plus, pacing régulier. |
| D16 | Rien n'est soumis au GPU quand rien ne change. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-GPU-1, T-GPU-2, T-GPU-3, T-GPU-4, T-GPU-5, T-LAT-1, T-LAT-2, T-LAT-3, T-LAT-4, T-LAT-5, T-LAT-6 | T-GPU-6, T-GPU-7 |

Statut sur la machine de référence : Metal est mesuré ; Vulkan, D3D12, Reflex et
Anti-Lag 2 sont conçus sans être mesurés (DEC-047 et DEC-048). T-LAT-5 n'a pas
d'équivalent Apple : la latence se mesure par les marqueurs du moteur.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-3 zéro compilation de pipeline | `bench/pipelines-chargement` | compteur lu par commande |
| C-5 scène immobile, côté GPU | `bench/scene-immobile-gpu` | seuil proposé dans `render-graph.md` |
| C-6 régularité | `bench/pacing` | écart-type < 0,5 ms |
| C-7 latence entrée → affichage | `bench/latence` | protocole défini dans `presentation.md` |
| C-1, C-2, C-8 | — | toujours mesurés |

Exemple : `examples/p2-fenetre` — une fenêtre, un rendu bindless minimal, une caméra à
late latching, pilotable par commandes et lançable sans fenêtre.

P2 branche aussi les zones GPU de Tracy, définies en P0.

## Surface de commande minimale

- device et fenêtre : lister les adaptateurs, créer et fermer une fenêtre, changer de
  mode de présentation, régler le limiteur et le nombre de frames en vol ;
- pipelines : lister, lire le compteur de compilations, vider et préchauffer le cache ;
- render graph : lire le graphe compilé, les passes, les ressources, les durées de vie ;
- mesure : lire les temps CPU et GPU par passe, les marqueurs de latence ;
- capture : enregistrer l'image d'une frame dans un fichier ;
- entrées : injecter un événement d'entrée, pour les tests et les agents.

## Machine de référence

- La machine annonce Metal 4 ; le brief dit Metal 3 (DEC-049).
- Metal n'a pas de familles de files comme Vulkan : la traduction de « plusieurs files
  avec timelines » est à établir.
- Pas de mode de présentation nommé Mailbox : l'équivalent est à construire.
- Écran à fréquence variable et résolution native élevée : fixer résolution et fréquence
  dans chaque fiche de banc.

## Points d'attention tirés des specs

**Couche GPU d'Unreal**
- Dans Unreal, les transitions d'état sont à la charge de l'appelant, et Metal en masque
  l'essentiel : du code correct sur Metal peut être faux sur D3D12 ou Vulkan. Une API
  conçue sur Mac seul risque le même piège.
- Le backend Metal d'Unreal n'a qu'une file : pas de calcul asynchrone.
- Certaines lectures GPU vident tout le pipeline ; l'acquisition de l'image à présenter
  peut attendre sous verrou.
- Commandes polymorphes et allocations par soumission.

**Render graph**
- Le graphe d'Unreal est jeté et reconstruit à chaque frame, même scène immobile.
- Il ne réordonne pas les passes : il élimine, regroupe et fractionne les barrières dans
  l'ordre d'ajout.
- Sur Metal, aucun allocateur transitoire avec recouvrement mémoire, et aucun calcul
  asynchrone : la lecture le confirme.
- L'auteur d'une passe déclare encore beaucoup à la main. La détection d'un accès non
  déclaré est éteinte dès que l'exécution parallèle est active, donc par défaut.
- Chaque système réimplémente à la main son cache « rien n'a changé ».

**Shaders et pipelines**
- L'explosion vient du produit des familles de shaders par les axes de permutation.
- Quand un pipeline n'est pas prêt au moment du draw, la soumission attend : c'est la
  source principale des saccades.
- Le précache est de meilleur effort et peut rester sans effet.

**Présentation**
- Au moins trois frames de retard par défaut quand le GPU limite.
- L'entrée est lue une fois par frame, sans ré-échantillonnage ; la mise à jour tardive
  n'existe que pour la réalité virtuelle.
- La mesure de latence d'Unreal repose sur une technologie absente du Mac.
- Sur macOS, le clavier et la souris ordinaire sont vus une à deux frames plus tard ; la
  cadence de l'écran est supposée à 60 Hz ; une frame perdue faute d'image disponible
  n'est pas comptée.
- Bien fait chez Unreal, donc barre à dépasser : le limiteur attend avant le pompage des entrées.

## Déroulé

1. Relire les quatre specs ; lever les `[à vérifier]` qui pèsent sur un choix.
2. Vérifier dans la documentation Apple à jour chaque point marqué `[à vérifier en P2]`
   dans `docs/regles/03-techniques-de-pointe.md` et `08-machine-de-reference.md`.
3. Rédiger les quatre designs. `gpu.md` conçoit l'API pour les trois backends, même si
   seul Metal est implémenté.
4. Relecture de conformité, puis **STOP-design** pour chacun.
5. Après validation : implémenter par lots, mesurer, rédiger
   `docs/rapports/RAPPORT-P2.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les quatre designs portent `Statut : VALIDÉ`.
- [ ] C-3 est tenu par un test bloquant ; C-5, C-6 et C-7 sont mesurés et publiés.
- [ ] Les zones GPU apparaissent dans Tracy.
- [ ] L'exemple se pilote par commandes, avec et sans fenêtre.
- [ ] Le rapport liste ce qui n'a pas pu être mesuré sur la machine de référence.
