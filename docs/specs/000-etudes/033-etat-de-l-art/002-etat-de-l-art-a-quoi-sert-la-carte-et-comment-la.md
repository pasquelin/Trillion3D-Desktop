# État de l'art : la carte du tour de recherche (DEC-150) — partie 1/4
Index : [etat-de-l-art.md](001-etat-de-l-art.md)

## 1. À quoi sert la carte, et comment la lire

**À quoi elle sert.** Le mainteneur veut savoir, pour chaque fonctionnalité du moteur, ce qui
se fait de mieux. La cible est 120 images par seconde avec une image réaliste, sur toutes les
plateformes et tous les matériels à égalité (DEC-148). La carte donne, en une ligne par sujet,
la technique retenue, où elle est inscrite, d'où elle vient, quel chantier la construit et quel
banc dira si elle gagne.

**Les colonnes.**

| Colonne | Ce qu'elle dit |
|---------|----------------|
| Sujet | la fonctionnalité du moteur |
| Meilleure technique retenue | la technique choisie, en mots simples |
| Id | l'identifiant dans la règle 03 (par exemple `T-GPU-9`) ; une plage (`T-CPU-17 à 24`) regroupe des lignes voisines ; « hors règle 03 » dit que l'étude n'a pas d'identifiant (voir « Incohérences relevées ») |
| Chantier | le chantier du plan qui l'écrit (P1, P2, P3…) |
| Banc | la mesure qui dira si la technique gagne ; `prep-…` est un banc de préparation proposé, `bench/…` un banc de chantier ; `B-…` ou `B#` renvoie à la liste de l'étude |
| État | voir ci-dessous |

**Les trois états.**

- **conçue, à mesurer** : la technique est écrite dans la règle 03, aucun chiffre n'est encore
  une mesure faite chez nous. C'est le cas de presque tout. Ce que la machine de mesure du
  moment (un MacBook Pro M2 Max, Metal) ne peut pas exécuter reste « conçu sans être mesuré »
  jusqu'à une machine qui le porte (DEC-142, DEC-148).
- **mesurée** : un résultat versé existe dans `bench/resultats/`. Aujourd'hui, seulement les
  premiers bancs de P1 (maths, mémoire, ECS, formats de scène et de réglages, commandes). Un
  chiffre d'une plateforme ne vaut pas pour une autre.
- **en attente de lecture de brevets** : un brevet « non tranché » touche la technique ;
  elle s'écrit, ou elle s'allume, seulement après la lecture d'un conseil en brevets
  (section 4). Ces études ne sont pas un avis juridique.

**Ce qu'il ne faut pas croire.** Aucun chiffre de ces études n'est une mesure de notre moteur :
ce sont des chiffres d'autres machines, avec leur source. Les études marquent chaque phrase
« source », « inférence » ou « non vérifié » ; la carte renvoie à elles et ne les remplace pas.

**Les études citées** (sigles de la colonne « Source », toutes dans `docs/references/`) :

| Sigle | Étude | Sigle | Étude |
|-------|-------|-------|-------|
| SOCLE | `etude-p1-socle-memoire.md` | PHY | `etude-physique.md` |
| ORDO | `etude-p1-ordonnanceur-frame.md` | ANI | `etude-animation.md` |
| ECS | `etude-p1-ecs.md` | AUD | `etude-audio.md` |
| PIL | `etude-p1-commandes-reglages-scene.md` | IHM | `etude-interface-jeu.md` |
| GPU | `etude-gpu-shaders.md` | PNJ | `etude-pnj-navigation.md` |
| AFF | `etude-affichage-latence.md` | MON | `etude-monde-ouvert.md` |
| MAT | `etude-matieres-eclairage.md` | EFX | `etude-effets-visuels.md` |
| OMB | `etude-ombres.md` | JEU | `etude-code-de-jeu.md` |
| IMG | `etude-image-temporelle.md` | EDI | `etude-editeur.md` |
| AST | `etude-assets-streaming.md` | HJ | `etude-usages-hors-jeu.md` |
| BRE | `etude-brevets-rendu.md` | WEB | `etude-export-web.md` |
| BRL | `etude-brevets-lumiere.md` | RND | `etude-rendu.md` |
| MJ | `etude-multijoueur.md` | DBG | `etude-debug.md` |
| EQP | `etude-equipe.md` | IA | `etude-modeles-ia.md` |

Le chiffre après le sigle est le paragraphe de l'étude, tel que la règle 03 le cite
(`ECS R2` = recommandation 2 ; `PNJ 10.5` = paragraphe 10.5).

---

