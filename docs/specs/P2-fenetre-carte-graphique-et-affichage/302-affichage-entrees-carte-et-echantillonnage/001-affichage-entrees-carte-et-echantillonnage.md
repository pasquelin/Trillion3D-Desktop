# 302 — `entrees-L2`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : — ; contrat des modules : l'heure au point de service : ctx.clock() (core.md amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `entrees-L2`
- **Design** : `presentation.md` §14 (carte et échantillonnage)
- **Fichiers accordés en plus de la ligne du design** : — ; **contrat des modules** : l'heure au point de service : `ctx.clock()` (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 134, `presentation.md` amendement [`007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees`](../011-affichage-a-l-ecran-et-latence/amendements/007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees.md) point 2), que `core-L6` donne ; ne dépend de rien d'autre pour elle ; **remis par `fenetre-L1`** (`presentation.md` amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](../011-affichage-a-l-ecran-et-latence/amendements/022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) point 5) : la table des éléments (`PhysicalKey`, boutons par position) prend les codes des enregistrements de la fenêtre (une touche porte son usage de la page clavier de HID, 0x04 à 0xE7, table `USAGES` de `src/winit_backend.rs` ; le bouton de souris n porte `0x100 + n`, `MOUSE_BUTTON_FIRST_CODE` de `src/translate.rs`, sous les 512 codes d'une case `BUTTON_CODES`), ou `translate.rs` suit la sienne, par l'amendement qui l'écrira
- **État** : **pas lancé** : attend `entrees-L1`, `frame-accroche-entrees`, `commandes-puits-actions`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
