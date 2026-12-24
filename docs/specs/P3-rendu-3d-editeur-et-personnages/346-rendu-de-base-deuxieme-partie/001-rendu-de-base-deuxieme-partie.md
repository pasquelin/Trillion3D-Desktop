# 346 — `rendu-L2`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : rendu de base, suite


## Rapport

### Ce qui est fait

| Promesse (spec du rendu, partie 011) | Avant le lot | Maintenant |
|---|---|---|
| une vue immobile n'enregistre aucune passe (§3.17) | en partie : empreintes et passes gardées | fait : chaque vue a son interrupteur |
| le groupe opaque à deux faces (§3.13) | absent : une face perdue, comptée | fait |
| le tri par comptage, l'encodage des dessins par le noyau commun (§3.13) | absent | fait |
| la répartition des paquets par somme préfixe (§3.10) | absente : un groupe de fils par instance | fait |
| le cône de faces arrière, la taille des paquets (§3.10) | absents | fait, un réglage chacun |
| la table `RenderPolicy` | en partie : le mot `unmeasured` dans `render.status` | fait : quatre lignes, `unmeasured` |
| neuf commandes (§9) | absentes | fait ; deux ont changé de nom |
| le banc `bench/rendu-1m-instances` | absent | écrit, jamais lancé |

- Les deux noms : `render.mesh.create` et `render.mesh.destroy`. La partie 008 dit pourquoi.
- La page d'aide `docs/help/en/rendering/render.md` décrit les commandes et les deux réglages.
- Les sources de chaque méthode sont dans la partie 004, §3.10 (DEC-313).

### Comment c'est prouvé

- Sans carte : `src/module/switch_tests.rs`, `src/module/command_tests.rs` et les essais de chaque fichier.
- Sur la carte : `src/module/sealed_tests/`, étape `sealed-draw`. Une personne la lance sur un Mac.
- La partie 009 (§12) nomme les essais du lot.
- GitHub a compilé et essayé la tête du code, `1a8ca4a0c`, sur macOS et sur Linux : tout passe.
- Les vingt-trois essais du lot qui tournent sans carte ont été vus rouges, chacun avec sa faute.
- `slangc` compile tous les shaders, et les fichiers générés sont ceux de l'outil. La carte louée par GitHub est
  trop ancienne pour `sealed-draw` : les essais sur la carte n'ont donc pas encore tourné.
- Le banc compile, ses propres essais passent. Il n'a pas été lancé.

### Ce que la relecture a corrigé

| Défaut | Correction |
|---|---|
| au-delà de 32 bits, la somme des paquets candidats faisait lire des paquets hors du maillage | l'image ne dessine aucun paquet et le dit (partie 004, §3.10) |
| un nom de maillage sans place demandait toujours plus de mémoire, à chaque service | un nom demande une place, et attend le délai d'un refus de mémoire |
| un envoi demandé pendant une image pouvait faire rejouer les copies d'une image d'avant | la tête de l'image décide seule de ce qu'elle envoie |
| `render.instance.get` répondait pour une entité détruite dont une autre a pris l'indice en attente | la génération est comparée |
| `render.instance.list` gardait la scène longtemps : une image pouvait la manquer | des prêts courts ; l'écriture vient après |
| `render.mesh.create` ne relançait pas un maillage en échec | la même forme demandée à nouveau, ou détruite puis créée, se construit à nouveau ; `register_mesh` de la même forme ne change rien |
| l'essai des pages d'instances ne vérifiait pas le filtre par calques | il demande un calque plein et un calque vide |
| le banc pouvait compter des images de chauffe | un seul fil écrit le compte des images |

### Ce qui reste

- L'étape `sealed-draw` sur la vraie carte, avec les fautes des essais qui y tournent.
- Une passe du banc et sa ligne de base. Le critère de fin de la partie 011 les demande.
- L'événement `render.view_latched_after_off` : il attend l'ensemble de verrou de `present` (P-R2).
- Les historiques qui n'avancent pas (R-R1) : le graphe les avance encore à chaque image. Rien ne les lit encore.
- Les temps de la carte de `render.stats.read` et de `render.view.get` (#179).
- La visibilité de chaque instance par vue : elle vient avec les bits de `rendu-occlusion`.
- `render.policy.measure`, avec les bancs de chemins.
- `render.mesh.create` accepte une forme impossible, un rayon nul par exemple. L'échec vient après, par
  `render.mesh_failed` et par l'état du maillage.
- L'élimination commune à deux vues traite aussi celle qui est immobile, quand l'autre dessine.
- Sous une API qui garde la disposition des images (Vulkan, Direct3D 12) : une passe qui lit l'image d'une vue
  éteinte part d'une disposition fausse (`t3dd_render_graph`, `compile/cuts.rs`). Metal n'est pas touché. Le rendu
  l'évite dans ses passes ; la passe finale de `present` le demandera au graphe.
