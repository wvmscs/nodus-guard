<!--
SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
SPDX-License-Identifier: GPL-3.0-or-later
-->

# Collection de recherche « bitchat-geohash » : mention

Version anglaise : `COLLECTION-NOTICE.md` du dépôt nodus-guard.

## Nature et finalité

Cette collection sert **uniquement à la recherche** : mesurer la justesse des modèles de
filtrage de contenus destinés à la protection des mineurs (projet nodus-guard,
https://github.com/wvmscs/nodus-guard). Elle sert surtout à compter les messages
ordinaires cachés à tort. Elle ne sert à aucune décision sur une personne, à aucun
profilage, à aucune publicité.

## Responsable

William VITAL (France), auteur du projet nodus-guard. Contact : une « issue » sur le dépôt
ci-dessus, ou un message à son auteur.

## Source

Messages publics des canaux de lieu (« geohash ») de l'application bitchat, diffusés par
leurs auteurs à tout le monde sur des relais Nostr publics. Seul le texte est lu. Aucune
image n'est prise, aucun lien n'est suivi, aucun compte n'est contacté.

## Ce qui est gardé

- La date et le geohash du message.
- Un pseudonyme de l'auteur, calculé avec une clé secrète, propre à chaque geohash. La
  clé publique de l'auteur n'est pas gardée.
- Le texte, avec les données personnelles masquées à la capture (téléphone, courriel,
  position, lien vers une carte).

Le surnom de l'auteur n'est pas gardé.

## Cadre

- Fouille de textes et de données à des fins de recherche (articles L. 122-5-3 et
  R. 122-28 et suivants du Code de la propriété intellectuelle ; directive (UE) 2019/790,
  articles 3 et 4).
- Traitement à des fins de recherche scientifique, avec pseudonymisation dès la capture
  et minimisation (règlement (UE) 2016/679, article 89).

## Conservation et accès

- Sur une seule machine du projet (hiha). Jamais dans un dépôt Git, jamais dans un
  service en ligne, jamais publiée telle quelle.
- 12 mois au plus : les jours plus anciens sont effacés automatiquement.
- Un message qui semble illicite est effacé à la relecture.
- Seuls des résultats chiffrés (taux d'erreur, durées) sont publiés.

## Retrait

Un auteur peut demander le retrait de ses messages : il donne le geohash et la date. Les
messages correspondants sont effacés.
