# GoAway

Montre ce qui remplit un disque Windows : jeux, applications, caches, fichiers. Dit ce qui a grossi depuis la dernière fois, et ce qui pourrait partir.

Supprime les fichiers temporaires et les caches choisis, désinstalle les applications et cherche ce qu'elles laissent. Toujours après confirmation. N'envoie rien sur Internet.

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

## Ce que le nettoyage supprime

La suppression est **définitive**, sans passer par la corbeille. Elle concerne seulement :

| Cache | Ce qui part |
| --- | --- |
| Fichiers temporaires | ni créés ni modifiés depuis 2 jours |
| Shaders NVIDIA, AMD, Intel et Windows | ni créés ni modifiés depuis 3 mois |
| Shaders Steam | jeux désinstallés, ou pas lancés depuis 3 mois |
| Navigateurs, Discord, Slack, VS Code | images et pages en réserve, si le programme est fermé |
| Rapports de plantage | tous |

Un fichier ouvert par un programme reste en place, et un lien n'est jamais suivi. La corbeille, les vieux téléchargements, Windows.old et Windows Update sont montrés, jamais supprimés.

Tout le code qui supprime est dans `crates/clean`.

## Comment se passe une désinstallation

1. GoAway ouvre le programme de désinstallation prévu par l'application, ou Steam, ou Epic Games.
2. Une fois l'application partie, il cherche ce qu'elle a laissé : dossier d'installation, données dans AppData et ProgramData, raccourcis, réglages du compte dans le registre, démarrage avec Windows.
3. Les restes dont le nom correspond exactement sont cochés. Ce qui ressemble à des sauvegardes, ou dont le nom est seulement proche, est montré sans être coché.
4. Les fichiers choisis vont à la corbeille. Les clés de registre sont d'abord copiées dans `%LOCALAPPDATA%\fr.goaway.desktop\registre`.

Pas encore cherchés : les services, les tâches planifiées et le registre commun à tout le PC, qui demandent les droits administrateur.

## Ce qui manque encore

- Les applications du Microsoft Store sont comptées dans « Autres programmes ».
- Les dossiers protégés (points de restauration, autres comptes) sont comptés dans « Windows ».
- L'analyse rapide, qui lit directement l'index du disque et demande les droits administrateur.
- La désinstallation des applications du Microsoft Store.

## Organisation

| Dossier | Rôle |
| --- | --- |
| `crates/core` | Moteur d'analyse en Rust, en lecture seule |
| `crates/clean` | Nettoyage et désinstallation, seul code qui supprime des fichiers |
| `src-tauri` | Application Windows (Tauri 2) |
| `ui` | Interface (Svelte et TypeScript) |

## Développer

Il faut Node 22, Rust et les outils de compilation C++ de Microsoft.

```sh
npm install
npx tauri dev                 # l'application
npm run dev                   # l'interface seule, avec des données inventées
cargo test -p goaway-core -p goaway-clean   # les tests du moteur
npm test                      # les tests de l'interface
```
