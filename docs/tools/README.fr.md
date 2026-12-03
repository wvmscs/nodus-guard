<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Fiches des outils

Version de référence en anglais : [`README.md`](README.md).

Chaque outil durable du dépôt a une fiche ici, avec six rubriques :

1. **Inputs** : comment l'outil choisit ce qu'il lit ou écoute (sources, relais, canaux).
2. **Data kept** : les données conservées, et leur fréquence de mise à jour.
3. **Metrics** : les métriques exposées.
4. **Manual** : le manuel disponible.
5. **Data management** : l'exploitation des données (durée de rétention, purges,
   dédoublonnage et compactage, formats).
6. **Recommendations and estimates** : les recommandations d'utilisation, et les
   estimations (disque, réseau, processeur, mémoire).

Une rubrique sans objet dit `Not applicable:` et pourquoi.

## Outil durable ou script jetable

- **Durable** : un binaire du workspace, une commande `xtask`, un script de `scripts/`, le programme de `probe/`. Il
  lui faut une fiche.
- **Jetable** : un fichier dans un dossier `scratch/` (jamais contrôlé), ou un outil
  inscrit en `[[throwaway]]` dans `registry.toml`, avec une raison et une date de fin.
  Après cette date, T0 échoue tant que l'outil n'est pas supprimé ou documenté.

## Contrôle

- `criteria.toml` : les critères. Ils sont lus à l'exécution : modifiez-les là.
- `cargo xtask tools` : vérifie les fiches. T0 fait le même contrôle.
- L'agent Claude Code `tool-quality` vérifie ce que le programme ne peut pas vérifier : la
  fiche est-elle vraie, et un nouveau fichier est-il un outil durable ?
