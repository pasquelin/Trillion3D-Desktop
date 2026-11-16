# Plan d'action

> Comment on va du dépôt préparé au moteur. Ce plan applique `docs/00-brief.md` et les
> décisions de `docs/plan/decisions.md`. L'état courant est dans `docs/plan/ETAT.md`.

## Ligne de conduite

Douze principes. Ils tranchent quand un cas n'est pas prévu.

1. **Unreal est une base d'étude et un point de comparaison, rien d'autre.** Tout agent
   peut le lire pour comprendre. Rien n'en sort : ni code, ni structure, ni nom. Le
   moteur a ses propres noms, partout.
2. **Trillion3D sert au web et donne des notions.** Il est la cible de l'export web, et
   ses leçons servent : difficultés déjà rencontrées, niveaux de rendu, style
   d'interface, vocabulaire d'actions. Il n'est jamais un plafond : le natif est bien
   plus puissant, et on ne bride qu'à l'export.
3. **Rien ne se code avant validation.** Spec, puis design, puis STOP, puis code. Un
   agent s'arrête aux portes ; il ne les franchit pas.
4. **Un chantier à la fois.** On ne commence pas le suivant sans accord sur le rapport du
   précédent.
5. **Jamais pareil qu'Unreal, mieux dans tous les cas.** Chaque design répond aux seize défauts,
   dépasse ce qu'Unreal fait bien, et dit par quelle mesure on le constatera.
6. **Tout se mesure.** Un critère a un banc, une commande, un commit. Un chiffre non
   reproductible ne compte pas.
7. **On dit ce qui est vrai.** Non mesuré, manqué, non vérifiable ici : ces mots
   s'écrivent tels quels.
8. **Tout est pilotable.** Une action sans commande est un défaut, au même titre qu'une
   allocation dans une boucle chaude.
9. **Tout est réglable.** Rien n'est en dur : chaque valeur a un défaut et se modifie.
10. **Tout est en Rust, et du Rust propre.** Ni script visuel, ni C++, y compris pour les
    jeux ; seuls les shaders peuvent s'écrire en Slang. Aucun `unsafe`, rien qui
    contourne le compilateur.
11. **Rien ne se recalcule quand rien ne change, rien ne bloque une frame.**
12. **Le doute remonte.** Un design incomplet, une spec incertaine, un critère hors
    d'atteinte : on s'arrête et on le dit, on ne contourne pas.

## Les chantiers

Treize chantiers. Les numéros P0 à P10 sont ceux du brief ; P6b et P8b ont été ajoutés
par le mainteneur (DEC-022, DEC-020).

| # | Chantier | Specs d'entrée | Designs à valider | Critères propres | Brief |
|:---:|----------|:---:|:---:|------------------|-------|
| P0 | Squelette du workspace | 1 | 1 (remis avec le rapport) | C-1 | `P0-squelette.md` |
| P1 | Cœur : mémoire, ordonnanceur, ECS, frame, commandes, réglages | 5 | 6 | C-2, C-4, C-5 (CPU), C-8, C-9 | `P1-coeur.md` |
| P2 | Couche GPU, render graph, pipelines, présentation | 4 | 4 | C-3, C-5 (GPU), C-6, C-7 | `P2-gpu-et-presentation.md` |
| P3 | Renderer piloté par le GPU, niveaux de rendu | 3 | 4 | C-S1, CMP-1, CMP-2 | `P3-renderer.md` |
| P4 | Pipeline d'assets | 2 | 2 | C-S2 | `P4-assets.md` |
| P5 | Physique | 1 | 1 | C-4, CMP-1 | `P5-physique.md` |
| P6 | Monde | 1 | 1 | CMP-3 | `P6-monde.md` |
| P6b | Animation, audio, interface en jeu | 3 | 3 | coût par personnage, retard du son, C-5 (interface) | `P6b-animation-audio-interface.md` |
| P7 | Code de jeu en Rust, application native | 1 | 2 | délai d'itération, durée de build, démarrage | `P7-code-de-jeu.md` |
| P8 | Éditeur | 1, plus celle du pilotage | 2 | C-5 (éditeur), survie au crash | `P8-editeur.md` |
| P8b | Export web par Trillion3D | référence Trillion3D | 1 | le jeu exporté démarre, couverture de l'export | `P8b-export-web.md` |
| P9 | Réseau | 1 | 1 | coût serveur, bande passante | `P9-reseau.md` |
| P10 | Rendu avancé | 4 | 4 | CMP-2, C-5 | `P10-rendu-avance.md` |

Trente-deux designs à valider en tout, chacun avec sa porte STOP.

## Dépendances

```
P0 ─► P1 ─► P2 ─► P3 ─► P4 ─► P5 ─► P6 ─► P6b ─► P7 ─► P8 ─► P8b ─► P9 ─► P10
```

| Chantier | S'appuie en plus sur |
|----------|----------------------|
| tous | P1 : ECS, tâches, commandes, réglages |
| P5 | P1 : ordonnanceur, pas fixe |
| P6 | P1 (`f64` prévu), P3, P4 |
| P6b | P3 (rendu), P4 (assets), P5 (ragdoll) |
| P7 | P0 (itération), P1, P4 (cook) |
| P8 | P2 (device partagé), P6b (interface) |
| P8b | P4, P6, P6b, P7 |
| P10 | P3 (meshlets, visibility buffer), P4 |

L'ordre est séquentiel : jamais deux chantiers enchaînés sans validation. À l'intérieur
d'un chantier, en revanche, beaucoup se parallélise.

Ce qu'un chantier doit préparer pour un chantier ultérieur :

| En | On prépare | Pour |
|----|------------|------|
| P0 | l'API des zones GPU de Tracy ; le contrat de rechargement à chaud | P2 ; P7 |
| P1 | réplication et positions `f64` dans l'ECS ; les registres de commandes et de réglages | P9, P6 ; tous |
| P2 | l'API de la couche GPU pour trois backends ; le build d'Unreal et les scènes de comparaison | P3 |
| P3 | le format de meshlet et le contenu du visibility buffer ; les niveaux de rendu | P10 ; tous les chantiers de rendu |
| P4 | la conservation des sources triangulées | P8b |
| P5 | le déterminisme et le retour en arrière | P9 |
| P6b | un modèle d'interface convertible vers le web | P8b |

## Le déroulé d'un chantier

Identique pour tous, sauf P0 (pas de porte design avant le code).

| Étape | Qui | Sortie | Porte |
|-------|-----|--------|-------|
| 1. Relire les specs et les références Trillion3D, lever les `[à vérifier]` décisifs | lecteur-spec | specs et références amendées | — |
| 2. Rédiger les designs | architecte | designs `BROUILLON` | — |
| 3. Relire | conformité | designs `SOUMIS` | — |
| 4. Valider | **mainteneur** | designs `VALIDÉ` | **STOP-design** |
| 5. Implémenter par lots | implémenteurs, en parallèle | code, tests, exemple | — |
| 6. Relire le code | conformité | lots fusionnés | — |
| 7. Mesurer | mesures, un banc à la fois | résultats JSON | — |
| 8. Rapporter | mesures | `RAPPORT-P#.md` | — |
| 9. Valider | **mainteneur** | accord | **STOP-chantier** |

Détail des rôles et consignes de lancement : `docs/agents/README.md`.

## Ce qui se parallélise

| Travail | Parallèle ? | Condition |
|---------|:---:|-----------|
| Relecture de plusieurs specs | oui | une spec par agent |
| Rédaction de plusieurs designs d'un chantier | oui | un design par agent ; valider d'abord ceux dont les autres dépendent |
| Implémentation de plusieurs lots | oui | lots disjoints en fichiers, un lot par branche |
| Bancs | **non** | un seul à la fois sur la machine |
| Deux chantiers | **non** | interdit par le brief |

## État de départ

La préparation a livré, sans une ligne de logique :

| Livré | Où |
|-------|-----|
| Le brief, ses amendements, les décisions et questions ouvertes | `docs/00-brief.md`, `docs/plan/decisions.md` |
| Les règles : cycle, défauts, techniques, stack, critères, lecture, conventions et code propre, machine, pilotage, réglages, Trillion3D | `docs/regles/` |
| Les gabarits : spec, design, rapport, banc | `docs/gabarits/` |
| 27 specs de lecture d'Unreal, au statut BROUILLON | `docs/specs/` |
| 9 études de Trillion3D | `docs/references/` |
| Un brief par chantier | `docs/plan/P#-….md` |
| Les rôles d'agents et leurs consignes | `docs/agents/`, `AGENTS.md`, `CLAUDE.md`, `.claude/` |
| Le workspace : 56 crates vides, profils, stack, CI, licences | `Cargo.toml`, `crates/`, `.github/`, `deny.toml` |
| Le contrôle de conformité et les générateurs | `tools/` |

Aucun design n'existe : `docs/design/` attend les architectes.

## Prochaines actions

Le mainteneur a tranché toutes les questions de démarrage et confirmé les choix de
préparation. Le premier commit est fait, le dépôt privé existe. Il reste, dans l'ordre :

1. **Lancer P0** : `docs/plan/P0-squelette.md`. Quatre tâches indépendantes peuvent partir
   en parallèle. Fin : `RAPPORT-P0.md`, puis STOP.
2. **Lancer les designs de P1** : `docs/plan/P1-coeur.md`. Commencer par `core.md`,
   `commandes.md` et `reglages.md`. Fin : six designs soumis, puis STOP. C'est la porte
   que le brief désigne comme première tâche.
3. Après validation : implémentation de P1 par lots, mesures, `RAPPORT-P1.md`, STOP.
4. Pendant P2 : un agent prépare les scènes de comparaison avec Unreal, que le
   mainteneur lance (DEC-050).
5. En arrivant à P6b : décider de la place des particules, de la navigation, du
   séquenceur, du terrain et de la végétation (O-3).

## Ce que ce plan ne dit pas

- **Aucune date.** Le rythme dépend des validations du mainteneur ; le plan fixe l'ordre
  et les portes, pas un calendrier.
- **Aucun découpage en lots.** Il appartient à chaque design.
- **Aucune architecture.** Les briefs de chantier donnent les designs attendus et les
  crates provisoires ; l'architecture se décide dans les designs, puis se valide.

## Tenir le plan à jour

| Événement | Fichier à mettre à jour |
|-----------|-------------------------|
| Une étape se termine | `ETAT.md` |
| Le mainteneur décide | `decisions.md`, et le brief ou la règle concernés |
| Un risque apparaît ou se lève | `risques.md` |
| Une spec est amendée | la spec, puis `tools/gen-index-specs.sh` |
| Une étude de Trillion3D est complétée | la référence dans `docs/references/` |
| Un design change le découpage en crates | `tools/crates.tsv`, puis `tools/gen-squelette.sh` et `tools/gen-carte-crates.sh` |
