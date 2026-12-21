# Étude — l'audio d'un moteur : état de l'art et recommandations (DEC-150, vague 3) — partie 1/4
Index : [etude-audio.md](002-etudes-etude-audio.md)

## 1. Ce que le mainteneur a décidé, et la question

**Décidé.**

- Le but : un son d'un réalisme extrême, sans jamais faire perdre une image à 120 images par seconde,
  avec la latence la plus faible, et des sources pour chaque choix (consigne de cette étude).
- DEC-023 posait kira ; DEC-064 l'a remis en jeu (kira dépend de `triple_buffer`, licence MPL-2.0, refusée par
  DEC-061) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` doit instruire « une exception nommée » ou « un mixage écrit sur `cpal` ». DEC-167 ajoute que
  le décodeur `symphonia` est MPL-2.0 et refusé.
- DEC-023 écartait « l'acoustique calculée depuis la géométrie ». Le but actuel (« réalisme extrême ») et DEC-142 changent la portée : la propagation est une fonction à écrire,
  bloquée seulement là où le matériel manque `[inférence]`.
- DEC-148 : toutes les plateformes à égalité ; DEC-142 : chemins écrits, bloqués et visibles ;
  DEC-173 : chaque chantier dit quelles tâches ont une version GPU ; DEC-101 : chaque fonction est un module ;
  DEC-136 : tout est multijoueur par défaut ; DEC-180 : visages par visèmes cuits ; DEC-181 : cadence rationnelle, code temporel, horloge
  dirigée de l'extérieur, extraction à un instant arbitraire.
- Les designs de P1 prévoient déjà la place du fil audio : une classe de fil qui « occupe un cœur pendant la
  frame » sans prendre de tâches (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.19) ; la politique de contrainte de
  temps et le groupe de travail du système sont « hors de P1 : `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` fera le dossier »
  (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, tableau des recherches d'`unsafe`) ; `frame.effects.late_max_ms` vaut 100 ms par défaut
  (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, réglages) `[source : lecture des designs]`.

**La question que tranche l'étude.** Quelle est la meilleure combinaison connue pour un moteur audio qui
(1) ne bloque jamais la frame, (2) a la plus faible latence permise par chaque matériel, (3) rend le son
le plus réaliste possible (spatial, propagation, milliers de voix), (4) tient sur toutes les plateformes, et
(5) n'emploie que des sources à licence admise ?

---

