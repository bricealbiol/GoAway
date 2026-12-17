# GoAway

Montre ce qui remplit un disque Windows : jeux, applications, caches, fichiers. Dit ce qui a grossi depuis la dernière fois, et ce qui pourrait partir.

**Cette version analyse seulement. Elle ne supprime rien et n'envoie rien sur Internet.**

## Installer

1. Onglet **Actions** de ce dépôt, puis la dernière ligne marquée d'une coche verte.
2. En bas de la page, télécharger **GoAway-installateur** et l'extraire.
3. Lancer le fichier `.exe`. L'installateur n'est pas signé : Windows affiche un avertissement au premier lancement. Choisir « Informations complémentaires », puis « Exécuter quand même ».

## Comment les chiffres sont calculés

- **Chaque octet est compté une seule fois.** La somme des blocs est égale à l'espace occupé.
- **Windows est ce qui reste** une fois le reste mesuré. Beaucoup de ses fichiers ont plusieurs noms pour un seul contenu : les additionner donnerait trop.
- **Dernière utilisation** : date de Steam pour ses jeux, sinon historique de lancement de Windows. Sans trace, GoAway affiche « Inconnue », jamais « inutilisée ».
- **Caches de shaders NVIDIA** : leurs noms n'indiquent pas le jeu. Seuls ceux qui n'ont pas changé depuis 3 mois sont comptés comme récupérables.
- **OneDrive** : un fichier resté dans le cloud compte pour zéro.

## Ce qui manque encore

- Les applications du Microsoft Store sont comptées dans « Autres programmes ».
- Les dossiers protégés (points de restauration, autres comptes) sont comptés dans « Windows ».
- L'analyse rapide, qui lit directement l'index du disque et demande les droits administrateur.
- Le nettoyage et la désinstallation.

## Organisation

| Dossier | Rôle |
| --- | --- |
| `crates/core` | Moteur d'analyse en Rust, en lecture seule |
| `src-tauri` | Application Windows (Tauri 2) |
| `ui` | Interface (Svelte et TypeScript) |

## Développer

Il faut Node 22, Rust et les outils de compilation C++ de Microsoft.

```sh
npm install
npx tauri dev                 # l'application
npm run dev                   # l'interface seule, avec des données inventées
cargo test -p goaway-core     # les tests du moteur
npm test                      # les tests de l'interface
```
