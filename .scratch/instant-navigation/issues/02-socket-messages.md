# 02 — Jellyfin socket: message types and parsing

**What to build:** The pure, network-free half of listening to the server: the types for the server's WebSocket messages, a parser from one text frame to those types, and a helper that applies watched/favorite changes to a list of `Item`s. Ticket 03 adds the connection; tickets 05 and 06 use the types. Nothing calls this code yet, so the app behaves exactly as before.

**Model:** haiku

**Blocked by:** None.

**Status:** done. The navigation-only snapshot passed `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and all 127 tests. The five parser/helper tests pass; the same patch also wires the socket into the app.

**Read first:** `PLAN.md` → "Facts worth knowing" (the envelope, `UserDataChanged`, `LibraryChanged`, `ForceKeepAlive`, Guid format), `src/jellyfin/mod.rs` (module list and re-exports), `src/jellyfin/types.rs` (`struct Item`, `struct UserData` and their serde attributes; the `#[cfg(test)] mod tests` at the bottom for test style).

## Steps

1. Create `src/jellyfin/socket.rs`. Start it with a one-line module doc: `//! Jellyfin's WebSocket: change notifications pushed by the server (see .scratch/instant-navigation/PLAN.md).`
2. Add these public types:

   ```rust
   /// What the app hears from the server's socket.
   #[derive(Clone, Debug, PartialEq)]
   pub enum ServerEvent {
       /// Socket open. `reconnected` is true after a drop, when events may have been missed.
       Connected { reconnected: bool },
       /// Socket lost; the app falls back to reloading on navigation until `Connected`.
       Disconnected,
       /// Watched, favorite or resume state changed for these items.
       UserDataChanged(Vec<UserDataChange>),
       /// Items or folders were added, removed or updated.
       LibraryChanged(LibraryChange),
   }

   #[derive(Clone, Debug, PartialEq)]
   pub struct UserDataChange {
       /// Normalised with `normalize_id`.
       pub item_id: String,
       pub data: UserData,
   }

   #[derive(Clone, Debug, Default, PartialEq)]
   pub struct LibraryChange {
       /// Every id the message names (items, folders, collection folders), normalised.
       pub ids: Vec<String>,
   }
   ```

   `UserData` needs `PartialEq` for this: add `PartialEq` to its `#[derive(...)]` in `types.rs` (all its fields support it).
3. Add the parser's output type, private to the jellyfin module tree:

   ```rust
   /// One parsed text frame.
   #[derive(Debug, PartialEq)]
   pub(super) enum Incoming {
       /// The server's keep-alive window in seconds; send `KeepAlive` every half of it.
       ForceKeepAlive(u64),
       Event(ServerEvent),
   }
   ```

4. Add `pub fn normalize_id(id: &str) -> String`: removes `-` and lowercases ASCII. Doc: `/// Jellyfin ids as \`Item::id\` holds them: 32 lowercase hex digits, no dashes.`
5. Add `pub(super) fn parse(text: &str) -> Option<Incoming>`. Use private serde structs, all `#[derive(Deserialize)]` with `#[serde(rename_all = "PascalCase")]`:

   ```rust
   struct Envelope { message_type: String, #[serde(default)] data: serde_json::Value }
   struct UserDataInfo { #[serde(default)] user_data_list: Vec<UserDataEntry> }
   struct UserDataEntry { item_id: String, #[serde(flatten)] data: UserData }
   struct LibraryUpdate {
       #[serde(default)] folders_added_to: Vec<String>,
       #[serde(default)] folders_removed_from: Vec<String>,
       #[serde(default)] items_added: Vec<String>,
       #[serde(default)] items_removed: Vec<String>,
       #[serde(default)] items_updated: Vec<String>,
       #[serde(default)] collection_folders: Vec<String>,
   }
   ```

   Logic:
   - Deserialize `Envelope` with `serde_json::from_str`; on error return `None`.
   - `match envelope.message_type.as_str()`:
     - `"ForceKeepAlive"` → `envelope.data.as_u64()`, `Some(Incoming::ForceKeepAlive(secs))`; a missing or non-number `Data` returns `None`.
     - `"UserDataChanged"` → `serde_json::from_value::<UserDataInfo>(envelope.data).ok()?`, map each entry to `UserDataChange { item_id: normalize_id(&entry.item_id), data: entry.data }`, return `Event(UserDataChanged(list))`. An empty list returns `None` (nothing to do).
     - `"LibraryChanged"` → `serde_json::from_value::<LibraryUpdate>(...)`, chain all six arrays, `normalize_id` each, sort and `dedup`, return `Event(LibraryChanged(LibraryChange { ids }))`. Empty → `None`.
     - anything else (`KeepAlive`, `Sessions`, `Play`, `GeneralCommand`, …) → `None`.
6. Add `pub fn apply_user_data(items: &mut [Item], changes: &[UserDataChange]) -> bool`: for each item whose `id` equals a change's `item_id`, set `item.user_data = change.data.clone()`. Return whether any item changed. Doc: `/// Copies pushed user data onto matching items; true when any changed, so the caller re-renders.`
7. In `src/jellyfin/mod.rs`: add `mod socket;` to the module list (alphabetical), `pub use socket::{LibraryChange, ServerEvent, UserDataChange, apply_user_data, normalize_id};`, and add `socket` to the module doc's list of files. Until tickets 03 and 05 use them, `parse`, `Incoming` and the re-exports may trigger `dead_code` / `unused` warnings that fail the gate. Put `#![allow(dead_code)] // used from ticket 03 on; remove then` as the first line after the module doc in `socket.rs` only if the gate fails without it. Ticket 03 removes it.
8. Add `#[cfg(test)] mod tests` at the bottom of `socket.rs` with these tests (build inputs with `serde_json::json!(...).to_string()`):
   - `force_keep_alive_reads_seconds`: `{"MessageType":"ForceKeepAlive","Data":60,"MessageId":"x"}` → `Some(Incoming::ForceKeepAlive(60))`.
   - `user_data_changed_reads_each_item`: `Data` = `{"UserId":"u","UserDataList":[{"ItemId":"AB-CD","Played":true,"PlaybackPositionTicks":0,"IsFavorite":true,"PlayCount":1,"Key":"k"}]}` → one change with `item_id == "abcd"`, `data.played`, `data.is_favorite`, `data.play_count == 1`.
   - `library_changed_merges_and_normalises_ids`: `ItemsAdded:["A1"]`, `ItemsUpdated:["a1","B2"]`, `FoldersAddedTo:["F-3"]`, other arrays missing → `ids == ["a1","b2","f3"]`.
   - `ignored_messages_parse_to_none`: `{"MessageType":"KeepAlive"}`, `{"MessageType":"Sessions","Data":[]}`, `not json`, an empty `UserDataList`, a `LibraryChanged` with all arrays empty → all `None`.
   - `apply_user_data_updates_only_matching_items`: two `Item`s built with `Item { id: "a".into(), ..Item::default() }` and `"b"`; one change for `"a"` with `played: true` → returns `true`, item `a` played, item `b` untouched; applying a change for `"z"` returns `false`.

## Done when

- [x] `src/jellyfin/socket.rs` exists with the types, `normalize_id`, `parse`, `apply_user_data` and the five tests
- [x] The tests pass: `cargo test socket`
- [ ] No behaviour change in the app (nothing calls the new code yet)

**Check:** the gate in `PLAN.md`.
