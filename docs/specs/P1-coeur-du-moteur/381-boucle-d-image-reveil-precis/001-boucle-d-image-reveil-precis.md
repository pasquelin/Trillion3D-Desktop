# 381 — `frame-attente-precise`

- **Famille** : P1
- **État** : EN COURS : l'attente est écrite, le défaut attend la mesure de la spec 380
- **Ce que c'est** : Boucle d'image : réveil à l'instant juste

## Contenu

[`frame-attente-precise`](../../P1-coeur-du-moteur/002-boucle-d-image) (inscrit le 2026-12-19, choix du mainteneur) — le réveil précis du conducteur (`002-boucle-d-image/002-architecture-conducteur-et-lots.md` A22.7, `014-decoupage-en-lots.md`), après `frame-attente-mesure`

## Ce qui est écrit

- `frame.wait.method = strict_timer`, sous les systèmes d'Apple : `StrictTimerWaiter`
  (`crates/t3dd_frame/src/conductor/strict_timer.rs`). Le conducteur dort sur une file d'événements du noyau. Une
  minuterie demandée sans marge (`NOTE_CRITICAL`) le réveille à l'échéance ; un événement le réveille avant.
- Aucun `unsafe` : la crate `nix` donne ces appels en fonctions sûres. Aucun thread de plus, aucune attente active.
- Un réveil appelle le système seulement si le conducteur dort. Au repos, la minuterie restée posée est retirée :
  elle ne réveille jamais une boucle immobile.
- Ailleurs, la méthode est refusée (`frame.wait_method_unavailable`), jamais remplacée en silence.
- Le défaut ne change pas : `park` sous macOS. La mesure de la spec 380 le décidera.
- Deux essais jugent le budget de A22.6 au calme, à l'étape `frame-realtime` :
  `conductor_wake_within_budget_1_to_33_ms` et `conductor_wake_never_drifts`.

## Ce qui reste

1. Lance la mesure de la spec 380 sur un Mac au calme.
2. Si W6 tient le budget au moindre coût, écris `strict_timer` dans la règle de `frame.wait.method` pour macOS.
3. Lance l'étape `frame-realtime` au calme. Écris le rapport.

## Rapport

Écrit le 2026-12-31. La spec n'est pas finie : le choix du défaut attend la mesure du Mac.

- L'attente `strict_timer` est écrite, documentée et réglable. Le défaut reste `park`.
- Deux fautes mises exprès sont vues rouges sous macOS (passage 52961875963, archive) : une minuterie laissée posée réveille
  une attente sans échéance ; une attente qui ne dort pas sur sa file rate son réveil.
- La relecture a trouvé un vrai défaut, corrigé : une minuterie refusée par le noyau faisait tourner le conducteur
  sans dormir. Il se repose maintenant entre deux essais ; un essai le garde.
- Sur la machine macOS virtuelle (spec 380), la même minuterie stricte a un p99 de 10,5 ms au pire, contre 160 ms
  pour l'attente actuelle. Elle n'y tient pas le budget de 250 µs. Ce chiffre ne choisit pas le défaut.
- Le budget et l'absence de dérive ne sont pas mesurés sur le Mac.
