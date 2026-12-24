# Phase d'optimisation : instructions

Ce document guide la phase qui suit la parité 1:1. L'ordre des phases, fixé par le mainteneur le 24/11, est le suivant :
1. Parité visuelle et fonctionnelle 1:1 avec le client 2026.
2. **Performance et instantanéité** (ce document).
3. Passe UX finale, cas d'usage par cas d'usage, côte à côte avec le client officiel.
4. Modularisation du code.

On ne commence la phase 2 que lorsque la parité est close, c'est-à-dire quand les lignes ❌ et ⚠ de `docs/parity/REMAINING.md` sont fermées ou tranchées. D'ici là, chaque problème de performance ou de tracé repéré est **ajouté ici**, et pas corrigé en passant.

Les mesures et les pistes déjà chiffrées sont dans `docs/perf.md`, sections « What's next » et « Next targets ». Les chiffres comparés au client officiel sont dans `docs/BENCHMARKS.md`. Ce document ne les recopie pas : il fixe les règles de la phase et liste ce qui reste à faire.

## Objectif

L'utilisateur ne doit jamais voir un état intermédiaire que le client officiel ne montre pas, et Phoenix doit être plus rapide que lui à chaque étape. Concrètement :
- **Au lancement**, le premier frame utile vient du cache disque : serveurs, salons, MP et dernière page du salon ouvert. Ce n'est jamais un écran vide ni un placeholder.
- **Au changement de salon**, de serveur ou de MP, les messages sont déjà en mémoire. Une page affichée en moins d'un frame est la cible, un spinner est un échec.
- **Pas de flash** : aucune couleur, image ou mise en page provisoire qui serait ensuite remplacée sous les yeux de l'utilisateur. Si une donnée manque, on la précharge ou on la cache sur disque. Sinon, on reproduit exactement l'état de chargement du client, avec sa transition.
- **Au repos**, le CPU de Phoenix doit tendre vers 0 % hors pilote, et rien ne doit rebâtir l'arbre si rien n'a changé.
- **En mémoire**, Phoenix doit rester très en dessous du client Electron sur le même compte, mesuré de la même façon.

## Règles de la phase

- **Mesurer avant et après** chaque changement, avec les outils de `docs/perf.md` : `PHX_TIMINGS=1`, `int-bin/bench`, `examples/frames`, `/proc` pour la mémoire et les réveils. Une optimisation sans chiffre avant et après ne passe pas. Les chiffres vont dans `docs/perf.md`, un tableau par série de commits.
- Mesurer dans un profil optimisé, voir la cible 9 de `docs/perf.md` : le profil dev d'int-bin multiplie les temps de frame par 5 à 10.
- **Ne jamais casser la parité.** Chaque optimisation visible se compare de nouveau au client avec real_shots et CDP, aux mêmes dimensions. Un rendu plus rapide mais différent est une régression.
- Une seule chose par commit, pour pouvoir revenir en arrière proprement.
- Les règles du brief des agents restent valables :
  - builds via `phoenix-submit` uniquement ;
  - aucune écriture sur le compte ;
  - rendus hors écran ;
  - pas de commentaires dans le code.
- La modularisation (phase 4) n'est pas une optimisation. Découper `PhoenixApp` en vues mises en cache (`AnyView::cached`, voir `docs/modularization-notes.md`) fait partie de la phase 2 seulement si une mesure montre que c'est ce qui coûte.

## À traiter

### Tuiles vocales et appels (signalé par le mainteneur le 26/11)

Le mainteneur a fourni deux captures sur le vrai compte. Elles sont privées et restent hors du dépôt.

1. **Couleur provisoire avant le dégradé du profil.** En entrant dans un vocal, la tuile montre d'abord une couleur marron, puis le dégradé du thème de profil. La chaîne actuelle est dans `ui/call_view.rs` (`tile_background`, `guild_theme`) :
   1. `PRIMARY_800` pendant le chargement ;
   2. puis la couleur dominante de l'avatar (`avatar_color`) ;
   3. puis le thème du profil global (`ensure_profile`) ;
   4. enfin le thème du profil de serveur (GET `/users/{id}/profile?guild_id=`).

   Chaque étape repeint la tuile. Pistes :
   - persister sur disque les thèmes de profil (global et par serveur) et les couleurs dominantes d'avatar, avec le cache de session, pour les avoir au premier frame ;
   - précharger le profil de serveur des membres dès qu'ils apparaissent dans un salon vocal de la liste, avant que l'utilisateur entre dans l'appel ;
   - ne jamais peindre une couleur de repli quand un thème est attendu : garder l'état de chargement du client jusqu'à la réponse ;
   - vérifier dans le client (composant 697682, expérience `2026-09-video-background-profile-fetch`) ce qu'il montre pendant le chargement, et reproduire sa transition s'il en a une.
2. **Bugs de tracé dans la vue d'appel et la liste des salons.** Sur les captures :
   - le minuteur du salon vocal passe à la ligne (« 0:3 » puis « 5 » en dessous) au lieu de rester sur une ligne ;
   - la disposition des tuiles diffère d'une capture à l'autre : empilées en hauteur avec l'étiquette du nom, ou côte à côte sans étiquette. Il faut relever la règle de la grille du client selon la largeur et la hauteur, et savoir quand l'étiquette du nom s'affiche ;
   - le panneau vocal affiche « Aucun chemin de connexion » d'un côté et « Voix connectée » de l'autre. Il faut vérifier si c'est un vrai état RTC ou un état mal calculé.

   Avant de corriger, mesurer chaque point côte à côte avec le client, aux mêmes dimensions.

### Animations de l'interface (inventaire du 26/11)

Fait dans cette série (voir `docs/gpui-patches.md`, patches 19 et 20, et `docs/perf.md`) :
- défilement à la molette animé comme Chromium sous Linux, partout (chat, salons, membres, paramètres, popouts) ;
- icônes Lottie (micro, casque, paramètres, vocal, compositeur) jouées au present, sans redessin de la fenêtre ;
- dégradés de rôle et effets de pseudo : déjà joués au present (patches 17 et 18).

Fait ensuite (patch GPUI 22, `ui/popout_motion.rs`, détails et sources dans `docs/parity/popouts.md` et `docs/parity/hover-animations.md`) :
- ouverture des popouts (TRANSLATE 10 px / 200 ms ease-out après 10 ms, FADE 80 ms avec « Réduire les animations ») : profil, tag, sélecteur d'expressions du compositeur ; menus contextuels et menus « … » sans animation, comme le client ;
- modales : ressort d'entrée (échelle 0,9 → 1, opacité, 64 ms de délai) et de sortie, jouées par un fantôme de sortie après la fermeture ; voile en fondu ;
- couches des paramètres de serveur et de salon : ressort 1,1 → 1, couche du dessous 1 → 0,93 ; pages des paramètres sans transition, comme le client ;
- fondus de survol, roulement de texte, zoom des infobulles, pastille du rail et ressort du bouton emoji : joués au present, sans redessin de la fenêtre.

Reste à faire :
1. **Redessins continus** tant qu'une vue est visible, chacun à 60 i/s sur toute la fenêtre :
   - jauge du micro du menu d'entrée (`voice_panel::meter_row`) ;
   - effet de profil (`profile_fx`, toujours, même entre deux lectures) ;
   - vidéo des tuiles et du PiP (`call_view`, `call_popout`, `pip`) ;
   - anneaux de parole, toasts d'appel, glissement de la vue de modération (`mod_view`).
   La vidéo a besoin de nouvelles images. Pour l'effet de profil, il faut vérifier qu'il ne redessine que pendant une lecture.
2. **Autres `with_animation`** qui redessinent encore la fenêtre : toasts (`components::toast`, `profile_toolbar`), points de saisie (`composer`, `command_msg`), icône de `message_ext`, bandeau d'annonce, carte de `voice_row`, `dm_call`, `soundboard`, `invite_embed`. Ils peuvent passer à `present_transition` de la même façon.
3. **Popouts restants** : boîte de réception et fils (animation du client non relevée), menus de `nav_menus` et `extra_menus` (à classer TRANSLATE ou NONE d'après leur `Popout` dans le client).

### Changement de salon, de serveur et de MP (26/11, edc17bd3)

Fait :
- **Préchargement** (`history_ui::preload`, `hover_channel`, `hover_guild`) : au survol d'un salon, d'un MP ou d'une icône de serveur, la première page est lue dans le cache des messages (mémoire, puis disque), mise en page sur un thread `phoenix-layout` et rangée dans `PhoenixApp::messages`. Au clic, la page est déjà en mémoire. L'appui de la souris précharge comme le `CHANNEL_PRELOAD` du client, sans ack (source dans `docs/parity/loading.md`). Sans page en cache, le survol lance seulement le GET en arrière-plan (sémaphore de 2). Au plus 24 pages préchargées ; la plus ancienne jamais ouverte est libérée.
- **Après READY**, les 8 salons les plus récents du cache disque sont préchargés, un toutes les 150 ms, 1,5 s après READY.
- **Hors du thread UI** : mise en page des pages plus anciennes (défilement vers le haut d'un long historique) et des rafraîchissements en arrière-plan, décodage des fonds de profil et des couleurs d'avatar.
- La première page résout les mentions avec le pseudo de serveur, comme `render_msg`.
- `PHX_NO_PRELOAD=1` remet l'ancien chemin, pour mesurer ; `channel_switch_frame` n'est plus compté sur un frame sans messages.

Mesures : `PHX_SWITCH_BENCH=6 int-bin/real_shots`, vrai compte, lecture seule, hors écran, 1280×800, build dev d'int-bin sous `phoenix-nice`, charge 4 à 5. Six serveurs, six salons du premier serveur et six MP, survol de 300 ms avant le clic (puis appui), même binaire :

| mesure | avant (`PHX_NO_PRELOAD=1`) | après |
|---|---|---|
| premières visites servies depuis la mémoire au clic | 0 / 18 | **18 / 18** |
| clic → messages dans l'état de l'app (`channel_messages_ready`) | lecture du cache sur le runtime + mise en page de 50 messages sur le thread UI (115 à 229 ms à froid, 8 à 15 ms à chaud, voir perf.md) | **0,0 à 0,3 ms** |
| mise en page d'une page hors écran (`page_layout_bg`) | 636 à 965 ms (chemin froid, sous charge) | 17 à 21 ms |
| clic → frame avec messages, serveur déjà visité, p50 (max) | 54 (142) ms | 51 (70) ms |
| même chose, salon / MP déjà visité | 41 (118) / 44 (49) ms | 49 (98) / 47 (56) ms |
| premier passage, p50 serveur / salon / MP | 1068 / 183 / 299 ms | 797 / 278 / 138 ms |
| application du snapshot puis de READY sur le thread UI | 8,1 puis 4,1 ms | 2,6 puis 5,8 ms |

Lecture : les messages sont là au clic dans tous les cas. Le premier passage en headless reste lent pour une autre raison : l'example exécute toutes les tâches GPUI sur un seul thread, donc le décodage des avatars, des emoji et des bannières du serveur ouvert pour la première fois passe dans le même frame. Dans l'app, ces décodages se font sur l'exécuteur d'arrière-plan. Ce chiffre ne se compare donc qu'entre deux runs headless. Le frame d'un changement déjà en mémoire (40 à 55 ms en dev) est le coût du tracé de la vue entière, soit 5 à 10 fois moins en release.

Reste à faire :
- tracer un changement de salon en release (`profile.bench`, cible 9 de perf.md) pour avoir le vrai temps du frame ;
- premier passage dans un serveur : préparer à l'avance la liste des membres (`rebuild_members`) et les icônes du haut de la liste des salons au survol de l'icône ;
- allocations par frame de défilement (cible 2 de perf.md), pour la fluidité sur un long historique.

### Démarrage, données et rendu

Les pistes déjà chiffrées sont dans `docs/perf.md` : repli des polices hors du démarrage, allocations par frame de défilement, frames au repos, minuteries et réveils, un seul runtime et un seul client HTTP, snapshot binaire pour le RESUME, budget des médias décodés, dépendances lourdes, profil optimisé. On les traite dans cet ordre, sauf si une nouvelle mesure en change le classement.

S'y ajoutent :
- **Préchargement** :
  - les salons avec mentions non lues après READY ;
  - le premier écran de chaque serveur survolé dans le rail ;
  - les profils et avatars des auteurs visibles.
- **Images et avatars** : ne plus montrer de cercle vide ni de place réservée qui se remplit ensuite. Décoder à la taille affichée, depuis le cache disque, avant le premier frame quand c'est possible.
- **Changements d'état visibles** (popouts, menus, modales) : la première ouverture ne doit pas être plus lente que les suivantes. Mesurer la première ouverture et la suivante, puis préparer à l'avance ce qui est froid.

## Comment ajouter un point

Une ligne par problème, dans la bonne section :
- ce qui se voit ou se mesure ;
- où, avec le fichier et la fonction ;
- la capture ou la mesure (une capture de données réelles reste hors du dépôt) ;
- les pistes.

Ne corrige pas pendant la phase de parité, sauf si le problème casse la parité elle-même.

## Audit du 29/11 : mesures avant et plan priorisé

### Conditions
- Machine chargée pendant tout l'audit (charge 14 à 18 : build release LTO en cours, autres rendus d'agents). Les temps de frame absolus sont gonflés ; les rapports entre scénarios et les comptes d'allocations restent valables.
- Profil dev : processus réel de l'utilisateur (binaire 7680ebe4, crates phoenix en opt-level 0), lu en lecture seule par `/proc` et `eu-stack` (40 échantillons de la pile du thread principal, 0,5 s d'écart), plus `int-bin/frames` (mock, hors écran, 1280×800) sous `phoenix-nice`.
- Profil release : installé à 18 h 51 (9d6de98c, 86 Mo, LTO fat, codegen-units 1, panic abort). Le processus de l'utilisateur tournait encore sur l'ancien binaire dev (inode supprimé) : les mesures release sur le vrai compte restent à faire au prochain lancement, avec les mêmes commandes.
- perf et heaptrack ne sont pas installés. Les piles viennent de `eu-stack`, les allocations de l'allocateur compteur de `examples/frames`.

### Mesures avant (dev)

| mesure | valeur |
|---|---|
| CPU au repos apparent, processus réel (20 s, deux relevés) | 9 % puis 22 % d'un cœur, dont 10,8 % sur le seul thread principal |
| part des échantillons du thread principal dans un tracé (prepaint/layout de toute la fenêtre) | 18 % (7/40), le reste en attente dans `Poller::wait` |
| RSS / pic (VmHWM) / PSS | 649 Mo puis 329 Mo / 705 Mo / 289 Mo |
| threads | 38 |
| `frames` idle : p50 / p95 / allocations / octets par frame | 52 / 140 ms, 12 095, 7,0 Mo |
| défilement du chat à la molette | p50 78 ms, p95 243 ms, 22 136 allocations, 10,6 Mo par frame, 300/300 frames au-dessus de 16 ms |
| défilement par crans | p50 25 ms, p95 90 ms, CPU 58 % |
| page par page | p50 17 ms, p95 24 ms |
| survol du rail | p50 0,02 ms, p95 18,8 ms, max 57 ms |
| survol du micro (Lottie) | p50 0,6 ms, p95 12,6 ms, max 125 ms |
| Lottie au repos | p95 0,05 ms (rien ne se redessine : correct) |

Les mesures vocales (plusieurs caméras, un stream), gateway et réseau n'ont pas pu être prises : le PC était saturé et l'utilisateur a demandé d'arrêter les mesures lourdes. Elles restent à faire avec `PHX_VOICE_*` de real_shots dans le salon vocal de test.

### Causes trouvées dans le code

1. **Une seule vue pour toute l'app.** `PhoenixApp` est la seule entité qui implémente `Render` (avec Splash, Tip et DraggedGuild). Les 1 293 `cx.notify()` du crate, dont le survol d'un message (`ui/chat.rs`, `avatar_deco::set_hover` puis `e.update(cx, |_, cx| cx.notify())`), reconstruisent donc le rail, la liste des salons, les membres, le chat et le compositeur. C'est ce que montrent les piles : 18 % du temps dans `Div::prepaint`/`request_layout` de la fenêtre entière, avec `members::member_row` et `server_bar::guild` dans des frames où seul le chat bouge. GPUI sait mettre une vue en cache (`AnyView::cached`, présent dans `vendor/gpui-pre/src/view.rs`).
2. **Travail fixe à chaque frame dans `PhoenixApp::render`** (`app.rs`) : une quinzaine de `sync` (thème, a11y, notifications, sons, effets, TTS, rich_input, auth), payés même quand rien n'a changé.
3. **Mesure des hauteurs de lignes** (`ui/chat/rows.rs`) : tant qu'il reste des lignes non mesurées, chaque frame en mesure pendant 3 ms puis appelle `request_animation_frame`, ce qui redessine toute la fenêtre jusqu'à la fin. À l'ouverture d'un long salon ou après un redimensionnement (la clé dépend de la largeur), ce sont des dizaines de frames complets.
4. **Minuterie de 1 s** (`app.rs`) : `cx.notify()` de toute l'app chaque seconde tant qu'un minuteur d'appel ou un cooldown de slowmode est actif. En vocal, c'est un rendu complet par seconde pour une ligne de texte.
5. **Scrutations** : la barre des tâches relit l'état de l'app toutes les 500 ms (`tray.rs`), le détecteur d'outils de stream lit tout `/proc` toutes les 5 s (`streamer.rs`).
6. **Vidéo** (`ui/call_view.rs`) : ffmpeg décode (hwaccel `auto`), mais la mise à l'échelle et la conversion en BGRA se font en logiciel dans ffmpeg (`scale…,format=bgra`), chaque image traverse un tube en BMP, puis le thread UI la recopie (`f.data.to_vec()`, ou une boucle par pixel pour l'aperçu caméra), crée un `RenderImage` neuf et le téléverse dans l'atlas. Chaque nouvelle image demande aussi un tracé de toute la fenêtre.
7. **Listes non virtualisées** : le chat et les membres sont des `list` GPUI ; la liste des salons (`ui/sidebar.rs`), le rail (`ui/server_bar.rs`) et les listes d'amis ne le sont pas. Sur un compte avec beaucoup de serveurs ou de salons, tous les éléments sont construits à chaque frame. `voice_sort_key` alloue deux `String` par membre vocal par frame.
8. **Profil de build** : l'utilisateur tournait jusqu'ici sur le profil dev (opt-level 0 pour phoenix), soit des temps de frame 5 à 10 fois plus longs que le release. C'est la première cause du ressenti « ça lague ». Pas d'allocateur dédié (`System`), alors que l'app fait 12 000 à 22 000 allocations par frame.

### Liste priorisée

Gain estimé sur le temps de frame en release, sauf mention. Risque visuel : nul si le pixel à pixel avant/après est identique.

| # | changement | gain | risque | effort |
|---|---|---|---|---|
| 1 | Toujours tourner en release (fait, 18 h 51) ; `[profile.bench]` (opt-level 2, sans LTO) pour int-bin et les mesures | ×5 à ×10 sur chaque frame | nul | faible |
| 2 | Découper `PhoenixApp` en vues cachées : rail, liste des salons, panneaux du bas, membres, en-tête, chat, compositeur ; notifier la seule vue concernée (survol d'un message → vue du chat) | −60 à −80 % du coût d'un frame de survol ou de défilement | moyen (état partagé à faire passer) | élevé, par étapes, une vue par commit |
| 3 | Notifier seulement quand l'état change vraiment (survol, minuterie 1 s → minuterie unique, `focus_ring::sync`) | CPU au repos vers 0 % | faible | faible |
| 4 | Mesure des lignes : sur l'exécuteur de fond ou dans un frame sans tracé complet, sinon budget par frame plus petit hors du défilement | supprime les rafales de frames à l'ouverture d'un salon et au redimensionnement | faible | moyen |
| 5 | Allocateur mimalloc dans le binaire | −10 à −20 % du temps de frame (12 à 22 k allocations par frame) | faible (RSS à surveiller) | faible |
| 6 | Garder les entrées des lignes de message (auteur, texte mis en forme, réactions) dans `RenderedMessage` ; `SharedString` au lieu de `String` | −50 % d'allocations par frame de défilement | faible | moyen |
| 7 | Vidéo : conversion sur l'exécuteur de fond, tampon réutilisé, sortie `rawvideo` au lieu de BMP, puis texture mise à jour en place (patch GPUI) ou YUV→RGB dans un shader | −1 copie pleine taille par image et par tuile, thread UI libéré | moyen | moyen à élevé |
| 8 | Virtualiser la liste des salons, le rail et les amis (`list`/`uniform_list` avec hauteurs connues) | coût fixe par frame indépendant de la taille du compte | moyen (défilement à recomparer) | moyen |
| 9 | Barre des tâches poussée au lieu de scrutée ; scan `/proc` par inotify ou toutes les 30 s | −2 réveils/s | nul | faible |
| 10 | Throttling hors focus : pas d'animation ni de vidéo plus vite que 1 i/s quand la fenêtre est cachée ou masquée | CPU fenêtre en arrière-plan | faible | faible |
| 11 | Pistes déjà chiffrées dans `docs/perf.md` (cibles 4 à 8 : un runtime, un client HTTP, snapshot binaire, budget médias 64 Mio, dépendances lourdes) | RSS −50 à −100 Mo, démarrage −200 ms | faible | moyen |
| 12 | PGO (cargo-pgo) sur un parcours enregistré ; mold pour le lien | −10 % CPU / lien plus court | nul | moyen |

`panic = "abort"`, LTO fat et `codegen-units = 1` sont déjà dans `[profile.release]`.

### Garde-fous
- Chaque commit d'optimisation passe un pixel à pixel avant/après : mêmes vues `real_shots` (dpr 1,5, mêmes dimensions, même salon, mêmes états de survol et de menu) et `views`/`content_shots` en démo, différence exigée nulle (`scripts/compare/compare.py`, seuil 0). Une différence non nulle bloque le commit.
- Les tests GPUI existants (`chat_list_tests.rs`, etc.) doivent passer sans changement d'attente.
- Mesure avant et après, en release ou `profile.bench`, sur une machine au repos (charge < 2), une seule mesure à la fois. Les chiffres vont dans `docs/perf.md`.
- Une seule optimisation par commit.

### Mesures restant à faire (mêmes commandes, release)
- `/proc` + `eu-stack` sur le processus release de l'utilisateur au repos, fenêtre visible puis masquée.
- `frames` et `bench` en `profile.bench`.
- real_shots `PHX_VOICE_CAMERA`, `PHX_VOICE_STREAM`, `PHX_STREAM_WATCH` dans le salon vocal de test : temps de frame et CPU par tuile.
- `PHX_TIMINGS=1` : gateway, REST, médias, changement de salon.
- `PHX_FRAME_TRACE=1` : chaque seconde où la fenêtre dessine, nombre d'images et fichier:ligne des `notify`, `refresh` et `request_animation_frame` qui les ont demandées, plus la durée de chaque pause sans image (`[frame-trace] idle …`). Au repos il ne doit rien afficher.

## Profil `bench` et réglages du release (29/11)

- `[profile.bench]` hérite du release (opt-level 3, `panic = "abort"`) avec LTO thin, 16 unités de code et les tables de lignes (`debug = "line-tables-only"`, `strip = "none"`) : binaire optimisé que `perf`, `eu-stack` et les piles de panique savent lire, compilé bien plus vite que le release (LTO fat, une unité). Commande : `cargo build --profile bench -p phoenix-shots --example frames` (sortie dans `target/bench/`), lancée par l'intégrateur ou sous `phoenix-nice`, un seul target.
- `[profile.release]` a déjà LTO fat, `codegen-units = 1`, `panic = "abort"` et opt-level 3. Le seul `catch_unwind` du dépôt est dans `examples/real_probe.rs` : avec `panic = "abort"` (release et bench) il ne rattrape plus rien, à compiler en dev si on en a besoin.
- Non changé faute de mesure : LTO fat contre thin sur le binaire final, `target-cpu`. Un `target-cpu=x86-64-v3` exclurait les CPU sans AVX2 (Phoenix est distribué en binaire) ; `x86-64-v2` reste portable sur tout x86-64 depuis 2009. Ces drapeaux passent par `RUSTFLAGS`/`.cargo/config.toml`, donc ils touchent aussi l'intégrateur : à mesurer d'abord avec `frames` en profil bench (p50/p95 ms par image, mêmes scènes), puis à proposer seulement si le gain dépasse le bruit. PGO après.

## Rail des serveurs : lignes hors vue (29/11)

La liste des salons et la liste des membres sont des `list` GPUI (seules les lignes visibles sont construites). Le rail restait une colonne complète : chaque frame construisait tous les serveurs et dossiers (icône, masque, pastilles, badge vocal, cibles de glisser-déposer). Maintenant, une ligne de serveur ou un dossier fermé situé à plus d'une hauteur de vue au-dessus ou au-dessous de la zone visible est remplacé par une cale vide de même hauteur (`ICON` ou `FOLDER`). Les index des enfants, la hauteur du contenu, la barre de défilement et les pilules de mentions hors vue restent identiques. Pas de cale pendant un glisser-déposer, avec l'accessibilité active, au premier frame (pas encore de positions) ni pour les dossiers ouverts.
### Vues en cache (29/11, `ui/region.rs`)
- Le rail, la liste des salons et la zone principale (chat, membres, pages, vue d'appel) sont des entités `Region` rendues avec `Entity::cached` et un style de taille fixe calculé à la racine. Chaque région observe `PhoenixApp` : tout `cx.notify()` de l'app les redessine toutes, comme avant. Un `notify` ciblé sur une région (survol GPUI `.hover()`, défilement, `request_animation_frame` dans la région, `region::notify_pane`) ne redessine que la racine et cette région ; les autres sont rejouées depuis le cache.
- Les balayages par frame (`states::begin_frame`, cadres de l'`lru` d'images, `profile_fx::sweep`) n'avancent qu'après une frame où toutes les régions placées ont été rendues, sinon une région rejouée perdrait son survol ou ses images.
- Les cellules de sélection et le menu contextuel actif sont étiquetés avec la vue qui les a peints : une région rejouée les garde, une région qui se redessine remplace seulement les siens.
- Le contenu d'une région est rendu pendant le prepaint (pas pendant `PhoenixApp::render`) : un état écrit par le rendu d'une région n'est lu par le reste de la racine qu'à la frame suivante. Le panneau du bas (hauteur dépendant du contenu) et la barre de titre (elle publie la taille de la fenêtre pour le reste du rendu) restent dans la racine.
- Un `cx.notify()` de l'app émis pendant le rendu ne réveille pas les observateurs (comportement GPUI). Pour redessiner après coup, passer par `cx.defer` comme `focus_ring::sync`.

## Allocateur mimalloc (01/12, cible 5)

- Historique : `discord-phoenix` et l'example `frames` ont utilisé `mimalloc::MiMalloc`, puis le build par défaut est revenu à glibc (RSS plus bas ici). `crates/phoenix-base/src/alloc.rs` garde l'allocateur Phoenix (mimalloc 3, purge immédiate) en option `--features mimalloc`. Le réglage glibc `mallopt(M_ARENA_MAX, 1)` est appliqué par `phoenix-base/src/memory.rs` pour le build par défaut.
- A/B au repos (12/12, `frames 2000` mock, build dev, `MALLOC_ARENA_MAX=1`) : glibc 607 Mo au chargement et 664 Mo après `malloc_trim` contre 637 Mo et 703 Mo pour l'allocateur Phoenix après `mi_collect` ; les temps de frame restent dans le bruit. glibc reste le défaut Linux, l'allocateur Phoenix reste pour musl et les A/B.
- Profils Cargo : déjà au maximum utile. `[profile.dev.package."*"]` opt-level 2 sans debug, `[profile.dev]` debug line-tables-only, `dev-fast` (Cranelift, voir DEV_LOOP.md), release LTO fat + codegen-units 1 + panic abort + strip. Rien d'autre retenu sans mesure.
- La mesure A/B au repos est faite (voir ci-dessus) ; prochaine étape éventuelle : un profil `heaptrack`/`perf` sur une vraie session, pas disponible sur cette machine (`perf_event_paranoid = 3`).

## Dépendances lourdes et coûts par frame (01/12)

Mesure : `cargo check -p phoenix-app --bin discord-phoenix --timings` sur une cible vide dédiée (`phoenix-nice`, 2 jobs) : 993 unités, 17 min 09 s, 2 027 s cumulées. `check` plutôt que `build` faute de place sur /home (6 Go libres, la cible a pris 2,5 Go).

| Unité | Temps | Origine | Allègement possible |
|---|---|---|---|
| audiopus_sys 0.1.8 (build script) | 90 s | phoenix-voice → audiopus | compile libopus depuis les sources car `libopus-dev` (.pc) n'est pas installé ; avec le paquet, pkg-config lie la lib système. Changement d'empaquetage, pas de code |
| syn 2 + syn 3 | 50 + 49 s | syn 3 tiré par async-recursion (zbus 5, fork gpui) | aucun côté Phoenix |
| zbus_macros 4 / 5 / 6 | 26 + 47 + 23 s | 4 : keyring (async-secret-service) ; 5 : gpui (ashpd, accesskit) ; 6 : notify-rust | 3 versions de zbus. Passer keyring sur zbus 5 demande keyring 4 (API différente, stockage du jeton : à tester à part) |
| zstd-sys (build script) | 46 s | phoenix-api → zstd-safe (`default-features = false` déjà) | même cas que libopus : `libzstd-dev` + feature `pkg-config` |
| derive_more, strum, schemars, gpui-pre-macros, html5ever | 17 à 39 s chacun | fork gpui / gpui-component | à traiter dans le fork, pas ici |
| serde-saphyr | 22 s | rust-i18n (macro, lecture des YAML à la compilation) | aucun |

Dépendances directes : déjà réduites par le lot deps-trim (reqwest, chrono, image, tokio-tungstenite, zstd-safe en `default-features = false`). Les dernières sans réglage (`futures`, `regex`, `serde_json`, `notify-rust`) n'économisent rien : les mêmes features sont déjà tirées par gpui ou phoenix-voice. Aucun changement Cargo retenu.

Coûts par frame relevés dans le rendu (environ 30 lignes de message, 40 membres) :

| Fichier:ligne | Coût | État |
|---|---|---|
| `phoenix-app/src/ui/chat.rs` (auteur de la réponse) | `format!` + 2 `to_string()` par ligne de réponse | corrigé : allocation seulement pour le préfixe « @ » |
| `phoenix-members-ui/src/view.rs` (en-tête de groupe) | `trim().to_string()` par en-tête | corrigé : nom déplacé sans copie s'il n'a pas d'espaces |
| `phoenix-app/src/ui/chat.rs:1155` | `markdown::parse` + `preview_with_mentions` chaque frame quand la cible de la réponse n'est pas chargée | corrigé : cache par (id, hash du texte), vidé par `rerender_matching` et au changement de style |
| `phoenix-app/src/ui/chat.rs:1048`, `phoenix-chat-ui/src/row.rs:230` | mode compact : clone de tout le `RichText`, 2 mesures de texte, `format!` | corrigé : `indent_rich_cached`, préfixe et runs mis en cache par (id, bloc, débordement, génération de style), vérifiés sur le texte source |
| `phoenix-app/src/app/members.rs:180` | `member_user` clone un `User` complet, 1 à 2 fois par ligne | non fait : seulement pour les membres avec avatar, déco ou plaque de serveur, et ce clone ne fait que des incréments d'`Arc` (plus le `Vec` de `name_style`). Le supprimer demande un autre type de retour sur ~40 appels ou une arène `unsafe` |
| `phoenix-app/src/ui/chat.rs:1003` | `author_role_style` / `author_role_dot` : 3 à 4 parcours des rôles par ligne | corrigé : rôle coloré le plus haut mis en cache par (serveur, hash des rôles du membre, génération), invalidé par `roles_changed` (READY, GuildRoles, GuildCreate, déconnexion) |
| `phoenix-app/src/ui/chat.rs:1149` | parcours des 64 derniers messages pour le pseudo de l'auteur cité | non fait : seulement quand ni le message ni la liste des membres n'ont de pseudo, au plus 64 comparaisons de `u64` par réponse visible (`docs/optimization/2026-12-10-chat.md`) |
| `phoenix-app/src/ui/server_bar.rs:20` | rail reconstruit à chaque rendu (HashSet, Vec par dossier, `find` O(serveurs × dossiers)) | corrigé : `rail_entries` en cache derrière une empreinte (ids et noms des serveurs, dossiers, dossiers ouverts) |
| `phoenix-nav-ui/src/sidebar_list.rs:36` | tri des utilisateurs vocaux : `to_lowercase` + `id.to_string()` par clé | non fait : clé numérique possible, mais l'ordre change si deux noms égaux ont des ids de longueurs différentes |
| `phoenix-members-ui/src/view.rs:262` | `group_name` parcourt deux fois les rôles par en-tête | à faire |

Parité des lots ci-dessus : exemples `views` (6 scènes, avec et sans `PHX_MOCK_FOLDERS`) et `screenshot` (normal et `PHX_COMPACT`), sous Xvfb avec `PHX_FIXED_NOW`, identiques au pixel près avant et après. La scène `guild-menu` avec dossiers varie parfois d'un lancement à l'autre, sur les deux binaires.

## Release CPU, Discord cache scans and dependencies (10/12)

Details and numbers: `docs/optimization/2026-12-10-release-cpu.md`.

| Item | Before | After |
|---|---|---|
| Backend CPU, 620-event replay (dev) | 676 ms | 384 ms |
| Backend allocations per event | 815 | 295 |
| GUILD_MEMBER_LIST_UPDATE adapt (dev) | 1194 us, 2300 allocations | 275 us, 690 allocations |
| VOICE_STATE_UPDATE UI allocations | 20,145 | 8,017 |
| SESSIONS_REPLACE redraw allocations | 19,577 | 2 |
| Discord cache scan (31,547 files) | full header pass each time: 0.7 s warm, 8.9 s cold, about 14 scans at start-up | `read_dir` (36 ms) + index |
| `notify_prefs()` | deep copy of every guild's settings, also while rendering | `Arc` clone |
| Unused dependencies | tokio, reqwest, tracing-subscriber in phoenix-app, tokio in phoenix-modals-ui | removed |

What is left of the UI cost per event is the redraw itself (about 8,000
allocations for a full window redraw in the bench), which belongs to the
frame time work.

## Scrolling and frame time (10/12 night)

Details, method and pixel checks: `docs/optimization/2026-12-10-scroll.md`. GPUI side:
`docs/gpui-patches.md` sections 30 and 31.

Dev build of `frames 2000`, cached scenarios (the realistic ones: only what changed is drawn
again), before the night → after the three batches:

| Scenario | CPU ms / frame | Allocations / frame |
|---|---|---|
| `scroll_chat_wheel_cached` | 36.1 → 13 to 19 | 11 681 → about 4 770 |
| `scroll_members_cached` | 23.0 → 13.0 | 8 042 → 3 820 |
| `scroll_channels_cached` | 20.2 → about 11 | 7 068 → about 3 400 |
| `scroll_rail_cached` | 6.9 → 5.5 | 2 293 → 1 722 |

Release (shared bench build `2f40477b4`): `scroll_chat_wheel_cached` p95 11 to 12 ms,
`scroll_members_cached` 5 to 6 ms, `scroll_channels_cached` 4 to 5 ms, live chat scroll
(`scroll_chat_notches`) p95 13 to 17 ms against 54 to 55 ms for the 29/11 release. The 16 ms
target is met for the chat, member list and channel list scrolls.

What changed: nested cached views are replayed when clean, the chat rows, the channel header,
the composer, the user panel and the title bar are their own cached regions, cached views can
take their height from their content (`cached_fit`), list heights are read in one pass, glyph
raster bounds are bounded, and the channel list scroll no longer redraws the whole app.

Left: every visible row of the list being scrolled is still rebuilt each frame (40 to 50 % of a
scroll frame). Replaying rows at a new offset would need GPUI to move primitives, hitboxes and
the bounds captured by listeners, and hover would need per-row views notified with the
messages region. Glyph tiles in the sprite atlas are never freed; freeing them safely needs the
tiles replayed by cached views to count as used.
## Only what is on screen stays in memory (10/12 and 11/12)

Details, inventory and method: `docs/optimization/2026-12-10-ram-visible.md`.

Dev `real_shots` soak on the real account, read only: 30 channel
switches, then one minute idle, jemalloc heap profile at the end. Before is
main at 16:31 on 10/12 (no change of this series), after is main with the
first two batches.

| Item | Before | After |
|---|---|---|
| RSS after 30 switches | 591 MB | 571 MB |
| RSS after one minute idle | 584 MB | 560 MB |
| Live heap after 30 switches | 194 MB | 186 MB |
| Channels with history kept by the app | 32 (610 messages) | 2 (2 messages) |
| Nameplate masks | 14.9 MiB | 2.1 MiB |
| serde_json trees (lottie icons and the rest) | 15.6 MiB | 8.6 MiB |
| Copies of messages in backend pages | 5.8 MiB | 0 |
| REST requests on hover | one page per hovered server or channel | 0 |

Taffy and the GPUI element arena grew by 27 MiB between the two builds
of main; that comes from GPUI changes merged in between, not from this
series, and hides part of the gain in the RSS line.

