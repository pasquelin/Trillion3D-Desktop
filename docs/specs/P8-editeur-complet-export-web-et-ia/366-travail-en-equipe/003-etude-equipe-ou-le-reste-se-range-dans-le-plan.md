# Étude : le travail en équipe sur un projet Trillion3D Desktop — partie 2/2
Index : [etude-equipe.md](001-etude-equipe.md)

## 5. Où le reste se range dans le plan

| Sujet | Chantier | Document | Notes |
|---|---|---|---|
| Fusion, diff sémantique, `project.validate`, découpage par zone, `.gitignore` et `.gitattributes` générés, écriture canonique vérifiée | **P1** | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | §4 |
| Identité d'asset indépendante du chemin ; accompagnement ; `asset.move` | **P4** | `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` | demande à adresser avant la fin de P1 |
| LFS par défaut, `lockable`, `asset.lock*` ; cuit adressé par contenu, cache partagé, CI qui le remplit | **P4** | `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` | git + LFS d'abord |
| Interface « fournisseur de versions », module `versions` | **P3b** (interface), **P8** (autres fournisseurs) | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | commandes `vcs.*` |
| Pastilles, panneau « Changements », trois boutons, rechargement après changement du disque | **P3b** | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | appelle le `git` du système ; chaque geste est une commande |
| Panneau « Conflits » (trois voies, aperçu 3D), historique d'un objet | **P8** | `editeur-complet.md` | utilise l'algorithme de P1 |
| Présence, session en direct, fin de session en commit | **P8** | `editeur-complet.md` | réutiliser le flux de commandes et le serveur qui fait foi (DEC-136) |
| Hôte `t3dd serve` sans fenêtre, aperçus de CI | **P8** (sessions), **P9b** (serveur sans fenêtre) | brief P9b | authentification à concevoir |
| Aperçus d'images de scène dans les demandes de fusion | **P8**, après le rendu | `editeur-complet.md` | dépend du rendu sans fenêtre |
| Documentation d'usage de l'équipe, en anglais | tous | `docs/help/` | page « Working in a team » dès P3b |

---

## 6. Les bancs de préparation à écrire avant de choisir

Sur la machine de référence (MacBook Pro M2 Max) seulement.

1. **Fusion par pilote contre git seul** : étendre Q-SC5 (1 000 essais par disposition) avec le pilote ; mesurer conflits sur « champs voisins » et fusions fausses (cible 0).
2. **Variante (a)** : git fusionne-t-il des champs séparés par une ligne inchangée ? Tranche entre (a) et (b) de §3.3.
3. **10 000 fusions au hasard** du pilote comparées à un résultat calculé à la main.
4. **Diff sémantique** : coût de `scene.diff` sur deux grosses scènes (déplacements et renommages inclus).
5. **Migration paresseuse** : taille du commit et nombre de conflits d'une migration paresseuse contre une migration totale.
6. **Cache de cuisson partagé** : taux de réussite et temps gagné pour une équipe simulée (à mesurer en P4).

---

## 7. Ce qui n'est pas vérifié

- Le comportement exact de git quand deux modifications sont séparées par une seule ligne inchangée (variante (a)).
- La documentation officielle de l'app de référence sur les verrous sous OFPA avec Perforce, et l'état actuel du greffon git d'de l'app de référence : ce qui précède vient de forums et de vendeurs.
- Multi-User Editing : seulement des résumés ; le comportement de l'hôte en fin de session est un témoignage de forum ; la présence et les verrous d'objets ne sont pas lus.
- L'article original de Figma, lu par des résumés qui divergent sur les égalités.
- Lore : la date d'annonce, le lien avec l'app de référence, ses verrous et sa fusion (la page officielle n'en parle pas).
- Anchorpoint, Diversion, Assembla, Perforce : tous les chiffres et comparaisons sont des arguments de vendeurs ; aucune mesure indépendante trouvée.
- `gix` : état courant de `status`, `push` et de la fusion de commits ; licence non lue. `libgit2` : licence citée de mémoire.
- La convention `Co-authored-by` : connue, non relue ici.
- Les `.meta` d'Unity et le cache de données dérivées partagé de l'app de référence : connaissance générale.
- Les besoins réels des artistes et designers : aucune étude indépendante, c'est ma synthèse des produits.
- Les noms et numéros de design de la partie 4 ont été relus le 2026-11-18 ; une section peut bouger aux amendements.

---

## 8. Questions pour le mainteneur

À poser en questionnaire (DEC-088). Ma recommandation est en premier.

1. **La fusion champ par champ des scènes (`scene.merge`) : en P1 ou en P8 ?** **Recommandation : l'algorithme et la commande en P1, l'écran de résolution en P8.** L'algorithme ne dépend que du format ; en P8, l'équipe resterait des mois avec 100 % de conflits sur « champs voisins ». Coût : un lot de plus en P1 (et un amendement de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et de la liste des verbes de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`). Alternative : tout en P8, dépôt inchangé.
2. **Un projet neuf crée-t-il lui-même `.gitignore`, `.gitattributes` et installe-t-il le pilote ?** **Recommandation : oui**, comme Godot ; sans cela, des caches finissent dans git et ne s'enlèvent pas proprement.
3. **Git LFS par défaut pour les fichiers lourds, avec verrous sur eux seulement ?** **Recommandation : oui**, liste de types réglable ; jamais de verrou sur du texte, pour ne pas freiner l'équipe.
4. **Identité d'un asset : fichier d'accompagnement à côté de l'asset, ou index central ?** **Recommandation : fichier d'accompagnement** (se déplace avec l'asset, fusionne comme du texte) ; à confirmer par l'architecte de P4, mais le choix de lier par identité plutôt que par chemin se prend avant que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ne fige les liens.
5. **Git par le programme `git` du système, ou par une bibliothèque ?** **Recommandation : le programme du système**, derrière une interface « fournisseur de versions » qui laisse la place à Perforce, Diversion ou Lore.
6. **La session en direct à plusieurs : en P8, par un hôte qui ordonne les commandes, terminée par un commit ordinaire ?** **Recommandation : oui, et rien en P1** ; la sécurité de l'hôte se conçoit avec P8.

---

## 9. Sources

Les liens sont dans le texte, à côté de chaque affirmation. Pages consultées le 2026-11-18.

Dépôt : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.4, §3.8, §3.9, §3.10, §3.13, §9, §12), `reglages.md` (§3.11), `core.md` (§3.6, §9), `commandes.md` (§9.3), `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, « Choix du mainteneur » des specs (DEC-088, 101, 132, 136, 137, 141), `P4-assets.md`, `P8-editeur.md`, `docs/regles/08-machine-de-reference.md`, `docs/specs/000-etudes/004-core-modele-objet/etude-reference.md` §4.9.
