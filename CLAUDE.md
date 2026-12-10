<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# CLAUDE.md

Les consignes communes à tous les agents sont dans `AGENTS.md`, importé ici :

@AGENTS.md

## Propre à Claude Code

- Réponds au propriétaire en français.
- Compilation libre dans l'environnement de développement (session cloud, runner du labo) pour la
  mission confiée, sans abus. **Jamais de compilation sur le Mac du propriétaire** sans son
  accord à chaque fois. **Aucun runner GitHub hébergé** : tout tourne sur le runner du labo.
- Avant de pousser, en session cloud : `cargo fmt --all -- --check`, `cargo clippy
  --workspace --all-targets -- -D warnings` et `cargo test -p <crate>` pour chaque crate
  modifié (plus `reuse lint` si un fichier est ajouté). Le T0 complet tourne sur le runner du labo
  (workflow `Qualification`, lancé à la main, une fois la PR finie). Avant une fusion dans `main` : T0 vert sur
  le runner du labo.
- **Session cloud** : la machine du labo n'est pas joignable directement ; passe par le workflow
  `Qualification` et lis ses journaux.
- Titres et descriptions de PR en anglais simple (style STE), pour un humain.
- Outil durable ajouté ou changé (binaire, commande `xtask`, script, service systemd) :
  avant de pousser, lance l'agent `tool-quality` (`.claude/agents/tool-quality.md`) et
  corrige sa fiche dans `docs/tools/`. Un script jetable va dans un dossier `scratch/`.
- Le reporting du projet va dans le canal Slack `#ouroboros-dev`, préfixe `[guard]`.
