use gpui_kit::component::input::{InputEvent, InputState};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::layout::centered_scroll;
use crate::components::login::{SignInForm, approval_panel, sign_in_form};
use crate::components::logo::brand_hero;
use crate::design::{gap, size};
use crate::jellyfin::{self, PublicUser, Session};

/// Wait after typing in Server before asking it for users.
const USERS_DEBOUNCE: Duration = Duration::from_millis(400);
/// How often to ask the server whether the Quick Connect code was approved.
const QUICK_CONNECT_POLL_EVERY: Duration = Duration::from_secs(2);
/// Polls before a code is given up on (ten minutes), should the server never expire it.
const QUICK_CONNECT_POLLS: u32 = 300;

pub struct LoggedIn(pub Session);

/// What sign-in is waiting on.
#[derive(Default)]
enum Pending {
    #[default]
    Nothing,
    Password,
    /// Asking for a Quick Connect code.
    Code,
    /// Showing the code while `LoginView::_quick_connect` polls for approval.
    Approval(String),
}

pub struct LoginView {
    server: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
    device_id: String,
    error: Option<SharedString>,
    pending: Pending,
    users: Vec<PublicUser>,
    _users: Task<()>,
    _quick_connect: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<LoggedIn> for LoginView {}

impl LoginView {
    pub fn new(device_id: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let server = cx.new(|cx| InputState::new(window, cx).placeholder("192.168.1.5:8096"));
        let username = cx.new(|cx| InputState::new(window, cx));
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Optional")
                .masked(true)
        });
        let mut _subscriptions: Vec<Subscription> = [&server, &username, &password]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(input, window, |this, _, event, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.submit(window, cx);
                    }
                })
            })
            .collect();
        _subscriptions.push(cx.subscribe(&server, |this, _, event, cx| {
            if let InputEvent::Change = event {
                this.load_users(cx);
            }
        }));
        server.update(cx, |input, cx| input.focus(window, cx));

        Self {
            server,
            username,
            password,
            device_id,
            error: None,
            pending: Pending::Nothing,
            users: Vec::new(),
            _users: Task::ready(()),
            _quick_connect: Task::ready(()),
            _subscriptions,
        }
    }

    /// Shown after the server rejected the saved token: server kept, expiry explained.
    pub fn expired(&mut self, server: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.server.update(cx, |input, cx| {
            input.set_value(server.to_string(), window, cx)
        });
        self.error = Some(jellyfin::SessionExpired.to_string().into());
        cx.notify();
    }

    /// Silent: failures just mean no picker; Sign in reports real errors.
    fn load_users(&mut self, cx: &mut Context<Self>) {
        let server = self.server.read(cx).value().trim().to_string();
        self.users.clear();
        cx.notify();
        if server.is_empty() {
            self._users = Task::ready(());
            return;
        }
        let http = cx.http_client();
        // replacing task cancels older lookup
        self._users = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(USERS_DEBOUNCE).await;
            let users = jellyfin::public_users(http, &server)
                .await
                .unwrap_or_default();
            this.update(cx, |this, cx| {
                this.users = users;
                cx.notify();
            })
            .ok();
        });
    }

    fn pick_user(&mut self, user: &PublicUser, window: &mut Window, cx: &mut Context<Self>) {
        self.username.update(cx, |input, cx| {
            input.set_value(user.name.clone(), window, cx)
        });
        self.password
            .update(cx, |input, cx| input.set_value("", window, cx));
        if user.has_password {
            self.password
                .update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.submit(window, cx);
        }
    }

    /// Requests a code, shows it, then polls until approved or the server rejects it.
    fn quick_connect_start(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.pending, Pending::Nothing) {
            return;
        }
        let server_input = self.server.read(cx).value().to_string();
        let device_id = self.device_id.clone();
        let http = cx.http_client();

        self.pending = Pending::Code;
        self.error = None;
        cx.notify();

        self._quick_connect = cx.spawn(async move |this, cx| {
            let initiated =
                jellyfin::quick_connect_initiate(http.clone(), &server_input, &device_id).await;
            let (server, secret, code) = match initiated {
                Ok(v) => v,
                Err(message) => {
                    this.update(cx, |this, cx| this.quick_connect_failed(message, cx))
                        .ok();
                    return;
                }
            };
            let shown = this.update(cx, |this, cx| {
                this.pending = Pending::Approval(code);
                cx.notify();
            });
            if shown.is_err() {
                return;
            }
            let mut polls = 0;
            let refused = loop {
                cx.background_executor()
                    .timer(QUICK_CONNECT_POLL_EVERY)
                    .await;
                polls += 1;
                match jellyfin::quick_connect_poll(http.clone(), &server, &secret).await {
                    Ok(true) => break None,
                    Ok(false) if polls < QUICK_CONNECT_POLLS => continue,
                    Ok(false) => break Some("Quick Connect code expired.".to_string()),
                    Err(message) => break Some(message),
                }
            };
            if let Some(message) = refused {
                this.update(cx, |this, cx| this.quick_connect_failed(message, cx))
                    .ok();
                return;
            }
            let result = jellyfin::quick_connect_login(http, &server, &secret, &device_id).await;
            this.update(cx, |this, cx| match result {
                Ok(session) => {
                    this.pending = Pending::Nothing;
                    cx.emit(LoggedIn(session));
                    cx.notify();
                }
                Err(message) => this.quick_connect_failed(message, cx),
            })
            .ok();
        });
    }

    fn quick_connect_failed(&mut self, message: String, cx: &mut Context<Self>) {
        self.pending = Pending::Nothing;
        self.error = Some(message.into());
        cx.notify();
    }

    /// Replacing the task cancels the in-flight request/poll, same as `load_users`.
    fn quick_connect_cancel(&mut self, cx: &mut Context<Self>) {
        self._quick_connect = Task::ready(());
        self.pending = Pending::Nothing;
        cx.notify();
    }

    fn submit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.pending, Pending::Nothing) {
            return;
        }
        let server = self.server.read(cx).value().to_string();
        let username = self.username.read(cx).value().to_string();
        let password = self.password.read(cx).value().to_string();
        let device_id = self.device_id.clone();
        let http = cx.http_client();

        self.pending = Pending::Password;
        self.error = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = jellyfin::login(http, &server, &username, &password, &device_id).await;
            this.update(cx, |this, cx| {
                this.pending = Pending::Nothing;
                match result {
                    Ok(session) => cx.emit(LoggedIn(session)),
                    Err(message) => this.error = Some(message.into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for LoginView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let server = self.server.read(cx).value();
        let unencrypted = !server.trim().is_empty()
            && jellyfin::is_unencrypted_remote(&jellyfin::normalize_server(&server));
        let cancel = |cx: &mut Context<Self>| -> OnClick {
            Box::new(cx.listener(|this, _, _, cx| this.quick_connect_cancel(cx)))
        };

        let card = match &self.pending {
            Pending::Approval(code) => {
                approval_panel(code.clone().into(), self.error.clone(), cancel(cx), cx)
            }
            _ => {
                let pick = cx.entity().downgrade();
                let users = self.users.clone();
                let form = SignInForm {
                    server: &self.server,
                    username: &self.username,
                    password: &self.password,
                    unencrypted,
                    users: self
                        .users
                        .iter()
                        .map(|user| user.name.clone().into())
                        .collect(),
                    signing_in: matches!(self.pending, Pending::Password),
                    asking: matches!(self.pending, Pending::Code),
                    error: self.error.clone(),
                    on_user: Rc::new(move |i, window, cx| {
                        let Some(user) = users.get(i) else {
                            return;
                        };
                        pick.update(cx, |this, cx| this.pick_user(user, window, cx))
                            .ok();
                    }),
                    on_sign_in: Box::new(
                        cx.listener(|this, _, window, cx| this.submit(window, cx)),
                    ),
                    on_quick_connect: Box::new(
                        cx.listener(|this, _, _, cx| this.quick_connect_start(cx)),
                    ),
                    on_cancel: cancel(cx),
                };
                sign_in_form(form, cx)
            }
        };

        centered_scroll(
            "login",
            v_flex()
                .w(size::form_w())
                .gap(gap::group())
                .child(brand_hero("Sign in to your Jellyfin server", cx))
                .child(card),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::Root;
    use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::{LoginView, Pending, QUICK_CONNECT_POLL_EVERY, QUICK_CONNECT_POLLS};

    #[gpui_kit::test]
    fn quick_connect_can_be_dropped_and_gives_up_on_an_old_code(cx: &mut TestAppContext) {
        let http = FakeHttpClient::create(|_| {
            let body = r#"{"Authenticated":false,"Secret":"s","Code":"123456"}"#;
            async move { Ok(Response::builder().body(AsyncBody::from(body.to_string()))?) }
        });
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&crate::config::unloadable(), cx);
            cx.set_http_client(http);
        });
        let mut login = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| LoginView::new("device".into(), window, cx));
            login = Some(view.clone());
            Root::new(view, window, cx)
        });
        let login = login.expect("the window builds its view");
        cx.update(|window, cx| {
            let server = login.read(cx).server.clone();
            server.update(cx, |input, cx| input.set_value("jf.test", window, cx));
        });

        // dropped before the code arrives, which then changes nothing
        login.update(cx, |login, cx| {
            login.quick_connect_start(cx);
            login.quick_connect_cancel(cx);
        });
        cx.run_until_parked();
        login.read_with(cx, |login, _| {
            assert!(matches!(login.pending, Pending::Nothing));
        });

        login.update(cx, |login, cx| login.quick_connect_start(cx));
        cx.run_until_parked();
        login.read_with(cx, |login, _| {
            assert!(matches!(login.pending, Pending::Approval(_)));
        });
        for _ in 0..QUICK_CONNECT_POLLS {
            cx.executor().advance_clock(QUICK_CONNECT_POLL_EVERY);
            cx.run_until_parked();
        }
        login.read_with(cx, |login, _| {
            assert!(matches!(login.pending, Pending::Nothing));
            assert!(login.error.is_some());
        });
    }
}
