# Étude — L'éditeur d'un moteur de jeu et d'application 3D — partie 1/4
Index : [etude-editeur.md](../etude-editeur.md)

## 1. Ce que le mainteneur a décidé, et la question

Décisions qui encadrent le travail (lues dans `docs/specs/000-etudes/suivi/decisions.md`) :

- **DEC-148** : la machine du mainteneur n'est jamais une référence. L'éditeur tourne sur
  Windows, Linux et macOS, et se pilote sans changement depuis tous les matériels. Rien
  n'est supposé : mémoire unifiée, nombre d'écrans, échelle d'affichage, nombre de GPU.
- **DEC-142** : aucune fonction n'est absente. Un chemin sans matériel est écrit, bloqué et
  visible, avec sa raison.
- **DEC-177** : le moteur ne fait pas que du jeu (cinéma et vidéo, architecture et
  industrie, production virtuelle, réalité virtuelle et augmentée) ; il offre les outils des
  grandes applications 3D.
- **DEC-063, DEC-081** : l'éditeur naît en P3b, et grandit avec le moteur ; P8 l'achève. Il
  reprend la disposition et les composants de l'éditeur web du mainteneur.
- **DEC-143, DEC-145, DEC-188** : le travail en équipe passe par git ; la fusion par champ est
  calculée dès P1 ; un conflit se garde dans le fichier ; la session d'édition en direct est
  renvoyée à P8, sans rien en P1.
- **DEC-191, DEC-192** : l'interface en jeu est tranchée (arbre d'interface dans l'ECS, Taffy,
  Parley, deux chemins de texte, accessibilité dans le modèle). Cette étude ne la refait pas.
- **DEC-144** : la console et les outils de débogage sont des modules ; l'éditeur reçoit un
  visionneur de journal visuel à nous.
- **DEC-181 à DEC-184** : temps rationnel, image par image, séquenceur en P6e, un conseil en
  brevets relit le séquenceur avant les designs de P2 et P6e.
- **DEC-135** : les modèles d'IA sont un outil d'éditeur seulement, hors du jeu livré (P8c).
- **Règles 3 et 4** : toute action de l'éditeur est une commande enregistrée, pilotable par
  terminal, MCP et UTCP ; rien n'est en dur.

**Question que l'étude tranche.** Quelle architecture d'éditeur, quels outils de base et de
création, quelles garanties de performance et quelle ouverture aux extensions et à l'IA font de
nous le meilleur éditeur, sans ajouter un seul chemin qui échappe aux commandes, et sans
dépendre d'un brevet actif ou d'une licence hors liste blanche ?

**Ce que P1 offre déjà** (lu dans les designs, en lecture seule) :

- `commandes.md` : un historique d'annulation générique au socle, une entrée par pas avec les
  clés touchées (annulation sélective), la fusion des gestes (`absorb`), un lot atomique en un
  seul pas, un historique joint quand un lot touche deux documents, des travaux longs annulables
  avec progression, un essai à blanc, des classes d'effet par commande. **source** (design,
  §3.7.2, §3.8.1, §3.8.2).
- `ecs.md` : une réflexion statique par type (`TypeDesc`, `FieldDesc` avec documentation,
  bornes, unités), valeur par défaut décrite par la réflexion, instanciation depuis un modèle.
  **source** (§3.14).
- `scene.md` : identités stables, compositions (instance, variante, surcharge champ par champ,
  surcharges orphelines gardées et listées), détacher une instance comme un pas d'annulation,
  fusion à trois voies, un document / un écrivain / plusieurs pistes (§3.15). **source**.

Ces trois blocs couvrent déjà l'essentiel de l'annulation, de l'inspecteur et des préfabriqués.
L'étude cherche ce qu'il manque autour d'eux.

---

