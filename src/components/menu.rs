//! Single-choice dropdown (gpui-kit DropdownMenu): a checkmark on the current option,
//! optionally with a second list of choices in a submenu.

use std::rc::Rc;

use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::*;

/// Opens from `button`; `options` are `(label, checked)`; `on_pick` gets the index.
/// `scrollable` for long lists that would overflow the window; `on_open` hears open/close.
pub fn choice_menu(
    button: Button,
    options: Vec<(SharedString, bool)>,
    scrollable: bool,
    on_pick: impl Fn(usize, &mut App) + 'static,
    on_open: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let on_pick = Rc::new(on_pick);
    button
        .dropdown_menu(move |menu, _, _| {
            let on_pick = on_pick.clone();
            choices(menu.scrollable(scrollable), &options, move |ix, cx| {
                on_pick(ix, cx)
            })
        })
        .on_open_change(on_open)
        .into_any_element()
}

/// A labelled `(label, checked)` list opened as a submenu.
pub type Submenu = (SharedString, Vec<(SharedString, bool)>);

/// The row picked in a `choice_menu_with_submenu`; lists give the index within them.
#[derive(Clone, Copy)]
pub enum Pick {
    Option(usize),
    Submenu(usize),
    Action,
}

/// `choice_menu` whose last rows open `submenu`, a second list of choices, then run
/// `action`; `on_pick` gets the picked row.
pub fn choice_menu_with_submenu(
    button: Button,
    options: Vec<(SharedString, bool)>,
    submenu: Submenu,
    action: SharedString,
    scrollable: bool,
    on_pick: impl Fn(Pick, &mut App) + 'static,
    on_open: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let on_pick = Rc::new(on_pick);
    let (label, nested) = (submenu.0, Rc::new(submenu.1));
    button
        .dropdown_menu(move |menu, window, cx| {
            let main = on_pick.clone();
            let menu = choices(menu.scrollable(scrollable), &options, move |ix, cx| {
                main(Pick::Option(ix), cx)
            })
            .separator();
            let (sub_pick, nested) = (on_pick.clone(), nested.clone());
            let action_pick = on_pick.clone();
            menu.submenu(label.clone(), window, cx, move |menu, _, _| {
                let on_pick = sub_pick.clone();
                choices(menu.scrollable(scrollable), &nested, move |ix, cx| {
                    on_pick(Pick::Submenu(ix), cx)
                })
            })
            .item(
                PopupMenuItem::new(action.clone())
                    .on_click(move |_, _, cx| action_pick(Pick::Action, cx)),
            )
        })
        .on_open_change(on_open)
        .into_any_element()
}

/// Adds `options` to `menu`, each checked as given; `on_pick` gets the picked index.
fn choices(
    mut menu: PopupMenu,
    options: &[(SharedString, bool)],
    on_pick: impl Fn(usize, &mut App) + 'static,
) -> PopupMenu {
    let on_pick = Rc::new(on_pick);
    for (ix, (label, checked)) in options.iter().enumerate() {
        let on_pick = on_pick.clone();
        menu = menu.item(
            PopupMenuItem::new(label.clone())
                .checked(*checked)
                .on_click(move |_, _, cx| on_pick(ix, cx)),
        );
    }
    menu
}
