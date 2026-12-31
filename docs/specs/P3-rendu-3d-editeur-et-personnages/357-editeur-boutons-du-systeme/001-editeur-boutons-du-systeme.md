# 357 — `editeur-boutons-systeme`

- **Famille** : P3b
- **État** : FAIT (fusionné le 2026-12-22)
- **Ce que c'est** : pas 8a


## Ce que la spec 403 laisse à celle-ci

La spec 403 a écrit le module `t3dd_system_ui` (macOS). L'éditeur ne l'emploie pas encore. Cette spec doit :

1. Ajouter le module `t3dd_system_ui` à l'éditeur, actif, et lui passer la ligne des boutons et les zones de l'en-tête.
2. Porter les jeux de réglages `system_ui.buttons_settings` et `system_ui.header_settings` dans l'éditeur.
3. Retirer leurs deux lignes de `engine_settings::LEFT_OUT`, la raison `SYSTEM_UI_LEFT_OUT`, et mettre `left-out` à `carried` dans `crates/t3dd_editor/tests/fixtures/engine-sets.txt`.
4. Retirer de l'éditeur sa propre déclaration de `system_ui.full_screen.*` et de `editor.system_buttons.*` : le module les déclare.

## Précisions du lot

1. **Qui fait tourner le module.** L'hôte de l'éditeur déclare ses modules et n'en fait tourner aucun. Avant le pas 8, l'éditeur tient lui-même sa boucle. Il sert donc l'en-tête lui-même, comme il ouvre lui-même l'entrée de `link` : `t3dd_system_ui::SoleHeader` lui donne la même ligne que celle du module, pour sa seule fenêtre. Aucune règle des boutons n'est écrite deux fois. Au pas 8, la boucle du module `window` remplace `SoleHeader`.
2. **L'interrupteur.** L'éditeur suit `module.system_ui.initial_state`, que l'hôte lit au lancement. Éteint, les boutons restent où le système les met et l'en-tête ne déplace rien. Avant le pas 8, aucune commande n'éteint le module pendant que l'éditeur tourne. `OwnHeader::follow` sait déjà le faire : éteint, il rend tout ; rallumé, il redemande le service, la ligne et les zones.
3. **Les commandes.** `system_ui.status`, `.buttons.*` et `.header.get` ne sont pas inscrites dans l'éditeur, comme celles des autres modules déclarés. Le pas 8 les apporte.
4. **Les zones.** Tout l'en-tête déplace la fenêtre, sauf chaque élément dessiné dedans. L'éditeur les donne au module seulement quand elles changent. Si elles dépassent `system_ui.header.zones_max`, l'en-tête ne déplace rien : aucun bouton n'est perdu.
5. **Un appui sur le vide de l'en-tête.** Il déplace la fenêtre. Il ferme aussi un menu ouvert et finit une saisie, comme avant.
6. **Le plein écran.** La ligne demandée y est décalée de `editor.chart.system_buttons_inset`, sans jamais passer le coin de la fenêtre.
7. **Les valeurs déjà enregistrées.** Les noms `system_ui.full_screen.*` ne changent pas. `editor.system_buttons.pointer_recalls`, `.settle_looks` et `.settle_every_ms` deviennent `system_ui.full_screen.*`. Le module déclare les anciens noms : une valeur enregistrée est lue sous le nouveau nom, rien n'est perdu.
8. **La page des réglages.** Les trois jeux sont sur la page Général, une section chacun : la catégorie de leur déclaration le dit. Une valeur prend effet tout de suite.
9. **La fermeture.** Le module rend les boutons quand l'éditeur se ferme vraiment, plus à la demande de fermeture : la personne peut la refuser.

## Rapport

Lot `editeur-boutons-du-systeme`, fusionné le 2026-12-22.

- **Fait** : l'éditeur place ses trois boutons par le module `system_ui`. Il sert l'en-tête sur sa propre boucle par `SoleHeader`, jusqu'au pas 8 (spec 356). Son ancien code des boutons (1 969 lignes) est supprimé. Les trois jeux de réglages sont sur la page Général. Les anciens noms `editor.system_buttons.*` restent lus.
- **Relecture complète** : deux tours, par un relecteur neuf. Elle a corrigé une bande en retard d'une image en plein écran. Aucun essai ne tient cette correction.
- **Conformité** : aucun écart bloquant.
- **Contrôle** : Linux et macOS verts sur `71afdb23d` ; ensuite, seuls des textes ont changé. Windows n'est pas essayé.
- **Essais dans de vraies fenêtres** (macOS 27.2.1, M2 Max) : `window_buttons`, cachées puis montrées, 38 verts et aucun échec. `window_header` : deux passages verts sur trois ; l'échec est la demande 208. Ces deux essais ne passent pas par la fenêtre de l'éditeur.
- **Passe à la main dans l'éditeur** : faite par le mainteneur le 2026-12-22. Le double clic, le déplacement et le plein écran sont bons.
- **Non essayé** : les choix `maximize`, `minimize` et `none` de `system_ui.header.double_click` dans l'éditeur ; un ancien nom lu d'un fichier déjà enregistré.
