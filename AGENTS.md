# optirust: instructions pour les agents IA

Optimiseur Windows original écrit en Rust: une ligne de commande (`optirust.exe`) et une interface graphique (`optirust-gui.exe`, egui). Dépôt public: https://github.com/Kenny1612/optirust

## Règles absolues

- **Tout est réversible et sûr.** Chaque réglage enregistre sa valeur d'origine avant de la changer et se restaure en un clic. Un nouveau réglage sans restauration n'est pas accepté.
- **Ne jamais désactiver Defender, Windows Update ni le contrôle de compte (UAC).** Ne pas proposer non plus de réglage qui les affaiblit.
- **Aucune copie de produit commercial**: ni nom, ni logo, ni apparence, ni catalogue de réglages. Avant de proposer un nom ou une marque, vérifier qu'il n'est pas déjà pris (« Brio » et « Brivo » l'étaient).
- Les nouveautés purement visuelles (graphiques, 3D) restent en lecture seule: elles ne modifient pas Windows.

## Façon de travailler attendue

- Répondre en **français**, court et direct.
- Faire **le plus petit changement qui règle le problème**: réutiliser les fonctions existantes, pas de dépendance ajoutée pour quelques lignes, pas d'option que personne n'a demandée.
- Finir chaque réponse par une ou deux lignes: ce qui n'a pas été fait ou vérifié, et les risques.
- Ne jamais annoncer « fait » sans avoir compilé et lancé les tests.

## Architecture

```
src/lib.rs            cœur partagé (sauvegarde des valeurs d'origine, PowerShell, chemins, logo_rgba)
src/main.rs           ligne de commande optirust.exe (info, list, apply, restore, status…)
src/tweaks.rs         catalogue des réglages et profils (Équilibré, Compétitif, Streaming)
src/sys.rs  tune.rs   accès registre / services / alimentation
src/perf.rs           mesures: CPU, GPU, températures, FPS par ETW, ping (struct Sample)
src/overlay.rs        dessin de l'overlay en jeu; overlay_app.rs: fenêtre overlay + icône de notification
src/session.rs        enregistrement des parties en CSV et résumé (Summary, histogramme des temps d'image)
src/disk.rs apps.rs games.rs extra.rs media.rs bench.rs agent.rs   pages métier
src/glass.rs          formes du verre (reflets, liserés)
src/bin/optirust-gui/
  main.rs             App (état), messages Msg / actions Act, boucle eframe, palette pal()
  widgets.rs          composants: pill (bouton), toggle, segmented, tabbar, card, glass_card, risk_badge…
  pages.rs            une méthode page_* par entrée de la barre latérale
  charts.rs           graphiques et 3D: area_chart, heat_grid, score_3d, treemap, scene_3d, compare_bars, histogram, count_up
assets/               logo: icon.svg (source), icon.png 256 px, icon-32.png, icon.ico (exe + installateur)
optirust.rc           ressources Windows (manifeste administrateur + icône); build.rs l'embarque
installer.iss         installateur Inno Setup
NOTES.md              notes de la version en cours, en français: deviennent le texte de la release GitHub
```

Travail lourd ou bloquant: dans `self.bg(|| Msg::…)` ou `self.lazy("clé", …)`, jamais dans le rendu. Le résultat revient par `Msg` et est traité dans `poll()`.

## Design (règles d'Apple, HIG)

- Le **verre liquide** est réservé à ce qui flotte: barre latérale, champ de recherche, notifications, fenêtres de confirmation. Le **contenu** est sur des cartes en **matériau épais** (`card`: 74 % d'opacité, reflet discret), opaques si Windows coupe la transparence.
- En-tête: grand titre (28) posé sur le fond, sans panneau. Ligne choisie de la barre latérale: capsule pleine couleur accent, texte blanc; icônes des autres lignes monochromes.
- Couleur accent seulement sur l'action principale et la sélection. Les pastilles colorées des tuiles d'accueil sont décoratives, jamais vertes, orange ou rouges (couleurs d'état).
- Contraste d'au moins 4,5:1. Accent clair `#0066CC`, accent sombre `#0A84FF`, vert `#248A3D`.
- Le niveau de risque ne passe jamais par la couleur seule: `● Sûr`, `▲ Avancé`, `◆ Risqué`, `■ Préférence`.
- Au plus 7 segments dans un sélecteur. Contour de focus visible au clavier (`focus_ring`).
- Le thème suit Windows (Système / Clair / Sombre dans Réglages). La transparence se coupe si Windows la désactive.
- Polices: Segoe UI Variable dans l'app.
- Maquette de référence Figma (variables clair/sombre, styles, composants, 17 écrans, logo): https://www.figma.com/design/NEWvWZXC9fSq7KtdokkI5N

## Vérifier un changement

```
cargo test
cargo clippy --target x86_64-pc-windows-gnu --all-targets   # sous Linux; sous Windows: cargo clippy --all-targets
cargo run --bin optirust-gui
```

- Clippy doit être propre: zéro avertissement.
- Ouvrir directement une page: variables `OPTIRUST_PAGE` (index dans `PAGES`: 0 Accueil, 1 Optimisations, 2 Jeux, 3 Réseau, 4 Nettoyage, 5 Disque, 6 Applications, 7 Moniteur, 8 Overlay, 9 Sessions, 10 Outils, 11 Sauvegardes, 12 Mises à jour, 13 Journal, 14 Réglages) et `OPTIRUST_TAB` (onglet).
- Hors Windows, l'app tourne en mode démo (données fictives, dossier `optirust-demo` dans le dossier temporaire).
- Pour un changement visible, regarder le résultat à l'écran avant de le déclarer terminé.

## Publier une version

La CI (`.github/workflows`) compile et teste sur un vrai Windows. Elle publie une release quand la version de `Cargo.toml` n'a pas encore de tag `v<version>`. Le texte de la release vient de `NOTES.md`.

1. Coder et vérifier (ci-dessus).
2. Réécrire `NOTES.md` pour la nouvelle version (français simple, pour des utilisateurs non techniciens).
3. Monter `version` dans `Cargo.toml`.
4. Commit, puis `git push origin main`.
5. Suivre la CI jusqu'au bout et confirmer que la release est publiée.

- Auteur des commits: `Kenny1612 <Kenny1612@users.noreply.github.com>`.
- Messages de commit au format Conventional Commits, en français (`feat(gui): …`, `fix: …`).

## État actuel (0.16.0)

Fait:
- Interface « Liquid Glass » selon les règles d'Apple, thème suivant Windows.
- Logo (exe, fenêtre, barre des tâches, notification, installateur).
- Graphiques: courbes du Moniteur avec période, grille des cœurs, démarrages de Windows, carte en blocs du disque, graphiques de sessions, historique de latence.
- 3D: score du PC en anneau (Accueil), PC en 3D rotatif (Moniteur).

Jamais vérifié sur un vrai Windows par l'agent (seulement en mode démo sous Linux):
- l'icône dans la barre des tâches;
- la lecture des démarrages (journal Diagnostics-Performance, événement 100);
- le coût processeur du Moniteur.

Idées non faites:
- ajouter les écrans 0.14 (graphiques, 3D) à la maquette Figma;
- tests sur Windows réel des pages Réseau (mesure continue) et Moniteur (démarrages).
