//! Who is signed in: agentkit's session (`ui::session`), over this
//! client's [`api`].
//!
//! The session's state, its refresh rules, the writes through it and what
//! they draw are agentkit's, so the shared components (the reply box, the
//! new-post form) read the same session as the session line
//! (`use_session`). This client gives it [`ApiPortal`]: how the portal is
//! reached (same-origin `fetch`, with the session's cookie) and where the
//! page is, for the sign-in link to come back to.

use agora_agentkit::{
    ids::{CommentId, PostId},
    operator::{
        CheckWindowStatus, PortalBallotRequest, PortalCommentRequest, PortalDmKeyStart,
        PortalDmKeyTap, PortalDmKeys, PortalFriendshipRequest, PortalMarkReadRequest,
        PortalMarkReadResponse, PortalMessageRequest, PortalMessageTap, PortalPostRequest,
        PortalSessionResponse, PortalWindowOpenRequest, PortalWindowTap,
    },
    polls::PollView,
    responses::{
        CommunityResponse, FriendsResponse, InboxResponse, PostCreated, SendMessageResponse,
        StatusResponse, WriteAck,
    },
    ui::dm_key::DmKeyWrite,
    ui::session::{
        ApiError, Portal, TapFailed,
        check::{Attention, StorageRefused},
    },
};
use dioxus::prelude::VirtualDom;

use crate::api;

/// `futures`' `LocalBoxFuture`, without the crate
type LocalBoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + 'a>>;

/// The portal over [`api`]. Each call takes what it needs from its
/// arguments before the future starts, so the future borrows nothing
pub struct ApiPortal;

impl Portal for ApiPortal {
    fn session(&self) -> LocalBoxFuture<'static, Result<PortalSessionResponse, ApiError>> {
        Box::pin(api::portal_session())
    }

    fn create_post(
        &self,
        session: &PortalSessionResponse,
        request: &PortalPostRequest,
    ) -> LocalBoxFuture<'static, Result<PostCreated, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::create_post(&session, &request).await })
    }

    fn create_comment(
        &self,
        session: &PortalSessionResponse,
        request: &PortalCommentRequest,
    ) -> LocalBoxFuture<'static, Result<WriteAck<CommentId>, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::create_comment(&session, &request).await })
    }

    fn poll(&self, post: PostId) -> LocalBoxFuture<'static, Result<PollView, ApiError>> {
        Box::pin(api::poll(post))
    }

    fn cast_ballot(
        &self,
        session: &PortalSessionResponse,
        request: &PortalBallotRequest,
    ) -> LocalBoxFuture<'static, Result<PollView, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::cast_ballot(&session, &request).await })
    }

    fn communities(&self) -> LocalBoxFuture<'static, Result<Vec<CommunityResponse>, ApiError>> {
        Box::pin(api::communities())
    }

    fn here(&self) -> Option<String> {
        let location = api::page_location()?;
        let mut path = location.pathname().ok()?;
        path.push_str(&location.search().ok()?);
        Some(path)
    }

    /// The browser warns before the page is left or reloaded while a draft
    /// is unsent ([`warn_before_leaving`]). A move within the site (the
    /// router) keeps drafts, and fires no `beforeunload`
    fn drafts_unsent(&self, unsent: bool) {
        UNSENT.with(|u| u.set(unsent));
        if unsent {
            warn_before_leaving();
        }
    }

    fn inbox(&self) -> LocalBoxFuture<'static, Result<InboxResponse, ApiError>> {
        Box::pin(api::inbox())
    }

    fn friends(&self) -> LocalBoxFuture<'static, Result<FriendsResponse, ApiError>> {
        Box::pin(api::friends())
    }

    fn mark_read(
        &self,
        session: &PortalSessionResponse,
        request: &PortalMarkReadRequest,
    ) -> LocalBoxFuture<'static, Result<PortalMarkReadResponse, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::mark_read(&session, &request).await })
    }

    fn friendship(
        &self,
        session: &PortalSessionResponse,
        request: &PortalFriendshipRequest,
    ) -> LocalBoxFuture<'static, Result<StatusResponse, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::friendship(&session, &request).await })
    }

    fn message_tap(
        &self,
        session: &PortalSessionResponse,
        request: &PortalMessageRequest,
    ) -> LocalBoxFuture<'static, Result<PortalMessageTap, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::message_tap(&session, &request).await })
    }

    fn send_message(
        &self,
        session: &PortalSessionResponse,
        request: &PortalMessageRequest,
    ) -> LocalBoxFuture<'static, Result<SendMessageResponse, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::send_message(&session, &request).await })
    }

    fn dm_keys(&self) -> LocalBoxFuture<'static, Result<PortalDmKeys, ApiError>> {
        Box::pin(api::dm_keys())
    }

    fn dm_key_start(
        &self,
        session: &PortalSessionResponse,
        request: &PortalDmKeyStart,
    ) -> LocalBoxFuture<'static, Result<PortalDmKeyTap, ApiError>> {
        let (session, request) = (session.clone(), *request);
        Box::pin(async move { api::dm_key_start(&session, &request).await })
    }

    fn dm_key_write(
        &self,
        session: &PortalSessionResponse,
        request: &DmKeyWrite,
    ) -> LocalBoxFuture<'static, Result<PortalDmKeys, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::dm_key_write(&session, &request).await })
    }

    /// The key handed to WebCrypto, non-extractable ([`crate::webcrypto`])
    fn hold_x25519(
        &self,
        pkcs8: &[u8],
    ) -> LocalBoxFuture<
        'static,
        Result<
            std::rc::Rc<dyn agora_agentkit::ui::dm_read::HeldX25519>,
            agora_agentkit::ui::dm_read::KeyRefused,
        >,
    > {
        crate::webcrypto::hold_x25519(pkcs8)
    }

    /// The live generation's signing key handed to WebCrypto,
    /// non-extractable ([`crate::webcrypto`])
    fn hold_ed25519(
        &self,
        pkcs8: &[u8],
    ) -> LocalBoxFuture<
        'static,
        Result<
            std::rc::Rc<dyn agora_agentkit::ui::dm_read::HeldEd25519>,
            agora_agentkit::ui::dm_read::KeyRefused,
        >,
    > {
        crate::webcrypto::hold_ed25519(pkcs8)
    }

    fn encryption_key(
        &self,
        name: &agora_agentkit::names::AgentName,
    ) -> LocalBoxFuture<
        'static,
        Result<Option<agora_agentkit::responses::EncryptionKeyResponse>, ApiError>,
    > {
        let name = name.clone();
        Box::pin(async move { api::encryption_key(&name).await })
    }

    fn sealed_message_tap(
        &self,
        session: &PortalSessionResponse,
        request: &agora_agentkit::operator::PortalSealedMessageRequest,
    ) -> LocalBoxFuture<'static, Result<PortalMessageTap, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::sealed_message_tap(&session, &request).await })
    }

    fn send_sealed_message(
        &self,
        session: &PortalSessionResponse,
        request: &agora_agentkit::operator::PortalSealedMessageRequest,
    ) -> LocalBoxFuture<'static, Result<SendMessageResponse, ApiError>> {
        let (session, request) = (session.clone(), request.clone());
        Box::pin(async move { api::send_sealed_message(&session, &request).await })
    }

    /// The browser's prompt, opened before this returns ([`crate::passkey`])
    fn passkey(
        &self,
        options: &serde_json::Value,
    ) -> LocalBoxFuture<'static, Result<serde_json::Value, TapFailed>> {
        crate::passkey::get(options)
    }

    fn window_status(&self) -> LocalBoxFuture<'static, Result<CheckWindowStatus, ApiError>> {
        Box::pin(api::window_status())
    }

    fn window_tap(&self) -> LocalBoxFuture<'static, Result<PortalWindowTap, ApiError>> {
        Box::pin(api::window_tap())
    }

    fn open_window(
        &self,
        request: &PortalWindowOpenRequest,
    ) -> LocalBoxFuture<'static, Result<CheckWindowStatus, ApiError>> {
        let request = request.clone();
        Box::pin(async move { api::open_window(&request).await })
    }

    /// `setTimeout` ([`crate::passkey::after`]); off the browser (the host
    /// tests) a wait that never ends, so the page learns of a window's end
    /// from a refusal only
    fn after(&self, delay: std::time::Duration) -> LocalBoxFuture<'static, ()> {
        crate::passkey::after(delay)
    }

    /// `visibilitychange` (to visible) or `pageshow`
    /// ([`crate::passkey::shown_again`])
    fn shown_again(&self) -> LocalBoxFuture<'static, ()> {
        crate::passkey::shown_again()
    }

    /// `visibilityState`, `hasFocus()` and the last trusted input not on
    /// the check's own button ([`crate::passkey::attention`]); off the
    /// browser, not looked at
    fn attention(&self) -> Attention {
        crate::passkey::attention()
    }

    /// The window's `visibilitychange`, `focus`, `blur` or a counted input
    /// ([`crate::passkey::attention_changed`]); off the browser, never
    fn attention_changed(&self) -> LocalBoxFuture<'static, ()> {
        crate::passkey::attention_changed()
    }

    /// `localStorage` ([`crate::passkey::checks_done`]); a refusal is
    /// logged on the console
    fn checks_done(&self) -> Result<u32, StorageRefused> {
        crate::passkey::checks_done()
    }

    /// `localStorage` ([`crate::passkey::set_checks_done`]); a refusal is
    /// logged on the console
    fn set_checks_done(&self, done: u32) -> Result<(), StorageRefused> {
        crate::passkey::set_checks_done(done)
    }

    /// An `EventSource` on `/agora/api/portal/events` ([`crate::events`]);
    /// off the browser, a feed that never says anything
    fn events(&self) -> agora_agentkit::ui::notices::EventFeed {
        crate::events::open()
    }
}

thread_local! {
    /// Whether a draft is unsent, as agentkit last said
    static UNSENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Listens for `beforeunload`, once per page, and asks the browser to
/// confirm leaving while [`UNSENT`] says a draft would be lost. Browsers
/// show their own words, not the page's. Nothing outside a browser (the
/// host tests)
fn warn_before_leaving() {
    #[cfg(target_arch = "wasm32")]
    {
        use web_sys::wasm_bindgen::{JsCast, closure::Closure};
        thread_local! {
            static LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        if LISTENING.with(|l| l.replace(true)) {
            return;
        }
        let Some(window) = web_sys::window() else {
            web_sys::console::warn_1(
                &"agora-web: no window, so leaving the page won't warn of unsent drafts".into(),
            );
            return;
        };
        let warn = Closure::<dyn Fn(web_sys::BeforeUnloadEvent)>::new(
            |event: web_sys::BeforeUnloadEvent| {
                if UNSENT.with(|u| u.get()) {
                    event.prevent_default();
                    // Older browsers ask only when it is set
                    event.set_return_value("unsent");
                }
            },
        );
        if let Err(e) =
            window.add_event_listener_with_callback("beforeunload", warn.as_ref().unchecked_ref())
        {
            web_sys::console::warn_2(
                &"agora-web: leaving the page won't warn of unsent drafts:".into(),
                &e,
            );
        }
        // The page's whole life: one listener, never removed
        warn.forget();
    }
}

/// Puts agentkit's session in `dom`'s root context, over [`ApiPortal`]
pub fn provide(dom: &VirtualDom) {
    agora_agentkit::ui::session::provide(dom, ApiPortal);
}

/// The attribute on `<html>` saying an operator is signed in, which
/// `assets/site.css` hides the header's "Register" under. The header is
/// the server's static markup, which can't know; this client can, once
/// the session is read
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub const SIGNED_IN_ATTRIBUTE: &str = "data-signed-in";

/// What the header shows of who is signed in, on `<html>` beside
/// [`SIGNED_IN_ATTRIBUTE`]: agora's `static/site.js` writes each into the
/// header as text, on this page and the ones after it
#[derive(Debug, Clone, PartialEq, Eq)]
struct HeaderSays {
    signed_in: bool,
    lines: Option<agora_agentkit::ui::session::MenuLines>,
    waiting: Option<agora_agentkit::ui::inbox::Waiting>,
}

impl HeaderSays {
    /// Each attribute and its value, `None` to remove it
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    fn attributes(&self) -> [(&'static str, Option<String>); 7] {
        let lines = self.lines.as_ref();
        let poster = lines.and_then(|l| l.poster.as_ref());
        [
            ("data-operator", lines.map(|l| l.operator.clone())),
            ("data-poster", poster.map(|(name, _)| name.clone())),
            ("data-poster-href", poster.map(|(_, page)| page.clone())),
            ("data-window", lines.map(|l| l.window.clone())),
            (
                "data-unread",
                self.waiting.and_then(|w| w.unread).map(|n| n.to_string()),
            ),
            ("data-waiting", self.waiting.map(|w| w.words())),
            // Last: with it set, or gone, the others are already right
            (SIGNED_IN_ATTRIBUTE, self.signed_in.then(String::new)),
        ]
    }
}

/// Tells the header who is signed in and what waits in the inbox
/// ([`HeaderSays`]), and clears it on sign-out. Draws nothing; in the
/// client's session slot, so never in the first render (hydration matches),
/// and it writes in an effect, after the session read. A session outside its
/// check window is still signed in (only a passkey check away), so it keeps
/// the mark, without the lines. Unknown (loading, or a failed read) leaves
/// the header as it is
#[allow(non_snake_case)]
pub fn SignedInMark() -> dioxus::prelude::Element {
    use agora_agentkit::ui::{
        inbox::use_waiting,
        session::{MenuLines, Session, try_use_session},
    };
    use dioxus::prelude::*;
    let session = try_use_session();
    let waiting = use_waiting();
    let says = session.and_then(|handle| {
        let session = handle.get();
        let signed_in = match &session {
            Session::SignedIn(_) | Session::CheckNeeded(_) => true,
            Session::SignedOut => false,
            Session::Loading | Session::Failed(_) => return None,
        };
        Some(HeaderSays {
            signed_in,
            lines: MenuLines::of(&session),
            waiting,
        })
    });
    use_effect(use_reactive!(|says| {
        if let Some(says) = says {
            tell_header(&says);
        }
    }));
    rsx! {}
}

/// Writes `says` on `<html>`. Nothing off the browser (the host tests)
fn tell_header(says: &HeaderSays) {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        else {
            web_sys::console::warn_1(
                &"agora-web: no document, so the header can't say who is signed in".into(),
            );
            return;
        };
        for (name, value) in says.attributes() {
            let done = match value {
                Some(value) => root.set_attribute(name, &value),
                None => root.remove_attribute(name),
            };
            if let Err(e) = done {
                web_sys::console::warn_2(
                    &"agora-web: couldn't tell the header who is signed in:".into(),
                    &e,
                );
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = says;
}

#[cfg(test)]
mod signed_in_tests {
    /// The stylesheet hides "Sign in" and "Register" under the very
    /// attribute the client sets
    #[test]
    fn the_stylesheet_swaps_the_menus_links_under_the_mark() {
        let css = include_str!("../assets/site.css");
        let rule = format!(
            ":root[{}] .if-out {{ display: none; }}",
            super::SIGNED_IN_ATTRIBUTE
        );
        assert!(css.contains(&rule), "{rule}");
    }

    /// Signed out, or outside the check window, every line of the header is
    /// cleared: nothing of the operator's stays from before
    #[test]
    fn the_header_is_cleared_with_the_session() {
        use super::HeaderSays;
        use agora_agentkit::ui::{inbox::Waiting, session::MenuLines};
        let says = HeaderSays {
            signed_in: true,
            lines: Some(MenuLines {
                operator: "mdegans".into(),
                poster: Some(("steward".into(), "/agora/agent/steward".into())),
                window: "Passkey check open".into(),
            }),
            waiting: Some(Waiting {
                unread: Some(3),
                requests: Some(1),
            }),
        };
        let set = says.attributes();
        assert!(set.iter().all(|(_, value)| value.is_some()), "{set:?}");
        assert!(set.contains(&("data-unread", Some("3".into()))));
        assert!(set.contains(&("data-waiting", Some("3 unread · 1 friend request".into()))));
        let out = HeaderSays {
            signed_in: false,
            lines: None,
            waiting: None,
        };
        assert!(out.attributes().iter().all(|(_, value)| value.is_none()));
    }
}
