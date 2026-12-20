# 209 — `essai-repos-service`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : neuf (2026-11-30, correctif ; core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 206) : l'essai service_only_loop

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `essai-repos-service`
- **Contenu** : **neuf (2026-11-30, correctif ; `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 206)** : l'essai `service_only_loop_sleeps_at_rest` rougissait au hasard sur une machine très chargée (environ une fois sur dix, après toute sa patience) : il juge maintenant le repos sur la boucle seule, en vidant lui-même le journal avant de demander si un anneau attend ; ce qu'il garde ne change pas (une boucle au repos ne tourne pas à vide) ; **écrit le 2026-11-30** (`38f82eda`, parti de `b8443e91` : dix lignes dans le seul corps de l'essai ; la faute posée exprès, une boucle qui tourne à vide, est vue en 0,25 s ; vingt lancements du fichier d'essais sur vingt passent, dont dix pendant une compilation du moteur) ; restent la relecture complète, la conformité et le contrôle complet ; **premier tour de relecture rendu** (non propre : une autre porte ouverte par le vidage, un commentaire faux), **corrigé** (`8ba0c3f0` : l'essai prend lui-même le réveil du journal, `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 240 (a) ; le fichier 50 fois et l'essai seul 50 fois sous forte charge, sans échec) ; **second tour de relecture propre** (rien à changer) ; `develop` repris (`0b7ee159` : l'essai seul 200 fois et la suite de l'hôte 30 fois, sans un échec) ; **conformité finale : conforme** ; `develop` repris (`3034f280`) ; **contrôle complet passé** (17 étapes) ; **fusionné le 2026-11-30 (`d5cd614b`)**
- **Fichiers possédés** : `crates/t3dd_engine/tests/l7a_host.rs` (le seul corps de `service_only_loop_sleeps_at_rest`)
- **Dépend de** : rien
- **Critère de fin** : `tools/check.sh` ; l'essai passe dix fois de suite sous la charge où il échouait
- **Tests et bancs portés** : `service_only_loop_sleeps_at_rest`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
