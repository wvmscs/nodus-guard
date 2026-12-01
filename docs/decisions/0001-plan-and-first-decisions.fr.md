<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# 0001 : plan de travail et premières décisions du propriétaire

- Date : 01/12/2026
- Statut : `approved` (propriétaire, 01/12/2026, 21:44 Paris : « GO »)
- Version anglaise de référence : [`0001-plan-and-first-decisions.md`](0001-plan-and-first-decisions.md)

## Décision

1. Rust. Une cascade de modèles ; le banc choisit les modèles avant que le service grandisse.
2. Transports dans l'ordre : T1, T2, T3 (T3 attend NodusRetis).
3. Réponses D1 à D11 : voir le tableau de la version anglaise.

Autres choix du 01/12/2026 : macOS Apple Silicon seulement ; fournisseur cloud sous contrat
permis si la machine est trop faible ; questions à quatre options ; métriques ouvertes.

## Conséquences

- Dépôt public et runner auto-hébergé : aucun workflow pour une PR venant d'un fork ;
  approbation exigée pour les contributeurs extérieurs.
- Un dépôt public qui dépend de dépôts privés (ouroboros-rs, nodus-retis) ne se compile
  pas chez un tiers tant que ces crates ne sont pas publiés. À régler avant la première
  release.
