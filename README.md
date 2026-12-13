<p align="center"><img src="source/apps/desktop/src/assets/logo.png" width="128" alt=""></p>

<h1 align="center">AnotherWorldbuilder</h1>

<p align="center">The wiki for your worlds and campaigns in tabletop role-playing games –<br>on your computer or phone, with your data, together with your group.</p>

<p align="center"><a href="../../releases/latest"><b>Download</b></a> · <a href="#try-the-example-world">Example world</a> · <a href="source/docs/server-setup.md">Run a server</a> · <a href="source/README.md">Build it yourself</a> · <a href="https://www.paypal.com/donate/?hosted_button_id=HTEKPYALY2VZE"><img src="https://img.shields.io/badge/PayPal-Support-f0b44c?logo=paypal&logoColor=white&labelColor=17130f" alt="PayPal: Support" align="absmiddle"></a></p>

> **Early version, in active development.** It already works well. Until 1.0, an update
> can still change how worlds are stored – make a backup now and then
> (*Options → World → Backups*).

<p align="center"><img src="source/docs/screenshots/world.png" width="820" alt="A world's start page with a map and its places"></p>

## What it does

- **A wiki for the world:** articles with types and properties you define yourself –
  character, place, faction, creature, session. Links between them, an infobox, a
  side bar outline, search. Templates give you a start.
- **Maps** to pan and zoom, with pins that lead to the article, regions, and layers
  that switch to the next map (the tower, its cellar).
- **Calendar and timeline** in your world's own calendar – months, weekdays, eras and
  moons.
- **Relation graphs:** who is what to whom – characters and the organizations they are
  tied to – drawn and edited on the page, family trees too.
- **Stat blocks and dice:** rolls you click in the text, a dice tray with log and
  favourites, 3D dice. Game rules are data of the world – no system is built in:
  the example world rolls 2d6 + ability, yours rolls what you write.
- **Images** in a gallery of the world; metadata such as location and camera is removed.
- **Who sees what:** sections for the GM only, for single players or for everyone,
  with read and write rights apart. Characters can be assigned to players; the
  editor offers each player only what they may change.
- **Versions:** everything is saved automatically; earlier versions can be viewed,
  deleted articles wait in the trash.
- **Packages:** types and articles go from one world to another (*Options → Transfer*);
  a browser extension can send in what you have there (*Options → External access*).
- **Writing together**, with visible cursors – see below for the ways to meet.
- **On Linux, Windows and Android:** the same app everywhere, and the same server
  in it – started as *AW Server* it hosts worlds for the group on its own.
- **An old phone as your group's server:** the Android phone in your drawer, on its
  charger, keeps your worlds online around the clock – little power, no noise, no NAS,
  no account. [Step-by-step guide](https://dicefoxcreations.github.io/AnotherWorldbuilder/old-phone-server.html)

| | |
| --- | --- |
| <img src="source/docs/screenshots/character.png" alt="A character with a GM-only secret and a family tree"> | <img src="source/docs/screenshots/statblock.png" alt="A stat block with clickable rolls and the dice log"> |
| A character: links, a section only the GM sees, the family tree | A stat block: the rolls in the text go to the dice log |
| <img src="source/docs/screenshots/timeline.png" alt="The timeline of the world's events"> | <img src="source/docs/screenshots/worlds.png" alt="The start page: worlds on this device, with mailboxes and on a server"> |
| The timeline, in the world's own calendar and moons | Your worlds, and where each one lives |

## Where your worlds live

A world lives in one place – and only there, until you move it.

| Where | What it means | What you need |
| --- | --- | --- |
| **This device** | A folder on your computer. Works offline. Offered on the network, your app is the host for your group while it runs. | Nothing. |
| **A server** | Always on, so players can work while the GM's computer is off. Everyone sees and changes what the world allows them – the server checks every request. | **AW Server**, which comes with the app (a second icon on Android, a menu entry on Linux and Windows), or `aw-server` in Docker – on any NAS, home server or rented server. Or on [an old Android phone](https://dicefoxcreations.github.io/AnotherWorldbuilder/old-phone-server.html). [How to run it](source/docs/server-setup.md) |
| **No server: mailboxes** | For a group that plays apart. The world stays with the GM; each player gets a mailbox in a folder your cloud app keeps in step, and works offline in it. | A cloud folder you can share. |

<img src="source/docs/screenshots/move-or-copy.png" width="560" align="right" alt="The Move or copy dialog">

**Move or copy** is one button at the world (*Options → World → Where it lives*),
for the GM only: to another folder, onto a server, into mailboxes, back – as often as
you like – or as a copy, a new world of its own.

**Players** never hold a world that lies on a device or a server: they work in it
there, and see only what they may. Offline play is what mailboxes are for.

**Ways to meet**, all without an account:

- **At home:** with *Local network* switched on, the app finds the GM's worlds in the same
  network by itself.
- **Over the internet, directly:** the GM's device gets a code; players enter it.
  A forwarded port or IPv6 makes it reliable; often it works without.
- **Through a server** of your own, as above – an old Android phone will do.
- **Through a shared cloud folder**, with mailboxes.

<br clear="right">

## Your data

- On a computer, everything lies in folders you choose on first start; on Android,
  in the app's own storage.
- A world is one SQLite file and a folder of pictures: plain and readable without the app.
- No account and no server of the maker. The group connects directly or through
  what it runs itself.
- Open source under the GPL v3: the code is here to read, build and change.

## Try the example world

*The Gullwind Coast* is a small, made-up world – a map with places, a family with
secrets, a creature with a stat block, events on a timeline and two sessions. Download
`Example-world.zip` from the [release](../../releases/latest), unzip it, create a new
world in the app and choose *Options → Transfer → Import* → the folder
`Example world.awpack`. Change it, take it apart, delete it.

## Download

The current version is under **[Releases](../../releases/latest)**:

| File | For |
| --- | --- |
| `AnotherWorldbuilder_<version>_amd64.AppImage` | Linux, no installation; updates itself |
| `AnotherWorldbuilder_<version>_amd64.deb` | Linux (Debian, Ubuntu), installed |
| `AnotherWorldbuilder_<version>_x64-setup.exe` | Windows installer, for the current user; updates itself |
| `AnotherWorldbuilder_<version>_android.apk` | Android 8 or later – the app and AW Server, two icons |
| `Example-world.zip` | The example world above |
| `DnD-5e-template.zip` | Template for D&D 5e: types and outline only, no content |
| `aw-server`, `aw-server-<version>-docker.tar` | The server without a window, for a NAS or a headless machine |

The server is also on Docker Hub:
[`dicefoxcreations/anotherworldbuilder-server`](https://hub.docker.com/r/dicefoxcreations/anotherworldbuilder-server)
– see [running a server](source/docs/server-setup.md).

To use a template: unzip it, then in the app *Options → Transfer → Import* and choose the
folder `D&D 5e.awpack`.

## What is in here

| Folder | Content |
| --- | --- |
| [`programs/`](programs/) | Checksums, license notices and server files of the current version; the programs themselves are under [Releases](../../releases/latest) |
| [`templates/`](templates/) | Templates to start a world with |
| [`source/`](source/) | Source code and [build guide](source/README.md) |

## Support AnotherWorldbuilder

AnotherWorldbuilder is free, with no ads, no account and no paid features. If it is useful
to you and your group, your support helps me keep working on it. Thank you!

[![PayPal: Support](https://img.shields.io/badge/PayPal-Support-f0b44c?style=for-the-badge&logo=paypal&logoColor=white&labelColor=17130f)](https://www.paypal.com/donate/?hosted_button_id=HTEKPYALY2VZE)

## Made with AI support

AnotherWorldbuilder is conceived, designed and tested by DiceFox Creations. Code and documentation are written with the help of the AI assistant Claude (Anthropic). The app itself contains no AI and sends nothing to AI services.

## Source code and license

AnotherWorldbuilder is open source under the [GNU General Public License v3.0](LICENSE),
Copyright © 2026 DiceFox Creations. You may use, study, share and modify it; anyone who
distributes a modified version must publish its source code under the same license.
[`source/`](source/) holds the code and the [build guide](source/README.md).

**Name and logo.** As an additional term under section 7(e) of the GPL, the names
"AnotherWorldbuilder", "AW Server" and "DiceFox" and the DiceFox logo are not licensed:
modified versions must use a different name and logo and must not suggest that they come
from this project. The DiceFox artwork – the app icons, `logo.png`, `aw-server.png` and the
layers in `source/apps/desktop/src/assets/dicefox/` – is not covered by the GPL; it may be
passed on only with unmodified copies of this repository and of the official releases.
Official, signed releases come only from this repository.

Third-party parts keep their own licenses: the libraries the app is built with are listed
with their license texts in `programs/*/THIRD-PARTY-NOTICES.txt` and under *Options → About*
in the app; the dice sound is from CC0 recordings.

**Contributions.** Pull requests are not accepted for now. Ideas and bug reports are
welcome as issues.
