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

### Ce qui reste

- L'étape `sealed-draw` sur la vraie carte, puis une passe du banc et sa ligne de base.
- L'événement `render.view_latched_after_off` : il attend l'ensemble de verrou de `present` (P-R2).
- Les historiques qui n'avancent pas (R-R1) : le graphe les avance encore à chaque image. Rien ne les lit encore.
- Les temps de la carte de `render.stats.read` et de `render.view.get` (#179).
- La visibilité de chaque instance par vue : elle vient avec les bits de `rendu-occlusion`.
- `render.policy.measure`, avec les bancs de chemins.
- Sous une API qui garde la disposition des images (Vulkan, Direct3D 12) : une passe qui lit l'image d'une vue
  éteinte part d'une disposition fausse (`t3dd_render_graph`, `compile/cuts.rs`). Metal n'est pas touché. Le rendu
  l'évite dans ses passes ; la passe finale de `present` le demandera au graphe.
