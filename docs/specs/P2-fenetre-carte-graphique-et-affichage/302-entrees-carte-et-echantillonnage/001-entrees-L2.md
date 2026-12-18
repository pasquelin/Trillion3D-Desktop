# 302 — `entrees-L2`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : — ; contrat des modules : l'heure au point de service : ctx.clock() (core.md amendement 25

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/011-lots-lignes-de-tableau-lot.md`

- **Lot** : `entrees-L2`
- **Design** : `presentation.md` §14 (carte et échantillonnage)
- **Fichiers accordés en plus de la ligne du design** : — ; **contrat des modules** : l'heure au point de service : `ctx.clock()` (`core.md` amendement 25 point 134, `presentation.md` amendement 7 point 2), que `core-L6` donne ; ne dépend de rien d'autre pour elle ; **remis par `fenetre-L1`** (`presentation.md` amendement 22 point 5) : la table des éléments (`PhysicalKey`, boutons par position) prend les codes des enregistrements de la fenêtre (une touche porte son usage de la page clavier de HID, 0x04 à 0xE7, table `USAGES` de `src/winit_backend.rs` ; le bouton de souris n porte `0x100 + n`, `MOUSE_BUTTON_FIRST_CODE` de `src/translate.rs`, sous les 512 codes d'une case `BUTTON_CODES`), ou `translate.rs` suit la sienne, par l'amendement qui l'écrira
- **État** : **pas lancé** : attend `entrees-L1`, `frame-accroche-entrees`, `commandes-puits-actions`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
