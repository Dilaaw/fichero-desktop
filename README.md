<div align="center">

<img src="docs/logo.png" width="112" alt="Logo Fichero">

# Fichero

**L'app Mac et Windows pour les imprimantes thermiques A4 Fichero vendues chez Action.**<br>
Bluetooth direct, sans pilote, sans compte, sans Internet.

**Français** · [English](README.en.md)

[![Télécharger pour Mac](https://img.shields.io/badge/T%C3%A9l%C3%A9charger-Mac-15181d?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-mac.dmg)
[![Télécharger pour Windows](https://img.shields.io/badge/T%C3%A9l%C3%A9charger-Windows-007eac?style=for-the-badge)](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-windows.exe)

[![build](https://github.com/Dilaaw/fichero-desktop/actions/workflows/build.yml/badge.svg)](https://github.com/Dilaaw/fichero-desktop/actions/workflows/build.yml)
[![version](https://img.shields.io/github/v/release/Dilaaw/fichero-desktop?label=version&color=007eac)](https://github.com/Dilaaw/fichero-desktop/releases/latest)
[![licence MIT](https://img.shields.io/badge/licence-MIT-15181d)](LICENSE)

<img src="docs/impression.webp" width="820" alt="L'imprimante Fichero A4 en 3D imprime une affiche « À vendre »">

</div>

> [!NOTE]
> Projet indépendant, sans lien avec Fichero, Karsten International ni Action.

## Imprimantes compatibles

| Imprimante | Nom Bluetooth | État |
|---|---|---|
| **Fichero A4, modèle 6181** | `FICHERO_6181` | ✅ Compatible |
| Autres Fichero A4 (5622, 6897, L81) | variable | ⚠️ Non testées, pas encore prises en charge |
| Étiqueteuse Fichero 5836 (D11s) | `FICHERO_5836` | ❌ Voir [fichero-printer](https://github.com/0xMH/fichero-printer) |

Le numéro du modèle s'affiche dans l'app, à côté du nom de l'imprimante. Votre modèle A4 n'est pas pris en charge ? [Signalez-le](https://github.com/Dilaaw/fichero-desktop/issues) avec son nom Bluetooth.

## Installer

|  | Mac | Windows |
|---|---|---|
| **Fichier** | [Fichero-mac.dmg](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-mac.dmg) | [Fichero-windows.exe](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-windows.exe) |
| **Système** | macOS 13 ou plus récent, Apple Silicon et Intel | Windows 10 ou 11, 64 bits |
| **Installation** | Glisser Fichero dans Applications | Aucune, l'exécutable suffit |

L'app n'est pas signée par un compte développeur payant : le système demande une confirmation au premier lancement.

- **Mac** : ouvrez Fichero, fermez le message, puis allez dans *Réglages Système › Confidentialité et sécurité* et cliquez sur **Ouvrir quand même**. Autorisez ensuite le Bluetooth.
- **Windows** : dans la fenêtre bleue, cliquez sur **Informations complémentaires**, puis **Exécuter quand même**.

Allumez l'imprimante : l'app la trouve et s'y connecte seule. Inutile de l'ajouter dans les réglages Bluetooth de l'ordinateur.

L'app est en français ou en anglais, selon l'ordinateur. La langue se change dans les réglages.

> [!IMPORTANT]
> La version Windows est récente. Elle est compilée et testée automatiquement, mais **la liaison Bluetooth sous Windows n'a pas encore été essayée avec une vraie imprimante**. Vos retours sont les bienvenus.

## Ce que fait l'app

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/accueil-sombre.webp">
  <img src="docs/accueil-clair.webp" alt="Accueil : modèles prêts à remplir">
</picture>

<br>

- **Modèles prêts à remplir** : liste, lettre, affiche, Wi-Fi, colis, bordereau d'envoi, bon de livraison, semaine, cahier, étiquettes, prix, adresses, menu, bannière.
- **Éditeur complet** : textes, images, formes, tableaux, QR codes, codes-barres EAN-13 et Code 128, dessin à la main. Plusieurs pages, repères d'alignement, annulation.
- **Vos fichiers** : PDF, images, texte, et Word, RTF ou OpenDocument sur Mac. On les ouvre ou on les dépose dans la fenêtre.
- **Séries** : un tableau Excel ou CSV donne un exemplaire par ligne, pour des étiquettes de prix, des adresses ou des bordereaux.
- **Photos nettes en noir et blanc** : tramage, lumière et contraste réglables.
- **Aperçu fidèle** : ce qui s'affiche est exactement ce que la tête imprime, puis l'imprimante en 3D suit l'avancement réel.
- **Plusieurs imprimantes** : chacune a son nom ; la dernière utilisée est reprise à l'ouverture.
- **Export** en PDF et en PNG, thèmes clair et sombre.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/editeur-sombre.webp">
  <img src="docs/editeur-clair.webp" alt="Éditeur : un bordereau d'envoi avec code-barres">
</picture>

<br>

### Mac et Windows

|  | Mac | Windows |
|---|:---:|:---:|
| Éditeur, modèles, séries, export | ✅ | ✅ |
| PDF, PNG, JPEG, WebP, SVG, TIFF, texte | ✅ | ✅ |
| HEIC | ✅ | Si Windows sait le lire |
| Word, RTF, OpenDocument | ✅ | À enregistrer en PDF |
| Impression depuis les autres apps | Menu *PDF* de la fenêtre *Imprimer*, à activer dans les réglages | — |

Sur téléphone, utilisez l'app du fabricant, Luck Jingle.

### Papier

| Choix | Quand |
|---|---|
| Feuille | Feuilles, étiquettes ou papier plié ; l'imprimante avance jusqu'à la page suivante |
| Rouleau | Rouleau continu ; s'arrête après le contenu, ou à une longueur fixée |
| Tatouage | Papier transfert ; image inversée automatiquement |

| Papier | Formats, en millimètres |
|---|---|
| Feuille | A4, A5, A6, Lettre, Légal, 200 × 200, 150 × 150, 100 × 150, 100 × 100, 58 × 40 |
| Rouleau | 210, 148, 105, 102, 72, 58, 50, 48 |
| Personnalisé | 13 à 216 de large, 13 à 2000 de long |

La tête imprime 206 mm de large. Un papier plus étroit se place au centre du guide, ou d'un côté avec « Position ». L'A4 est vérifié sur l'appareil ; les rouleaux, les petits formats et le papier tatouage suivent le même protocole, sans avoir encore été essayés.

### Séries

Ouvrez un tableau (`.xlsx`, `.csv`) depuis « Série », dans le panneau de la page, ou déposez-le dans la fenêtre. Un clic sur une colonne la place dans la page ; dans un texte ou un code, elle s'écrit `{Nom}`.

Les valeurs s'affichent comme dans Excel : prix, dates, codes postaux. Seule la première feuille visible est lue, sans ses lignes ni colonnes masquées, jusqu'à 2 000 lignes. À l'impression, une colonne de petits nombres entiers peut fixer la quantité de chaque ligne, et un code-barres impossible est signalé.

## Vie privée

Aucun compte, aucune statistique, aucune connexion à Internet. Les documents restent sur l'ordinateur :

- Mac : `~/Library/Application Support/Fichero`
- Windows : `%APPDATA%\Fichero`

## Développement

L'app est un seul exécutable Rust. L'interface, en JavaScript sans dépendance, est incluse dedans et affichée par le navigateur du système.

```sh
cargo run --bin fichero                 # l'app
./build.sh install                      # Mac : compile et place Fichero.app dans Applications
./build.sh dmg                          # Mac : Apple Silicon et Intel, dans un .dmg
cargo build --release                   # Windows : target\release\fichero.exe
```

Il faut [Rust](https://rustup.rs) et, sous Windows, les [outils de compilation C++](https://visualstudio.microsoft.com/fr/visual-cpp-build-tools/) de Microsoft.

```sh
cargo test
cargo run --example serve /tmp/donnees  # interface sur http://127.0.0.1:4181, imprimante simulée
cargo run --example status              # état de l'imprimante
cargo run --example calibrate           # bande de réglage de 5 cm
cargo run --example trace 200 0 0       # échanges bruts, page blanche
```

| Fichier | Rôle |
|---|---|
| `src/ble/` | Bluetooth : CoreBluetooth sur Mac, WinRT sous Windows |
| `src/printer.rs` | Protocole et file d'impression |
| `src/import/` | PDF, documents, images et polices, par système |
| `src/table.rs` | Tableaux Excel et CSV, sans dépendance |
| `src/codes.rs` | QR, EAN-13, Code 128 |
| `src/lang.rs`, `ui/js/en.js` | Choix de la langue et textes anglais |
| `src/api.rs`, `src/store.rs` | Routes internes et documents |
| `src/main.rs`, `src/shell/` | Fenêtre et intégration, par système |
| `ui/js/solid.js`, `ui/js/machine.js` | Moteur 3D (WebGL 2) et imprimante en volume |
| `ui/` | Interface |

<details>
<summary><b>Protocole de l'imprimante</b></summary>

Service `FF00` : écriture `FF02`, réponses `FF01`, contrôle de flux `FF03` (`01 n` accorde n paquets, `02 lo hi` fixe leur taille). Tête de 1648 points (206 octets par ligne), 8 points/mm.

| Octets | Rôle |
|---|---|
| `10 FF 40` | État : `01` occupée, `02` capot, `04` papier, `08` batterie, `10`/`40` surchauffe, `20` en charge |
| `10 FF 50 F1` · `10 FF 20 F1` | Batterie · version |
| `10 FF 10 00 nn` · `10 FF 11` | Régler · lire l'intensité (0 à 4) |
| `10 FF 12 hh ll` · `10 FF 13` | Régler · lire l'arrêt automatique (minutes) |
| `10 FF 10 03 nn` | Papier : 1 rouleau, 3 feuille, 4 tatouage |
| `00` × 12 · `10 FF FE 01` | Réveil · début |
| `1D 76 30 00 xL xH yL yH` + données | Image, 1 = noir |
| `1D 0C` · `10 FF FE 45` | Page suivante · fin |

Fin de page : en rouleau, l'imprimante répond `OK` ou `AA`. En feuille, elle ne répond rien : l'état reste à `01` pendant l'avance du papier, puis elle émet `FE 02` et repasse à `00`.

</details>

## Remerciements

Protocole recoupé avec [0xMH/fichero-printer](https://github.com/0xMH/fichero-printer), [WowkDigital/fichero_printer_WD](https://github.com/WowkDigital/fichero_printer_WD) et [Scho2x/fichero-studio](https://github.com/Scho2x/fichero-studio), puis vérifié sur l'appareil. Formes de l'imprimante d'après le [manuel Action](https://asset.action.com/image/upload/v1730449526/Final/Documents/Quality%20Product%20Documents/handleiding_a4_portable_printer_300dpi.pdf).

## Licence

Code sous licence [MIT](LICENSE). Le nom et le logo Fichero appartiennent à Karsten International : ils désignent ici l'imprimante et ne sont pas couverts par cette licence.
