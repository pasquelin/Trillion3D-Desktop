# 358 — `editeur-services-systeme`

- **Famille** : P3b
- **État** : PAS FAIT
- **Ce que c'est** : pas 8b

## Reçu de la spec 407 (surfaces au-dessus des fenêtres)

1. Dessiner l'interface dans les surfaces : elles sont vides jusque-là.
2. Passer `system_ui.popup.prewarm` à `true` dans l'éditeur, comme 14.8 le demande.
3. Passer le banc B11 (14.12) sur la machine de mesure.
4. Choisir la place du sélecteur de couleur : la réserve, ou une fenêtre de l'éditeur (précision 9 de la spec 407). Le mainteneur choisit.
5. Essayer une liste sur deux écrans réels d'échelles différentes.
6. Faire accepter par l'éditeur les fenêtres de la réserve : il les refuse encore (précision 25 de la spec 407).
7. Sous Wayland, dessiner la liste et le sélecteur de couleur dans la fenêtre. Ils ne dépassent pas son bord : ils se retournent ou défilent (choix 2 et précision L16 de la spec 407).
8. Régler la demande 418 avant d'ouvrir une surface `stays_open` : sous X11, elle peut passer derrière sa fenêtre, ou rester visible sur un autre bureau virtuel.

## Reçu de la spec 404 (menu natif)

1. **Un seul menu.** L'éditeur emploie les menus de `system_ui`. `crates/t3dd_editor/src/sysmenu.rs` est retiré (DEC-265).
2. **La barre de menus.** L'éditeur la donne par `system_ui.app_menu.set`. Sous Windows, il dessine l'icône des trois traits à gauche de l'en-tête, en zone `window_menu` (spec 404, précision 43).
3. **Le choix d'une personne.** L'éditeur lit les clics par le service. Aujourd'hui, un menu ouvert par commande dans l'éditeur se dit fermé sans choix, même quand la personne a choisi une ligne.
4. **Des images pendant un menu.** Un menu ouvert tient le fil principal, et l'éditeur dessine sur ce fil. Ses images attendent donc la fermeture du menu.
   - Dessine l'éditeur hors du fil principal.
   - Redemande une image de chaque fenêtre après le menu. Sous Windows, une peinture demandée pendant le menu peut se perdre (spec 404, précision 36).
   - Essaie ensuite l'éditeur avec un menu ouvert sous Windows : aucun essai ne le fait encore.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
