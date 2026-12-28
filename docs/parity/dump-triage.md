# Reference dump triage

Measured 2026-12-09 with `scripts/parity/compare_dumps.py` over every entry of `dump_map.json` (141 dumps), `int-bin` at 3d645232b.

Before the fixes of this batch: **1806/2415 elements OK**.

Cause classes:

- **gap**: paired element off by more than 1 px or with a style difference. Can be a real UI gap or demo data.
- **false-match**: a `text` or `label` pairing joined unrelated nodes (sidebar channel names, title text spans against full title boxes, button labels against their spans). Fix in the comparator, not in the UI.
- **stale**: the dump was captured with an older layout (sidebar at x 72 with members hidden); refresh the dump.
- **unmapped**: the element is missing on one side; add ui_tree tags or pairs.

Fixed in this batch: Account Edit buttons (md size), search options popout border box, automation host window buttons (`PHX_CSD=1`, so title-bar anchored popouts like the inbox sit where the client puts them).

| dump | OK/total | classes | main cause |
|---|---|---|---|
| `vanilla-call-view.json` | 9/35 | gap:15 unmapped:8 false-match:3 | demo-data: the dump is streaming (screen button has a caret, voice panel 223 px tall); call-bar pairs the wrapper, dump pairs bottomControls (824 px with 20 px sides): mapping |
| `vanilla-self-popout-status-hover.json` | 1/25 | stale:12 false-match:10 unmapped:2 | stale-dump: older layout (sidebar at x 72, members hidden, chat 905 px); popout rows 51 px lower = demo profile content |
| `vanilla-self-popout.json` | 2/25 | stale:11 false-match:10 unmapped:2 | stale-dump: same older layout as above |
| `vanilla-modal-custom-status.json` | 7/29 | stale:10 false-match:10 unmapped:2 | stale-dump (layout); save button 40.7 vs 39 = 1 px border vs 0.67 px hairline at dpr 1.5 |
| `vanilla-voice-channel-chat.json` | 7/24 | unmapped:8 gap:6 false-match:3 | unmapped header/members in the voice chat scene |
| `vanilla-menu-guild.json` | | | recaptured 2026-12-09, see context-menus.md |
| `vanilla-settings-01-Compte.json` | 9/24 | false-match:10 gap:5 | REAL GAP fixed: Edit buttons were sm (32 px, 14 px text), client uses md (38 px + border, 16 px); title widths are text-node false matches |
| `vanilla-inbox-0.json` | 11/24 | gap:11 false-match:2 | harness fixed: automation host drew no window buttons, so the inbox anchored 117 px further right; popout height 594 vs 465 and friend-request badge = demo data |
| `vanilla-server-profile.json` | 1/14 | unmapped:11 false-match:2 | unmapped: server profile editor is not paired yet |
| `voice-channel-context-menu.json` | 14/27 | unmapped:9 gap:2 false-match:2 | unmapped scene elements; menu rows themselves pass |
| `event-step1.json` | 0/12 | unmapped:9 gap:2 false-match:1 | unmapped: ui_tree does not expose the event modal |
| `vanilla-inbox-4.json` | 11/23 | gap:10 false-match:2 | same as inbox-0 |
| `vanilla-inbox-1.json` | 11/23 | gap:10 false-match:2 | same as inbox-0 |
| `vanilla-inbox-2.json` | 11/23 | gap:10 false-match:2 | same as inbox-0 |
| `vanilla-inbox-3.json` | 11/23 | gap:10 false-match:2 | same as inbox-0 |
| `vanilla-menu-guild-other.json` | | | recaptured 2026-12-09, see context-menus.md |
| `vanilla-modal-create-guild.json` | 0/11 | false-match:10 gap:1 | false-match: sidebar text pairs from an older dump layout; modal-card bg/radius is a style read on a transparent wrapper |
| `vanilla-modal-join-guild.json` | 0/11 | false-match:10 gap:1 | same as create-guild |
| `search-date-calendar.json` | 0/11 | unmapped:11 | unmapped: date filter popouts have no pairs |
| `search-date-field.json` | 0/11 | unmapped:11 | unmapped |
| `search-date-operator.json` | 0/11 | unmapped:11 | unmapped |
| `search-date-picker.json` | 0/11 | unmapped:11 | unmapped |
| `search-date.json` | 0/11 | unmapped:11 | unmapped |
| `vanilla-friends-all.json` | 27/37 | gap:9 unmapped:1 | demo-data: pending badge widens the tab, demo guild order moves rail icons; section/name widths are text-node false matches |
| `vanilla-friends-online.json` | 27/37 | gap:9 unmapped:1 | same as friends-all |
| `vanilla-forum-post-sidebar.json` | 2/10 | gap:4 unmapped:4 | stale-dump: captured with the post sidebar open at another width (header 384 px) |
| `vanilla-guild-text-groups.json` | 3/11 | false-match:6 gap:2 | false-match: Account buttons paired to one dump node, settings nav shifted by the dump scroll |
| `vanilla-shop-hover.json` | 4/12 | unmapped:5 gap:2 false-match:1 | unmapped: same |
| `vanilla-shop.json` | 4/12 | unmapped:5 false-match:2 gap:1 | unmapped: shop cards are not tagged in ui_tree |
| `nitro-home.json` | 4/11 | gap:6 false-match:1 | 1.2 px vertical offset at dpr 1.25 (rounding of the content top), small |
| `vanilla-nitro-home.json` | 4/11 | gap:5 false-match:2 | same as nitro-home |
| `vanilla-profile-picker-effect.json` | 1/8 | false-match:5 unmapped:2 | false-match: button labels paired to their text spans; settings shell not tagged in the picker |
| `vanilla-profile-picker-frame.json` | 1/8 | false-match:5 unmapped:2 | same as picker-effect |
| `vanilla-profile-popout.json` | 12/19 | gap:7 | demo-data: profile content differs |
| `vanilla-settings-16-3.json` | 11/17 | gap:6 | 1.2 px vertical offset at dpr 1.25, small |
| `vanilla-profile-picker-decoration.json` | 1/7 | false-match:4 unmapped:2 | same |
| `vanilla-profile-picker-nameplate.json` | 1/7 | false-match:4 unmapped:2 | same |
| `vanilla-search-popout-2.json` | 12/18 | gap:6 | REAL GAP fixed: popout border was an overlay, client border is inside the 356 px box, content was 1.3 px off |
| `vanilla-settings-04-Notifications.json` | 21/27 | false-match:6 | false-match: title text-node widths |
| `vanilla-thread-channel.json` | 5/11 | gap:5 unmapped:1 | demo-data: thread content differs |
| `vanilla-settings-06c-Facturation-real.json` | 13/18 | gap:3 false-match:2 |  |
| `vanilla-settings-profile-editor.json` | 8/13 | false-match:3 unmapped:2 |  |
| `search-popout-vanilla.json` | 9/13 | gap:2 false-match:2 |  |
| `vanilla-friends-pending.json` | 11/15 | gap:4 |  |
| `vanilla-guild-chat-busy.json` | 24/28 | gap:4 |  |
| `vanilla-dm-start.json` | 32/36 | gap:3 unmapped:1 |  |
| `vanilla-guild-text.json` | 27/31 | gap:2 unmapped:2 |  |
| `vanilla-settings-profile-editor-activity.json` | 0/4 | unmapped:2 gap:1 false-match:1 |  |
| `vanilla-settings-profile-editor-scrolled.json` | 1/5 | unmapped:2 false-match:2 |  |
| `vanilla-settings-profile-editor-switcher.json` | 1/5 | unmapped:2 false-match:2 |  |
| `vanilla-settings-15-Dveloppeur.json` | 11/15 | gap:2 false-match:2 |  |
| `vanilla-account-popout.json` | 11/14 | false-match:2 gap:1 |  |
| `vanilla-forum.json` | 7/10 | unmapped:3 |  |
| `vanilla-settings-08b-Apparence.json` | 23/26 | gap:2 false-match:1 |  |
| `vanilla-picker-emoji.json` | 21/24 | false-match:2 gap:1 |  |
| `vanilla-dm-profile-panel.json` | 25/28 | gap:2 unmapped:1 |  |
| `vanilla-forum-new-post.json` | 7/10 | unmapped:3 |  |
| `vanilla-picker-gif.json` | 16/19 | false-match:2 gap:1 |  |
| `vanilla-picker-sticker.json` | 16/19 | false-match:2 gap:1 |  |
| `vanilla-pins.json` | 11/14 | false-match:2 gap:1 |  |
| `vanilla-search-popout.json` | 11/14 | false-match:2 unmapped:1 |  |
| `vanilla-threads.json` | 11/14 | false-match:2 gap:1 |  |
| `vanilla-lightbox-hover.json` | 11/14 | gap:2 false-match:1 |  |
| `vanilla-lightbox.json` | 11/14 | gap:2 false-match:1 |  |
| `vanilla-menu-custom-emoji.json` | 26/29 | false-match:2 gap:1 |  |
| `vanilla-account-status-sub.json` | 11/13 | false-match:2 |  |
| `vanilla-friends-addfriend.json` | 17/19 | gap:2 |  |
| `vanilla-group-dm.json` | 12/14 | gap:1 false-match:1 |  |
| `vanilla-menu-image.json` | 30/32 | false-match:2 |  |
| `vanilla-menu-link.json` | 29/31 | false-match:2 |  |
| `vanilla-menu-message-addreaction.json` | 30/32 | gap:1 false-match:1 |  |
| `vanilla-settings-07d-VoixVido-850.json` | 12/14 | gap:1 false-match:1 |  |
| `vanilla-settings-08-Apparence.json` | 23/25 | gap:2 |  |
| `vanilla-apps-launcher.json` | 11/13 | false-match:2 |  |
| `vanilla-dm.json` | 33/35 | gap:2 |  |
| `vanilla-home-friends.json` | 26/28 | gap:2 |  |
| `vanilla-quickswitcher.json` | 11/13 | false-match:2 |  |
| `vanilla-reply-bar.json` | 9/11 | gap:2 |  |
| `vanilla-settings-02-Donnesetconfid.json` | 21/23 | false-match:2 |  |
| `vanilla-settings-05b-Nitro-loaded.json` | 11/13 | false-match:2 |  |
| `vanilla-settings-14b-Connexions-top.json` | 12/14 | gap:1 false-match:1 |  |
| `vanilla-settings-16-2.json` | 13/15 | gap:2 |  |
| `vanilla-tooltip-header.json` | 11/13 | false-match:2 |  |
| `vanilla-menu-channel-notify.json` | 28/30 | false-match:2 |  |
| `vanilla-menu-dm.json` | 23/25 | gap:1 false-match:1 |  |
| `vanilla-profile-modal-tab1.json` | 15/17 | gap:2 |  |
| `search-add-date.json` | 13/14 | false-match:1 |  |
| `vanilla-menu-group-dm.json` | 19/20 | gap:1 |  |
| `vanilla-settings-07-VoixVido.json` | 12/13 | gap:1 |  |
| `vanilla-settings-07b-VoixVido-440.json` | 12/13 | gap:1 |  |
| `vanilla-settings-07c-VoixVido-1250.json` | 12/13 | gap:1 |  |
| `vanilla-settings-09-Accessibilit.json` | 21/22 | gap:1 |  |
| `vanilla-menu-emoji.json` | 27/28 | false-match:1 |  |
| `vanilla-settings-06-Facturation.json` | 11/12 | false-match:1 |  |
| `vanilla-status-popout.json` | 12/13 | unmapped:1 |  |
| `vanilla-settings-10-Systme.json` | 21/22 | false-match:1 |  |
| `vanilla-settings-12-Jeuxenregistrs.json` | 12/13 | gap:1 |  |
| `vanilla-settings-14-Applicationsco.json` | 12/13 | gap:1 |  |
| `vanilla-settings-16-1.json` | 13/14 | gap:1 |  |
| `vanilla-jump-present.json` | 13/14 | false-match:1 |  |
| `vanilla-members.json` | 27/28 | gap:1 |  |
| `vanilla-menu-category.json` | 19/20 | gap:1 |  |
| `vanilla-profile-modal-board.json` | 11/12 | unmapped:1 |  |
| `search-more-filters.json` | 11/11 |  |  |
| `threads-popout-live.json` | 12/12 |  |  |
| `vanilla-guild-menu.json` | 11/11 |  |  |
| `vanilla-guild-notifications-modal.json` | 19/19 |  |  |
| `vanilla-menu-folder.json` | 16/16 |  |  |
| `vanilla-menu-member-1.json` | 19/19 |  |  |
| `vanilla-menu-member-2.json` | 26/26 |  |  |
| `vanilla-menu-member-5.json` | 25/25 |  |  |
| `vanilla-menu-member-roles.json` | 36/36 |  |  |
| `vanilla-menu-member.json` | 27/27 |  |  |
| `vanilla-menu-message-reminder.json` | 33/33 |  |  |
| `vanilla-menu-message.json` | 26/26 |  |  |
| `vanilla-menu-thread.json` | 18/18 |  |  |
| `vanilla-message-requests.json` | 3/3 |  |  |
| `vanilla-announcement.json` | 11/11 |  |  |
| `vanilla-confirm-leave.json` | 12/12 |  |  |
| `vanilla-events-modal.json` | 11/11 |  |  |
| `vanilla-guild-privacy-modal.json` | 19/19 |  |  |
| `vanilla-settings-03-Permissionsdem.json` | 12/12 |  |  |
| `vanilla-settings-05-Nitro.json` | 11/11 |  |  |
| `vanilla-settings-11-Langueetheure.json` | 12/12 |  |  |
| `vanilla-settings-13-Confidentialit.json` | 21/21 |  |  |
| `vanilla-threads-lrer.json` | 12/12 |  |  |
| `vanilla-tooltip-guild.json` | 12/12 |  |  |
| `vanilla-topic-modal.json` | 11/11 |  |  |
| `vp-legacy-hover.json` | 11/11 |  |  |
| `vp-legacy-playing.json` | 11/11 |  |  |
| `vanilla-menu-channel.json` | 24/24 |  |  |
| `vanilla-browse-channels-hover.json` | 2/2 |  |  |
| `vanilla-browse-channels-noresult.json` | 2/2 |  |  |
| `vanilla-browse-channels.json` | 2/2 |  |  |
| `vanilla-channels-roles.json` | 2/2 |  |  |
| `vanilla-profile-modal-tab2.json` | 12/12 |  |  |
| `vanilla-profile-modal-tab3.json` | 12/12 |  |  |
| `vanilla-profile-modal-tab4.json` | 12/12 |  |  |
| `vanilla-server-guide.json` | 2/2 |  |  |
| `vanilla-voice-sidebar.json` | 11/11 |  |  |
