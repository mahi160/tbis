//! The sign-in page's card: the form, and the Quick Connect code while one waits for
//! approval. `LoginView` holds what they show and sends the requests.

use std::rc::Rc;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::button::{VegaSize as _, outline_button, primary_button};
use crate::components::input::text_field;
use crate::components::panel::panel;
use crate::components::typography::{caption, error_text, title};
use crate::design::gap;

/// A code to approve on a device that is already signed in.
pub fn approval_panel(
    code: SharedString,
    error: Option<SharedString>,
    on_cancel: OnClick,
    cx: &App,
) -> Div {
    panel(cx)
        .items_center()
        .gap(gap::item())
        .child(caption(
            "Enter this code on a device you're signed in on",
            cx,
        ))
        .child(title(code))
        .child(caption("Waiting for approval\u{2026}", cx))
        .children(error.map(|error| error_text(error, cx)))
        .child(
            outline_button("quick-connect-cancel", "Cancel", cx)
                .mt(gap::item())
                .on_click(on_cancel),
        )
}

/// Given the picked user's place in [`SignInForm::users`].
pub type OnUser = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct SignInForm<'a> {
    pub server: &'a Entity<InputState>,
    pub username: &'a Entity<InputState>,
    pub password: &'a Entity<InputState>,
    /// The address would send the password in the clear.
    pub unencrypted: bool,
    /// The server's public users, by name, to pick instead of typing one.
    pub users: Vec<SharedString>,
    /// A password sign-in is on its way.
    pub signing_in: bool,
    /// A Quick Connect code has been asked for.
    pub asking: bool,
    pub error: Option<SharedString>,
    pub on_user: OnUser,
    pub on_sign_in: OnClick,
    pub on_quick_connect: OnClick,
    /// Gives up on the code while it is being asked for.
    pub on_cancel: OnClick,
}

pub fn sign_in_form(form: SignInForm, cx: &App) -> Div {
    let busy = form.signing_in || form.asking;
    let field = |label, input| text_field(label, input, busy, cx);
    let on_user = form.on_user;
    panel(cx)
        .child(field("Server address", form.server))
        .when(form.unencrypted, |this| {
            this.child(caption(
                "This address is not encrypted. Use https:// if your server supports it.",
                cx,
            ))
        })
        .when(!form.users.is_empty(), |this| {
            this.child(h_flex().flex_wrap().gap(gap::item()).children(
                form.users.into_iter().enumerate().map(|(i, name)| {
                    let on_user = on_user.clone();
                    outline_button(("user", i), name, cx)
                        .sm()
                        .disabled(busy)
                        .on_click(move |_, window, cx| on_user(i, window, cx))
                }),
            ))
        })
        .child(field("Username", form.username))
        .child(field("Password", form.password))
        .children(form.error.map(|error| error_text(error, cx)))
        .child(
            primary_button("sign-in", "Sign in")
                .lg()
                .mt(gap::item())
                .loading(form.signing_in)
                .disabled(busy)
                .on_click(form.on_sign_in),
        )
        .child(
            outline_button("quick-connect", "Sign in with Quick Connect", cx)
                .lg()
                .loading(form.asking)
                .disabled(busy)
                .on_click(form.on_quick_connect),
        )
        // a slow server can be given up on before there is a code
        .when(form.asking, |this| {
            this.child(outline_button("quick-connect-stop", "Cancel", cx).on_click(form.on_cancel))
        })
}
