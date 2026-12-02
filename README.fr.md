<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# nodus-guard

Service d'analyse des contenus pour [B2 (NodusRetis)](https://github.com/wvmscs/nodus-retis) :
protection des mineurs. Un nœud B2 envoie un contenu (texte, image, son, vidéo) ;
nodus-guard dit ce qu'il trouve, par catégorie et par degré. Le nœud décide seul, avec la
grille du profil de l'utilisateur. Version anglaise de référence : [`README.md`](README.md).

**État : jalon 1 (en cours).** Seules les données personnelles d'un texte sont vérifiées,
sans modèle. Pour toute autre catégorie, `nodus-guard screen` échoue exprès : le nœud
garde le contenu masqué.

## Ce qu'il fera

- Dix catégories, chacune avec un degré : `recognised` (art, école, médecine,
  information), `ordinary`, `explicit`.
- Trois transports, les mêmes messages JSON : T1 (programme lancé par le nœud), T2 (HTTP
  sur un point d'écoute), T3 (réseau B2, chiffré de bout en bout).
- Une cascade de modèles : filtres rapides d'abord, un modèle « garde » à politique écrite
  pour les cas douteux ; un fournisseur cloud sous contrat si la machine est trop faible,
  au choix de l'exploitant.
- Un banc d'évaluation, relancé périodiquement, pour choisir les modèles.
- Des installeurs pour non-informaticiens : Linux, Windows, macOS (Apple Silicon).

Rien du contenu n'est gardé : pas de disque, pas de cache, pas de journal du contenu.

Licence : GPL-3.0-or-later.
