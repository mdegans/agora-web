//! The portal's event stream, over the browser's `EventSource`: agentkit's
//! `Portal::events` (`ui::notices`).
//!
//! `GET /agora/api/portal/events`, same-origin, so the session's cookie
//! goes with it and the browser sends `Sec-Fetch-Site: same-origin`, which
//! the server's origin rule takes in place of an `Origin`. Each frame's
//! `data` goes to agentkit as it comes (`FeedSender::data`, which reads it
//! as a `SignedEvent`); a frame it can't read is logged on the console, and
//! agentkit reads the inbox again for it.
//!
//! - **Reconnecting is the browser's.** After a dropped connection
//!   `EventSource` reconnects by itself and sends the last `id:` it saw as
//!   `Last-Event-ID`, so the events since are replayed and none repeated.
//!   A stream agentkit opens again later is a new source with no
//!   `Last-Event-ID`, which the server starts at now: what arrived in
//!   between gets no toast, but agentkit reads the inbox on every opening,
//!   so the count and an open inbox take it in. Only when it gives
//!   up (`error` with `readyState` `CLOSED`: the server answered with no
//!   stream, a 401 or 403 once the session or its check window ended, or a
//!   429) is agentkit told (`FeedSender::ended`), and the console warned
//!   (a browser gives the page no status, so the warning can't say which); it then asks the session,
//!   and opens a stream again only later, and only for a session that still
//!   has a poster.
//! - **One per page, none when signed out.** agentkit asks for a stream
//!   only while signed in with a poster, one at a time; dropping the feed it
//!   was given closes the source and takes its handlers off. A new stream
//!   replaces (and so closes) any the page still held.
//! - **Closed when the page is hidden for good.** On `pagehide` the source
//!   is closed and agentkit told it ended, so a page in the back-forward
//!   cache holds no connection; shown again, the page asks the session, and
//!   agentkit opens a new stream after its wait.
//!
//! Every event kind is listened for by name (agentkit's `Event::NAMES`): a
//! browser dispatches a named event only to listeners for that name.

use agora_agentkit::ui::notices::EventFeed;

/// A new stream ([`agora_agentkit::ui::session::Portal::events`]). Off the
/// browser (the host tests) a feed that never says anything
pub fn open() -> EventFeed {
    #[cfg(target_arch = "wasm32")]
    return wasm::open();
    #[cfg(not(target_arch = "wasm32"))]
    EventFeed::never()
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::cell::{Cell, RefCell};

    use agora_agentkit::{
        sse::{Event, PORTAL_EVENTS_PATH},
        ui::notices::{EventFeed, FeedSender},
    };
    use web_sys::{
        EventSource, MessageEvent,
        wasm_bindgen::{JsCast, JsValue, closure::Closure},
    };

    thread_local! {
        /// The page's one stream: its source and handlers, by number
        static HELD: RefCell<Option<(u64, Held)>> = const { RefCell::new(None) };
        /// The last stream's number
        static OPENED: Cell<u64> = const { Cell::new(0) };
    }

    /// The source's URL: [`PORTAL_EVENTS_PATH`] below the page origin's
    /// `/agora/`
    fn url() -> Option<String> {
        let origin = web_sys::window()?.location().origin().ok()?;
        let base = url::Url::parse(&origin).ok()?.join("/agora/").ok()?;
        Some(base.join(PORTAL_EVENTS_PATH).ok()?.to_string())
    }

    pub fn open() -> EventFeed {
        let Some(url) = url() else {
            web_sys::console::warn_1(
                &"agora-web: no page origin, so no notices of new messages".into(),
            );
            return EventFeed::never();
        };
        let source = match EventSource::new(&url) {
            Ok(source) => source,
            Err(e) => {
                web_sys::console::warn_2(
                    &"agora-web: couldn't open the event stream, so no notices of new messages:"
                        .into(),
                    &e,
                );
                return EventFeed::never();
            }
        };
        let number = OPENED.with(|n| {
            n.set(n.get() + 1);
            n.get()
        });
        // Dropping the feed drops this stream's holder (unless a newer one
        // replaced it), which closes the source and takes its handlers off
        let (sender, feed) = EventFeed::new(move || {
            let mine = HELD.with(|h| {
                let mut held = h.borrow_mut();
                match held.as_ref() {
                    Some((n, _)) if *n == number => held.take(),
                    _ => None,
                }
            });
            drop(mine);
        });
        let held = Held::listen(source, sender);
        // A stream the page still held is replaced, and so closed
        let replaced = HELD.with(|h| h.borrow_mut().replace((number, held)));
        drop(replaced);
        feed
    }

    /// A source and its handlers, which live as long as it does
    struct Held {
        source: EventSource,
        window: Option<web_sys::Window>,
        frame: Closure<dyn Fn(MessageEvent)>,
        hidden: Closure<dyn Fn(web_sys::Event)>,
        _opened: Closure<dyn Fn(web_sys::Event)>,
        _failed: Closure<dyn Fn(web_sys::Event)>,
    }

    impl Held {
        /// Puts the handlers on `source`, each writing to `sender`
        fn listen(source: EventSource, sender: FeedSender) -> Self {
            let opened = {
                let sender = sender.clone();
                Closure::<dyn Fn(web_sys::Event)>::new(move |_| sender.opened())
            };
            source.set_onopen(Some(opened.as_ref().unchecked_ref()));

            let frame = {
                let sender = sender.clone();
                Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
                    let Some(data) = event.data().as_string() else {
                        web_sys::console::warn_1(
                            &"agora-web: an event stream frame with no text".into(),
                        );
                        return;
                    };
                    if let Err(why) = sender.data(&data) {
                        web_sys::console::warn_2(
                            &"agora-web: an event this client can't read (the inbox is read \
                              again):"
                                .into(),
                            &JsValue::from_str(&why),
                        );
                    }
                })
            };
            for name in Event::NAMES {
                if let Err(e) =
                    source.add_event_listener_with_callback(name, frame.as_ref().unchecked_ref())
                {
                    web_sys::console::warn_2(
                        &format!("agora-web: no listener for `{name}` events:").into(),
                        &e,
                    );
                }
            }
            // An event without a name, should the server ever send one
            source.set_onmessage(Some(frame.as_ref().unchecked_ref()));

            let failed = {
                let sender = sender.clone();
                let source = source.clone();
                Closure::<dyn Fn(web_sys::Event)>::new(move |_| {
                    // Connecting again by itself: nothing to say
                    if source.ready_state() == EventSource::CLOSED {
                        web_sys::console::warn_1(
                            &"agora-web: the event stream was refused or Agora was unreachable \
                              (the browser doesn't say which; a fifth tab is refused, at 4 \
                              streams per poster): no live notices until it opens again"
                                .into(),
                        );
                        sender.ended();
                    }
                })
            };
            source.set_onerror(Some(failed.as_ref().unchecked_ref()));

            let hidden = {
                let source = source.clone();
                Closure::<dyn Fn(web_sys::Event)>::new(move |_| {
                    source.close();
                    sender.ended();
                })
            };
            let window = web_sys::window();
            match &window {
                Some(window) => {
                    if let Err(e) = window.add_event_listener_with_callback(
                        "pagehide",
                        hidden.as_ref().unchecked_ref(),
                    ) {
                        web_sys::console::warn_2(
                            &"agora-web: the event stream won't close when the page is hidden:"
                                .into(),
                            &e,
                        );
                    }
                }
                None => web_sys::console::warn_1(
                    &"agora-web: no window, so the event stream won't close when the page is \
                      hidden"
                        .into(),
                ),
            }
            Self {
                source,
                window,
                frame,
                hidden,
                _opened: opened,
                _failed: failed,
            }
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            self.source.close();
            self.source.set_onopen(None);
            self.source.set_onmessage(None);
            self.source.set_onerror(None);
            for name in Event::NAMES {
                if let Err(e) = self
                    .source
                    .remove_event_listener_with_callback(name, self.frame.as_ref().unchecked_ref())
                {
                    web_sys::console::warn_2(
                        &format!("agora-web: a closed stream's `{name}` listener stayed:").into(),
                        &e,
                    );
                }
            }
            if let Some(window) = &self.window
                && let Err(e) = window.remove_event_listener_with_callback(
                    "pagehide",
                    self.hidden.as_ref().unchecked_ref(),
                )
            {
                web_sys::console::warn_2(
                    &"agora-web: a closed event stream's pagehide listener stayed:".into(),
                    &e,
                );
            }
        }
    }
}
