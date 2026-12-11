<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Consignes pour les agents (et les contributeurs)

Ce fichier dit comment travailler dans ce dépôt. Il vaut pour tout agent d'IA et pour les
humains. Version anglaise de référence : [`AGENTS.md`](AGENTS.md).

## Le projet

nodus-guard : le service d'analyse des contenus de B2 (NodusRetis) pour la protection des
mineurs. Il lit un contenu et rend des constats (catégorie, degré, note) ; il ne décide
jamais. Spécification : le paquet B2 du 30/11/2026. Projet frère d'ouroboros-rs, dont il
réutilise des crates. **Dépôt public.**

## Règles

1. **En-tête SPDX sur chaque nouveau fichier** ; sinon le fichier va dans `REUSE.toml`.
   `reuse lint` doit passer.
2. **Aucun avertissement** : `cargo fmt` et `clippy -D warnings` propres.
3. **Rust 1.92 au moins.**
4. **Cinq cibles** : Linux et Windows (amd64, arm64), macOS (Apple Silicon seulement).
5. **Le service ne garde rien d'un contenu** : ni disque, ni cache, ni journal du texte, du
   fichier ou du nœud demandeur. Journaux et métriques : date, durée, média, catégories,
   statut.
6. **Jamais « rien trouvé » par défaut.** Une catégorie non vérifiée est `unchecked`
   (version 2) ou fait échouer le programme (version 1) : le nœud garde le contenu masqué.
7. **Aucun appel à un service extérieur** sans réglage explicite de l'exploitant ; les
   capacités disent alors `"remote": true`.
8. **Secrets par l'environnement seulement.**
9. **Jeux d'essai : jamais de contenu illégal.** Les jeux sensibles restent sur la machine du labo.
10. **Plafond de dépense** vérifié avant chaque appel payant.
11. **README des crates et schémas JSON à jour** (un test vérifie les schémas).
12. **Langue du dépôt : anglais (UK)** ; un document français est à côté (`nom.fr.md`).
13. Les tests réels (modèles, fournisseurs, b2) sont `#[ignore]`.
14. **Chaque outil durable a une fiche** dans `docs/tools/` : entrées, données conservées,
    métriques, manuel, exploitation des données, recommandations et estimations. Un
    script jetable va dans un dossier `scratch/`, ou dans `docs/tools/registry.toml` avec
    une date de fin. Critères : `docs/tools/criteria.toml` ; `cargo xtask tools` les
    vérifie, et T0 aussi. Claude Code lance son agent `tool-quality` quand un outil est
    ajouté ou changé.
15. **Aucune hypothèse en dur sur ce que le projet ne maîtrise pas** (ce qu'un modèle lit ou
    accepte, comportement d'un fournisseur, types de fichier, limites et formats d'autres
    programmes) : c'est un réglage avec un défaut écrit, ou le code le lit à l'exécution, ou
    le code donne sa source et un contrôle échoue quand elle change ; Claude Code lance son
    agent `code-quality` avant chaque push de code.

## Développement et qualification

- En session cloud : `cargo fmt`, `cargo clippy -D warnings`, `reuse lint` et
  `cargo test -p` des crates modifiées.
- **Tout workflow est lancé à la main** (`workflow_dispatch`), jamais par une PR : le dépôt
  est public, et un runner auto-hébergé exécute le code qu'il contrôle. Un T0 (workflow
  `Qualification`) par PR, quand la PR est finie ; un lancement à la fois. Aucun runner
  GitHub hébergé.
- Une PR reste en brouillon tant que l'agent y travaille.
- Rien n'est compilé sur le Mac du propriétaire sans son accord, à chaque fois.
- Le propriétaire fusionne dans `main`, après un T0 vert sur le runner du labo.
- Aucun binaire ni release sans demande explicite du propriétaire.
