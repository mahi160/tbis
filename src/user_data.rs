//! Watched/Favorite changes made from a detail page: optimistic flip, the server
//! request, and what a refresh or a failure may overwrite meanwhile.

use futures::channel::oneshot;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use std::collections::HashMap;

use crate::components::toggle_button::{Toggle, toggle_button};
use crate::jellyfin::{Api, Item, UserData};

/// Detail page holding items whose `UserData` a `Toggle` flips.
#[derive(Default)]
pub struct UserDataMutations {
    toggles: HashMap<(String, Toggle), ToggleState>,
    watched_revision: u64,
    watched_pending: usize,
    /// The last failed change, shown until the same one succeeds.
    error: Option<(String, Toggle, SharedString)>,
}

/// One item's one toggle.
#[derive(Default)]
struct ToggleState {
    version: u64,
    refresh_version: u64,
    confirmed: Option<UserData>,
    optimistic: Option<UserData>,
    pending: usize,
}

/// One app-wide line for toggle requests, so they reach the server in click order. Not
/// per page or per item: a page can be left mid-request and the item toggled from
/// another, and marking a Series also marks its Episodes.
#[derive(Default)]
struct ToggleOrder(Option<oneshot::Receiver<()>>);

impl Global for ToggleOrder {}

impl ToggleOrder {
    /// The wait for the request ahead (none: the first), and the sender to drop once
    /// this one is done.
    fn enqueue(&mut self) -> (Option<oneshot::Receiver<()>>, oneshot::Sender<()>) {
        let (finished, tail) = oneshot::channel();
        (self.0.replace(tail), finished)
    }
}

impl UserDataMutations {
    fn state(&self, id: &str, toggle: Toggle) -> Option<&ToggleState> {
        self.toggles.get(&(id.to_string(), toggle))
    }

    fn state_mut(&mut self, id: &str, toggle: Toggle) -> &mut ToggleState {
        self.toggles.entry((id.to_string(), toggle)).or_default()
    }

    fn begin(&mut self, id: &str, toggle: Toggle, before: &UserData) -> u64 {
        if matches!(toggle, Toggle::Played) {
            self.watched_pending += 1;
            self.watched_revision = self.watched_revision.wrapping_add(1);
        }
        let state = self.state_mut(id, toggle);
        if state.pending == 0 {
            state.confirmed = Some(before.clone());
        }
        state.pending += 1;
        state.version = state.version.wrapping_add(1);
        state.refresh_version = state.refresh_version.wrapping_add(1);
        state.version
    }

    fn settle(&mut self, id: &str, toggle: Toggle) {
        let state = self.state_mut(id, toggle);
        state.pending = state.pending.saturating_sub(1);
        state.refresh_version = state.refresh_version.wrapping_add(1);
        if matches!(toggle, Toggle::Played) {
            self.watched_pending = self.watched_pending.saturating_sub(1);
            self.watched_revision = self.watched_revision.wrapping_add(1);
        }
    }

    fn has_pending(&self, id: &str, toggle: Toggle) -> bool {
        self.state(id, toggle)
            .is_some_and(|state| state.pending > 0)
    }

    pub fn snapshot(&self) -> HashMap<(String, Toggle), u64> {
        self.toggles
            .iter()
            .map(|(key, state)| (key.clone(), state.refresh_version))
            .collect()
    }

    pub fn preserve_refresh(
        &self,
        id: &str,
        snapshot: &HashMap<(String, Toggle), u64>,
        current: Option<&UserData>,
        incoming: &mut UserData,
    ) {
        for toggle in [Toggle::Played, Toggle::Favorite] {
            let state = self.state(id, toggle);
            let version = state.map_or(0, |state| state.refresh_version);
            let started_with = snapshot
                .get(&(id.to_string(), toggle))
                .copied()
                .unwrap_or_default();
            if version != started_with || self.has_pending(id, toggle) {
                let pending = self.has_pending(id, toggle);
                if let Some(source) = current
                    .or_else(|| {
                        pending
                            .then(|| state.and_then(|state| state.optimistic.as_ref()))
                            .flatten()
                    })
                    .or_else(|| state.and_then(|state| state.confirmed.as_ref()))
                {
                    copy_toggle(incoming, source, toggle);
                }
            }
        }
    }

    pub fn watched_revision(&self) -> u64 {
        self.watched_revision
    }

    pub fn has_watched_pending(&self) -> bool {
        self.watched_pending > 0
    }

    pub fn error(&self) -> Option<SharedString> {
        self.error.as_ref().map(|(_, _, error)| error.clone())
    }

    fn clear_error(&mut self, id: &str, toggle: Toggle) {
        if self
            .error
            .as_ref()
            .is_some_and(|(failed_id, failed, _)| failed_id == id && *failed == toggle)
        {
            self.error = None;
        }
    }

    fn confirmed(&self, id: &str, toggle: Toggle) -> Option<UserData> {
        self.state(id, toggle)?.confirmed.clone()
    }

    fn optimistic(&mut self, id: &str, toggle: Toggle, data: &UserData) {
        self.state_mut(id, toggle).optimistic = Some(data.clone());
    }

    fn confirm(&mut self, id: &str, toggle: Toggle, data: &UserData) {
        self.state_mut(id, toggle).confirmed = Some(data.clone());
    }

    fn is_current(&self, id: &str, toggle: Toggle, version: u64) -> bool {
        self.state(id, toggle)
            .is_some_and(|state| state.version == version)
    }
}

/// The wait for every toggle asked for so far, taken off the queue: what is asked next,
/// by the next account, doesn't wait behind them.
pub fn take_pending(cx: &mut App) -> impl Future<Output = ()> + use<> {
    let tail = cx.default_global::<ToggleOrder>().0.take();
    async move {
        if let Some(tail) = tail {
            // nothing is sent on it: it ends when the last one drops its end
            let _ = tail.await;
        }
    }
}

pub trait UserDataView: Sized + 'static {
    fn api(&self) -> &Api;
    fn user_data(&mut self, id: &str) -> Option<&mut UserData>;
    fn mutations(&mut self) -> &mut UserDataMutations;
    /// The server accepted or rejected the change; e.g. Series detail reloads its
    /// Episodes either way. The value and error are already dealt with.
    fn settled(&mut self, _id: &str, _toggle: Toggle, _cx: &mut Context<Self>) {}

    /// The button that flips `toggle` on `item`.
    fn toggle_button(
        element_id: impl Into<ElementId>,
        item: &Item,
        toggle: Toggle,
        cx: &mut Context<Self>,
    ) -> Button {
        let id = item.id.clone();
        toggle_button(element_id, toggle, &item.user_data, cx).on_click(cx.listener(
            move |this, _, _, cx| {
                // gpui-kit Button doesn't stop the click; Episode row would play
                cx.stop_propagation();
                let api = this.api().clone();
                self::toggle(this, &api, &id, toggle, cx)
            },
        ))
    }
}

fn copy_toggle(data: &mut UserData, source: &UserData, toggle: Toggle) {
    match toggle {
        Toggle::Played => {
            data.played = source.played;
            data.playback_position_ticks = source.playback_position_ticks;
            data.played_percentage = source.played_percentage;
        }
        Toggle::Favorite => data.is_favorite = source.is_favorite,
    }
}

/// Flips `toggle` optimistically, then sends the server mutation in turn. A
/// failed request reconciles only its own field so independent toggles remain intact.
pub fn toggle<V: UserDataView>(
    view: &mut V,
    api: &Api,
    id: &str,
    toggle: Toggle,
    cx: &mut Context<V>,
) {
    let Some(before) = view.user_data(id).map(|data| Clone::clone(&*data)) else {
        return;
    };
    let version = view.mutations().begin(id, toggle, &before);
    let (previous, finished) = cx.default_global::<ToggleOrder>().enqueue();
    let Some(data) = view.user_data(id) else {
        return;
    };
    let value = match toggle {
        Toggle::Played => {
            data.played = !data.played;
            // server resets the resume position both ways
            data.playback_position_ticks = 0;
            data.played_percentage = None;
            data.played
        }
        Toggle::Favorite => {
            data.is_favorite = !data.is_favorite;
            data.is_favorite
        }
    };
    let after = data.clone();
    view.mutations().optimistic(id, toggle, &after);
    cx.notify();
    let (api, id) = (api.clone(), id.to_string());
    cx.spawn(async move |this, cx| {
        if let Some(previous) = previous {
            let _ = previous.await;
        }
        let result = match toggle {
            Toggle::Played => api.set_played(&id, value).await,
            Toggle::Favorite => api.set_favorite(&id, value).await,
        };
        let recovered = if result.is_err() {
            api.item(&id).await.ok().map(|item| item.user_data)
        } else {
            None
        };
        this.update(cx, |view, cx| {
            view.mutations().settle(&id, toggle);
            match result {
                Ok(()) => {
                    view.mutations().confirm(&id, toggle, &after);
                    view.mutations().clear_error(&id, toggle);
                }
                Err(err) => {
                    if let Some(remote) = &recovered {
                        view.mutations().confirm(&id, toggle, remote);
                    }
                    let confirmed = view.mutations().confirmed(&id, toggle);
                    if view.mutations().is_current(&id, toggle, version)
                        && let Some(data) = view.user_data(&id)
                    {
                        copy_toggle(
                            data,
                            recovered.as_ref().or(confirmed.as_ref()).unwrap_or(&before),
                            toggle,
                        );
                    }
                    let what = match toggle {
                        Toggle::Played => "watched state",
                        Toggle::Favorite => "favorite",
                    };
                    view.mutations().error = Some((
                        id.clone(),
                        toggle,
                        format!("Could not update {what}: {err}").into(),
                    ));
                }
            }
            view.settled(&id, toggle, cx);
            cx.notify();
        })
        .ok();
        drop(finished);
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::{ToggleOrder, UserDataMutations, copy_toggle};
    use crate::components::toggle_button::Toggle;
    use crate::jellyfin::UserData;

    #[test]
    fn failed_toggle_reconciliation_changes_only_its_own_state() {
        let mut data = UserData {
            played: true,
            playback_position_ticks: 500,
            played_percentage: Some(50.),
            is_favorite: true,
            ..UserData::default()
        };
        copy_toggle(
            &mut data,
            &UserData {
                is_favorite: false,
                ..UserData::default()
            },
            Toggle::Favorite,
        );
        assert!(data.played);
        assert_eq!(data.playback_position_ticks, 500);
        assert_eq!(data.played_percentage, Some(50.));
        assert!(!data.is_favorite);

        copy_toggle(
            &mut data,
            &UserData {
                played: false,
                playback_position_ticks: 120,
                played_percentage: Some(12.),
                ..UserData::default()
            },
            Toggle::Played,
        );
        assert!(!data.played);
        assert_eq!(data.playback_position_ticks, 120);
        assert_eq!(data.played_percentage, Some(12.));
        assert!(!data.is_favorite);
    }

    #[test]
    fn pending_mutations_protect_refreshes_and_only_watched_changes_invalidate_next_up() {
        let mut mutations = UserDataMutations::default();
        let user_data = UserData::default();
        let watched_revision = mutations.watched_revision();
        mutations.begin("item", Toggle::Favorite, &user_data);
        assert!(mutations.has_pending("item", Toggle::Favorite));
        assert_eq!(mutations.watched_revision(), watched_revision);
        mutations.settle("item", Toggle::Favorite);
        assert!(!mutations.has_pending("item", Toggle::Favorite));

        mutations.begin("item", Toggle::Played, &user_data);
        assert!(mutations.has_watched_pending());
        assert_ne!(mutations.watched_revision(), watched_revision);
        mutations.settle("item", Toggle::Played);
        assert!(!mutations.has_watched_pending());
    }

    #[test]
    fn refresh_merge_preserves_only_fields_mutated_since_request_started() {
        let mut mutations = UserDataMutations::default();
        let snapshot = mutations.snapshot();
        let before = UserData::default();
        mutations.begin("episode", Toggle::Played, &before);
        let played = UserData {
            played: true,
            ..UserData::default()
        };
        mutations.optimistic("episode", Toggle::Played, &played);
        let mut pending_refresh = UserData::default();
        mutations.preserve_refresh("episode", &snapshot, None, &mut pending_refresh);
        assert!(
            pending_refresh.played,
            "pending intent survives a season switch"
        );
        mutations.confirm("episode", Toggle::Played, &played);
        mutations.settle("episode", Toggle::Played);

        let mut incoming = UserData {
            played: false,
            is_favorite: true,
            ..UserData::default()
        };
        mutations.preserve_refresh("episode", &snapshot, None, &mut incoming);
        assert!(incoming.played);
        assert!(incoming.is_favorite, "unmutated favorite remains fresh");

        let mut unrelated = UserData {
            played: false,
            is_favorite: true,
            ..UserData::default()
        };
        mutations.preserve_refresh("other", &snapshot, None, &mut unrelated);
        assert!(!unrelated.played);
        assert!(unrelated.is_favorite);
    }

    #[test]
    fn failed_latest_mutation_falls_back_to_last_confirmed_server_value() {
        let mut mutations = UserDataMutations::default();
        let initial = UserData::default();
        mutations.begin("item", Toggle::Played, &initial);
        let optimistic = UserData {
            played: true,
            ..UserData::default()
        };
        mutations.confirm("item", Toggle::Played, &optimistic);
        let latest = UserData {
            played: false,
            ..UserData::default()
        };
        let version = mutations.begin("item", Toggle::Played, &latest);
        mutations.settle("item", Toggle::Played);
        assert!(mutations.is_current("item", Toggle::Played, version));
        assert!(mutations.confirmed("item", Toggle::Played).unwrap().played);
    }

    #[test]
    fn each_toggle_waits_for_the_one_clicked_before_it() {
        let mut order = ToggleOrder::default();
        let (previous, first_finished) = order.enqueue();
        assert!(previous.is_none());
        let (mut previous, _second_finished) = order.enqueue();
        let ahead = previous.as_mut().unwrap();
        assert!(
            ahead.try_recv().unwrap().is_none(),
            "the first is still in flight"
        );
        // dropped, as the request's task does however it ends
        drop(first_finished);
        assert!(ahead.try_recv().is_err());
    }
}
