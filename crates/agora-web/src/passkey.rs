//! The browser's passkey prompt, for the tap a portal message takes
//! (agentkit's `Portal::passkey`).
//!
//! **The prompt opens before [`get`] returns.** A browser shows a WebAuthn
//! prompt only inside a user gesture, and Safari refuses one when an
//! awaited request came between the press and the call (the PRF test page,
//! agora `static/prf-test.js`, calls `navigator.credentials.get` straight
//! from its click handler for the same reason). agentkit calls this from
//! the press itself ("Tap your passkey to send"), after the tap's options
//! were already fetched by the press before ("Send"); the future only waits
//! for the answer.
//!
//! The options are the server's `PublicKeyCredentialRequestOptionsJSON`
//! (binary fields base64url), read with
//! `PublicKeyCredential.parseRequestOptionsFromJSON` where the browser has
//! it and by hand otherwise; the answer is `PublicKeyCredential.toJSON()`,
//! or the same shape by hand, as agora's `static/passkeys.js` does. Through
//! `js_sys::Reflect`, so no web-sys feature is needed for it.
//!
//! **PRF** (the DM-key taps, agentkit `ui::dm_key`), opt-in per call: only
//! a tap whose options carry `extensions.prf` gets a PRF result in its
//! answer; every other tap's answer has none (any `prf` is removed). The
//! options' PRF salts (`eval`, `evalByCredential`, base64url) are decoded to
//! bytes on the hand-built path ([`PrfSalts`]). The result is read as bytes
//! from `getClientExtensionResults()` only, and put in the answer as
//! base64url at `clientExtensionResults.prf.results.first` ([`with_prf`]);
//! agentkit takes it out before anything is sent.
//!
//! **What is cleared:** the JS result buffer (filled with zeros once read);
//! the bytes read from it, once encoded; `results` deleted from the
//! `toJSON()` object, and from `getClientExtensionResults()`'s, before
//! either is stringified; the text of every `JSON.stringify` once parsed;
//! and any `results` text an answer held, when [`with_prf`] replaces it.
//! **Out of reach:** the browser's own copies: the authenticator's output
//! inside the browser, and any string its `toJSON()` made before the delete
//! (JS strings can't be cleared).

use agora_agentkit::ui::session::{
    TapFailed,
    check::{Attention, CHECKS_DONE_KEY, StorageRefused},
};

/// `futures`' `LocalBoxFuture`, without the crate
pub(crate) type LocalBoxFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = T> + 'a>>;

/// The `publicKey` part of the server's options: the options themselves,
/// or their `publicKey` when they come wrapped (`{"publicKey": …}`)
pub fn public_key(options: &serde_json::Value) -> &serde_json::Value {
    options.get("publicKey").unwrap_or(options)
}

/// Opens the browser's passkey prompt for `options` now, and answers with
/// what the person tapped (`PublicKeyCredential.toJSON()`). Off the browser
/// (the host tests) there is no prompt
pub fn get(
    options: &serde_json::Value,
) -> LocalBoxFuture<'static, Result<serde_json::Value, TapFailed>> {
    #[cfg(target_arch = "wasm32")]
    return wasm::get(public_key(options));
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = public_key(options);
        Box::pin(std::future::ready(Err(TapFailed::Unsupported(
            "not in a browser".into(),
        ))))
    }
}

/// A future ready `delay` from now: the browser's `setTimeout`, awaited
/// as this module awaits the prompt's promise. agentkit's session waits
/// with it for a check window's end, to ask the server then. Off the
/// browser (the host tests), a wait that never ends
pub fn after(delay: std::time::Duration) -> LocalBoxFuture<'static, ()> {
    #[cfg(target_arch = "wasm32")]
    return wasm::after(delay);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = delay;
        Box::pin(std::future::pending())
    }
}

/// A future ready the next time the page is shown again: the tab brought
/// back (`visibilitychange` with the document no longer hidden) or the page
/// restored from the back-forward cache (`pageshow`). agentkit's session
/// asks the server about its check window then. Off the browser, never
pub fn shown_again() -> LocalBoxFuture<'static, ()> {
    #[cfg(target_arch = "wasm32")]
    return wasm::shown_again();
    #[cfg(not(target_arch = "wasm32"))]
    Box::pin(std::future::pending())
}

/// Whether the tab is looked at and when the person last gave it input
/// (agentkit's `Portal::attention`), read from the browser now. Off the
/// browser (the host tests, the server's pre-render) not looked at, as a
/// host that can't tell must say: the page then acts on a press only
pub fn attention() -> Attention {
    #[cfg(target_arch = "wasm32")]
    return wasm::attention();
    #[cfg(not(target_arch = "wasm32"))]
    Attention::default()
}

/// A future ready the next time [`attention`] may have changed: the
/// window's `visibilitychange`, `focus` or `blur`, or an input it counts.
/// One already happened since the last future was ready makes this one
/// ready at once, so none is lost between the two. Off the browser, never
pub fn attention_changed() -> LocalBoxFuture<'static, ()> {
    #[cfg(target_arch = "wasm32")]
    return wasm::attention_changed();
    #[cfg(not(target_arch = "wasm32"))]
    Box::pin(std::future::pending())
}

/// How many passkey checks have completed in this browser
/// (`localStorage[CHECKS_DONE_KEY]`, 0 when unset). A storage that can't be
/// used is refused, and the reason is logged on the console. Off the
/// browser there is no storage: refused, with nothing to log it to
pub fn checks_done() -> Result<u32, StorageRefused> {
    #[cfg(target_arch = "wasm32")]
    return wasm::checks_done();
    #[cfg(not(target_arch = "wasm32"))]
    Err(StorageRefused("not in a browser".into()))
}

/// Stores how many passkey checks have completed in this browser, as
/// [`checks_done`] reads it; a refusal is logged as there
pub fn set_checks_done(done: u32) -> Result<(), StorageRefused> {
    #[cfg(target_arch = "wasm32")]
    return wasm::set_checks_done(done);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = done;
        Err(StorageRefused("not in a browser".into()))
    }
}

/// The stored count as [`checks_done`] reads it: unset is 0, and so is a
/// value that isn't a count (said in the second member, for the console);
/// the next completed check overwrites it
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn stored_count(stored: Option<&str>) -> (u32, Option<String>) {
    match stored {
        None => (0, None),
        Some(text) => match text.trim().parse() {
            Ok(done) => (done, None),
            Err(e) => (
                0,
                Some(format!(
                    "{CHECKS_DONE_KEY} holds {text:?}, not a count ({e}); read as 0"
                )),
            ),
        },
    }
}

/// base64url (RFC 4648 §5, no padding, as WebAuthn's JSON writes it) to
/// bytes; `None` for text that isn't: a character outside the alphabet
/// (`+` and `/`, standard base64's, included), padding, a length no
/// encoding has (one past a multiple of four), or bits left over that an
/// encoder would have written as zero
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn from_b64url(text: &str) -> Option<Vec<u8>> {
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    // What is left is padding bits, zero in a canonical encoding
    (acc == 0).then_some(out)
}

/// Bytes to base64url, no padding
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn to_b64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// The binary members of the request options, decoded, for a browser
/// without `PublicKeyCredential.parseRequestOptionsFromJSON`: the
/// challenge, and each allowed credential's id in the options' order.
///
/// Only these, and PRF's salts ([`PrfSalts`]), are decoded. Any other
/// binary member of the options' `extensions` would reach the browser as
/// text, not bytes; and only `publicKey` is passed to `credentials.get`, so
/// a `mediation` beside it is dropped. Both are fine only while no tap asks
/// for another extension or for mediation (agora's message, window and
/// DM-key taps ask for neither): one that does needs it decoded here too,
/// or the hand-built path refused for it.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
#[derive(Debug, PartialEq)]
pub struct RequestBinary {
    pub challenge: Vec<u8>,
    pub allowed: Vec<Vec<u8>>,
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
impl RequestBinary {
    /// Reads them from the options' `publicKey` part, or says which isn't
    /// base64url
    pub fn of(options: &serde_json::Value) -> Result<Self, TapFailed> {
        let challenge = options
            .get("challenge")
            .and_then(|c| c.as_str())
            .and_then(from_b64url)
            .ok_or_else(|| {
                TapFailed::Failed("the tap's options have no base64url challenge".into())
            })?;
        let allowed = match options.get("allowCredentials") {
            None | Some(serde_json::Value::Null) => Vec::new(),
            Some(serde_json::Value::Array(list)) => list
                .iter()
                .map(|c| {
                    c.get("id")
                        .and_then(|id| id.as_str())
                        .and_then(from_b64url)
                        .ok_or_else(|| TapFailed::Failed("a credential id isn't base64url".into()))
                })
                .collect::<Result<_, _>>()?,
            Some(_) => {
                return Err(TapFailed::Failed(
                    "the tap's allowCredentials isn't a list".into(),
                ));
            }
        };
        Ok(Self { challenge, allowed })
    }
}

/// What a browser without `PublicKeyCredential.toJSON()` answered, read
/// from its credential: built into the same JSON by [`Self::to_json`].
///
/// `extensions` is `getClientExtensionResults()` through `JSON.stringify`,
/// so a binary member in it is not encoded (an `ArrayBuffer` stringifies
/// to `{}`); PRF's result is put in afterwards ([`with_prf`]), and no tap
/// asks for another extension (see [`RequestBinary`]).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
#[derive(Debug, Default)]
pub struct Answer {
    pub id: String,
    pub kind: String,
    pub raw_id: Vec<u8>,
    pub attachment: Option<String>,
    pub extensions: serde_json::Map<String, serde_json::Value>,
    pub client_data_json: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    pub signature: Vec<u8>,
    pub user_handle: Option<Vec<u8>>,
}

/// `PublicKeyCredential.toJSON()`'s shape for an assertion
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AnswerJson<'a> {
    id: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    raw_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    authenticator_attachment: Option<&'a str>,
    client_extension_results: &'a serde_json::Map<String, serde_json::Value>,
    response: ResponseJson,
}

/// Its `response`: the binary members base64url
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ResponseJson {
    #[serde(rename = "clientDataJSON")]
    client_data_json: String,
    authenticator_data: String,
    signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_handle: Option<String>,
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
impl Answer {
    /// `PublicKeyCredential.toJSON()`'s shape for an assertion: the binary
    /// members base64url, `userHandle` and `authenticatorAttachment` only
    /// when there is one
    pub fn to_json(&self) -> Result<serde_json::Value, TapFailed> {
        serde_json::to_value(AnswerJson {
            id: &self.id,
            kind: &self.kind,
            raw_id: to_b64url(&self.raw_id),
            authenticator_attachment: self.attachment.as_deref(),
            client_extension_results: &self.extensions,
            response: ResponseJson {
                client_data_json: to_b64url(&self.client_data_json),
                authenticator_data: to_b64url(&self.authenticator_data),
                signature: to_b64url(&self.signature),
                user_handle: self.user_handle.as_deref().map(to_b64url),
            },
        })
        .map_err(|e| TapFailed::Failed(e.to_string()))
    }
}

/// PRF's salts in the request options (WebAuthn's `prf` extension input),
/// decoded from base64url for a browser without
/// `parseRequestOptionsFromJSON`: `eval.first` and each
/// `evalByCredential` entry's `first`, the entry's key (a credential id,
/// base64url in both forms) kept as text. A `second` is refused: no tap
/// asks for one
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
#[derive(Debug, Default, PartialEq)]
pub struct PrfSalts {
    pub eval: Option<Vec<u8>>,
    pub by_credential: Vec<(String, Vec<u8>)>,
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
impl PrfSalts {
    /// Reads them from the options' `publicKey` part, or says which isn't
    /// base64url
    pub fn of(options: &serde_json::Value) -> Result<Self, TapFailed> {
        let Some(prf) = options.pointer("/extensions/prf") else {
            return Ok(Self::default());
        };
        let salt = |values: &serde_json::Value, what: &str| {
            if values.get("second").is_some() {
                return Err(TapFailed::Failed(format!(
                    "the tap's PRF {what} asks for a second salt, which this page doesn't send"
                )));
            }
            values
                .get("first")
                .and_then(|f| f.as_str())
                .and_then(from_b64url)
                .ok_or_else(|| TapFailed::Failed(format!("the tap's PRF {what} isn't base64url")))
        };
        let eval = prf.get("eval").map(|e| salt(e, "salt")).transpose()?;
        let by_credential = match prf.get("evalByCredential") {
            None | Some(serde_json::Value::Null) => Vec::new(),
            Some(serde_json::Value::Object(map)) => map
                .iter()
                .map(|(id, values)| {
                    from_b64url(id).ok_or_else(|| {
                        TapFailed::Failed("a PRF salt's credential id isn't base64url".into())
                    })?;
                    Ok((id.clone(), salt(values, "salt for a credential")?))
                })
                .collect::<Result<_, TapFailed>>()?,
            Some(_) => {
                return Err(TapFailed::Failed(
                    "the tap's evalByCredential isn't a map".into(),
                ));
            }
        };
        Ok(Self {
            eval,
            by_credential,
        })
    }
}

/// `answer` (`toJSON()`'s shape) with the browser's PRF result, only when
/// the tap `asked` for PRF (its options carry `extensions.prf`): `first`,
/// base64url, at `clientExtensionResults.prf.results.first`, and `enabled`
/// when the browser said it. Whatever `results` the answer held before (a
/// `toJSON()`'s base64 text, a stringified `ArrayBuffer`'s `{}`) is taken
/// out and its text cleared, asked or not; a tap that didn't ask is left
/// with no `prf` at all. `first`'s bytes are cleared once encoded
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn with_prf(
    answer: &mut serde_json::Value,
    mut first: Option<Vec<u8>>,
    enabled: Option<bool>,
    asked: bool,
) {
    let Some(results) = answer
        .as_object_mut()
        .map(|a| {
            a.entry("clientExtensionResults")
                .or_insert_with(empty_object)
        })
        .and_then(|r| r.as_object_mut())
    else {
        if let Some(bytes) = first.as_mut() {
            clear(bytes);
        }
        return;
    };
    if let Some(old) = results
        .get_mut("prf")
        .and_then(|p| p.as_object_mut())
        .and_then(|p| p.remove("results"))
    {
        clear_value(old);
    }
    if !asked {
        if let Some(old) = results.remove("prf") {
            clear_value(old);
        }
        if let Some(bytes) = first.as_mut() {
            clear(bytes);
        }
        return;
    }
    if first.is_none() && enabled.is_none() && !results.contains_key("prf") {
        return;
    }
    let prf = results.entry("prf").or_insert_with(empty_object);
    if !prf.is_object() {
        clear_value(std::mem::replace(prf, empty_object()));
    }
    let prf = prf.as_object_mut().expect("made an object above");
    if let Some(enabled) = enabled {
        prf.insert("enabled".into(), enabled.into());
    }
    if let Some(mut bytes) = first {
        let mut results = serde_json::Map::new();
        results.insert("first".into(), to_b64url(&bytes).into());
        prf.insert("results".into(), results.into());
        clear(&mut bytes);
    }
}

/// The answer, with its PRF result: the result read first, once (`read`:
/// its bytes and `enabled`), and only then the answer's JSON (`json`),
/// which deletes `results` from the extension results before stringifying.
/// A browser whose `getClientExtensionResults()` returns the same object
/// each time would otherwise have lost the result to that delete
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub fn answer_with_prf(
    read: impl FnOnce() -> (Option<Vec<u8>>, Option<bool>),
    json: impl FnOnce() -> Result<serde_json::Value, TapFailed>,
    asked: bool,
) -> Result<serde_json::Value, TapFailed> {
    let (first, enabled) = read();
    let mut answer = match json() {
        Ok(answer) => answer,
        Err(e) => {
            if let Some(mut bytes) = first {
                clear(&mut bytes);
            }
            return Err(e);
        }
    };
    with_prf(&mut answer, first, enabled, asked);
    Ok(answer)
}

/// Clears every string in `value` (a PRF result's text, before it goes)
fn clear_value(value: serde_json::Value) {
    match value {
        serde_json::Value::String(text) => clear_string(text),
        serde_json::Value::Array(items) => items.into_iter().for_each(clear_value),
        serde_json::Value::Object(map) => map.into_iter().for_each(|(_, v)| clear_value(v)),
        _ => {}
    }
}

/// Clears `text`'s bytes before it is freed
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
fn clear_string(text: String) {
    let mut bytes = text.into_bytes();
    clear(&mut bytes);
}

fn empty_object() -> serde_json::Value {
    serde_json::Map::new().into()
}

/// Overwrites `bytes` with zeros, in writes the compiler keeps
fn clear(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // SAFETY: `b` is a valid, aligned, exclusive reference
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod wasm {
    use std::{
        cell::RefCell,
        future::Future,
        pin::Pin,
        rc::Rc,
        task::{Context, Poll, Waker},
    };

    use agora_agentkit::ui::session::TapFailed;
    use web_sys::{
        js_sys::{self, Array, Function, JSON, Object, Promise, Reflect, Uint8Array},
        wasm_bindgen::{JsCast, JsValue, closure::Closure},
    };

    use super::{Answer, LocalBoxFuture, PrfSalts, RequestBinary};

    /// See [`super::after`]. `setTimeout` takes a signed 32-bit count of
    /// milliseconds; agentkit never asks for more than 20 days
    pub fn after(delay: std::time::Duration) -> LocalBoxFuture<'static, ()> {
        let ms = i32::try_from(delay.as_millis()).unwrap_or(i32::MAX);
        let promise = Promise::new(&mut |resolve: Function, _reject: Function| {
            let set = web_sys::window().map(|window| {
                window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms)
            });
            match set {
                Some(Ok(_)) => {}
                Some(Err(e)) => web_sys::console::warn_2(
                    &"agora-web: no timer, so a check window's end is learned from a refusal only:"
                        .into(),
                    &e,
                ),
                None => web_sys::console::warn_1(
                    &"agora-web: no window, so a check window's end is learned from a refusal only"
                        .into(),
                ),
            }
        });
        Box::pin(async move {
            // A timer's promise only resolves
            let _ = Settled::new(promise).await;
        })
    }

    thread_local! {
        /// The promises waiting for the page to be shown again
        static WAITING: RefCell<Vec<Function>> = const { RefCell::new(Vec::new()) };
        /// The two listeners are on (once per page)
        static LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// See [`super::shown_again`]
    pub fn shown_again() -> LocalBoxFuture<'static, ()> {
        listen_for_shown();
        let promise = Promise::new(&mut |resolve: Function, _reject: Function| {
            WAITING.with(|w| w.borrow_mut().push(resolve));
        });
        Box::pin(async move {
            // It only resolves
            let _ = Settled::new(promise).await;
        })
    }

    /// Puts the `visibilitychange` and `pageshow` listeners on, once: each
    /// wakes every waiting promise when the document isn't hidden. Warned
    /// on the console when they can't be, so a failure isn't silent (the
    /// page then learns of its window from the timer and refusals only)
    fn listen_for_shown() {
        if LISTENING.with(|l| l.replace(true)) {
            return;
        }
        let Some(window) = web_sys::window() else {
            web_sys::console::warn_1(
                &"agora-web: no window, so a page shown again doesn't ask about its check window"
                    .into(),
            );
            return;
        };
        let wake = Closure::<dyn Fn(JsValue)>::new(|event: JsValue| {
            let hidden = web_sys::window()
                .and_then(|w| w.document())
                .is_some_and(|d| d.hidden());
            if hidden {
                return;
            }
            // A `pageshow` counts only for a page restored from the
            // back-forward cache (`persisted`): a fresh load asks anyway
            let kind = Reflect::get(&event, &"type".into())
                .ok()
                .and_then(|t| t.as_string());
            if kind.as_deref() == Some("pageshow")
                && !Reflect::get(&event, &"persisted".into())
                    .ok()
                    .is_some_and(|p| p.is_truthy())
            {
                return;
            }
            let waiting = WAITING.with(|w| std::mem::take(&mut *w.borrow_mut()));
            for resolve in waiting {
                if let Err(e) = resolve.call0(&JsValue::NULL) {
                    web_sys::console::warn_2(
                        &"agora-web: a wait for the page shown again failed:".into(),
                        &e,
                    );
                }
            }
        });
        let on = |target: &web_sys::EventTarget, event: &str| {
            if let Err(e) =
                target.add_event_listener_with_callback(event, wake.as_ref().unchecked_ref())
            {
                web_sys::console::warn_2(
                    &format!("agora-web: no {event} listener, so a page shown again may not ask about its check window:").into(),
                    &e,
                );
            }
        };
        on(&window, "pageshow");
        match window.document() {
            Some(document) => on(&document, "visibilitychange"),
            None => web_sys::console::warn_1(
                &"agora-web: no document, so a tab brought back doesn't ask about its check window"
                    .into(),
            ),
        }
        // The page's whole life: never removed
        wake.forget();
    }

    /// The check's own button, whose input [`listen_for_attention`] does
    /// not count (agentkit's `WindowCheckView`: a `button` inside
    /// `.ui-window-check`)
    const CHECK_BUTTON: &str = ".ui-window-check button";

    thread_local! {
        /// The last input counted, by agentkit's `Portal::now` clock: only
        /// `last_input` is kept (this crate names no chrono of its own)
        static LAST_INPUT: std::cell::Cell<super::Attention> =
            std::cell::Cell::new(super::Attention::default());
        /// An attention event came since the last `attention_changed`
        /// future was ready (or since the page loaded)
        static ATTENTION_MOVED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
        /// The promises waiting for the next attention event
        static ATTENDING: RefCell<Vec<Function>> = const { RefCell::new(Vec::new()) };
        /// The attention listeners are on (once per page)
        static ATTENTION_LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// See [`super::attention`]: `visibilityState` and `hasFocus()` read
    /// now; a `hasFocus()` that throws is warned and read as not focused
    pub fn attention() -> super::Attention {
        listen_for_attention();
        let document = web_sys::window().and_then(|w| w.document());
        let visible = document
            .as_ref()
            .is_some_and(|d| d.visibility_state() == web_sys::VisibilityState::Visible);
        let focused = match document.as_ref().map(|d| d.has_focus()) {
            Some(Ok(focused)) => focused,
            Some(Err(e)) => {
                web_sys::console::warn_2(
                    &"agora-web: document.hasFocus() failed; read as not focused:".into(),
                    &e,
                );
                false
            }
            None => false,
        };
        super::Attention {
            visible,
            focused,
            last_input: LAST_INPUT.with(|l| l.get().last_input),
        }
    }

    /// See [`super::attention_changed`]
    pub fn attention_changed() -> LocalBoxFuture<'static, ()> {
        listen_for_attention();
        if ATTENTION_MOVED.with(|m| m.replace(false)) {
            return Box::pin(std::future::ready(()));
        }
        let promise = Promise::new(&mut |resolve: Function, _reject: Function| {
            ATTENDING.with(|w| w.borrow_mut().push(resolve));
        });
        Box::pin(async move {
            // It only resolves
            let _ = Settled::new(promise).await;
        })
    }

    /// Wakes every waiting `attention_changed` future, or marks the event
    /// for the next one when none waits
    fn attention_moved() {
        let waiting = ATTENDING.with(|w| std::mem::take(&mut *w.borrow_mut()));
        if waiting.is_empty() {
            ATTENTION_MOVED.with(|m| m.set(true));
            return;
        }
        ATTENTION_MOVED.with(|m| m.set(false));
        for resolve in waiting {
            if let Err(e) = resolve.call0(&JsValue::NULL) {
                web_sys::console::warn_2(
                    &"agora-web: a wait for the tab's attention failed:".into(),
                    &e,
                );
            }
        }
    }

    /// Puts the attention listeners on, once: `visibilitychange` on the
    /// document, `focus` and `blur` on the window, and the inputs
    /// (`pointerdown`, `keydown`, `touchstart`, trusted only, in the capture
    /// phase so a handler that stops them can't hide them) that are not
    /// aimed at the check's own button. Warned on the console when one
    /// can't be put on (the page then acts on a press only)
    fn listen_for_attention() {
        if ATTENTION_LISTENING.with(|l| l.replace(true)) {
            return;
        }
        let Some(window) = web_sys::window() else {
            web_sys::console::warn_1(
                &"agora-web: no window, so the passkey check acts on a press only".into(),
            );
            return;
        };
        let moved = Closure::<dyn Fn(JsValue)>::new(|_event: JsValue| attention_moved());
        let input = Closure::<dyn Fn(web_sys::Event)>::new(|event: web_sys::Event| {
            if !event.is_trusted() {
                return;
            }
            let on_the_button = event
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|e| matches!(e.closest(CHECK_BUTTON), Ok(Some(_))));
            if on_the_button {
                return;
            }
            let now = agora_agentkit::ui::session::Portal::now(&crate::session::ApiPortal);
            LAST_INPUT.with(|l| {
                l.set(super::Attention {
                    last_input: Some(now),
                    ..super::Attention::default()
                })
            });
            attention_moved();
        });
        let on = |target: &web_sys::EventTarget,
                  event: &str,
                  listener: &Function,
                  capture: bool| {
            if let Err(e) =
                target.add_event_listener_with_callback_and_bool(event, listener, capture)
            {
                web_sys::console::warn_2(
                    &format!("agora-web: no {event} listener, so the passkey check may not see the tab's attention:").into(),
                    &e,
                );
            }
        };
        let moved_fn: &Function = moved.as_ref().unchecked_ref();
        let input_fn: &Function = input.as_ref().unchecked_ref();
        on(&window, "focus", moved_fn, false);
        on(&window, "blur", moved_fn, false);
        for event in ["pointerdown", "keydown", "touchstart"] {
            on(&window, event, input_fn, true);
        }
        match window.document() {
            Some(document) => on(&document, "visibilitychange", moved_fn, false),
            None => web_sys::console::warn_1(
                &"agora-web: no document, so the passkey check doesn't see the tab hidden or shown"
                    .into(),
            ),
        }
        // The page's whole life: never removed
        moved.forget();
        input.forget();
    }

    /// `localStorage`, or why it can't be used (warned on the console)
    fn storage() -> Result<web_sys::Storage, super::StorageRefused> {
        let refused = |why: &str, e: Option<&JsValue>| {
            let said = format!(
                "agora-web: localStorage can't be used ({why}), so the passkey check explains itself every time"
            );
            match e {
                Some(e) => web_sys::console::warn_2(&said.into(), e),
                None => web_sys::console::warn_1(&said.into()),
            }
            super::StorageRefused(match e {
                Some(e) => format!("{why}: {}", described(e)),
                None => why.into(),
            })
        };
        let window = web_sys::window().ok_or_else(|| refused("no window", None))?;
        match window.local_storage() {
            Ok(Some(storage)) => Ok(storage),
            Ok(None) => Err(refused("the browser has none", None)),
            Err(e) => Err(refused("its getter threw", Some(&e))),
        }
    }

    /// See [`super::checks_done`]
    pub fn checks_done() -> Result<u32, super::StorageRefused> {
        let stored = storage()?.get_item(super::CHECKS_DONE_KEY).map_err(|e| {
            web_sys::console::warn_2(
                &"agora-web: reading localStorage failed, so the passkey check explains itself every time:".into(),
                &e,
            );
            super::StorageRefused(described(&e))
        })?;
        let (done, odd) = super::stored_count(stored.as_deref());
        if let Some(odd) = odd {
            web_sys::console::warn_1(&format!("agora-web: {odd}").into());
        }
        Ok(done)
    }

    /// See [`super::set_checks_done`]
    pub fn set_checks_done(done: u32) -> Result<(), super::StorageRefused> {
        storage()?
            .set_item(super::CHECKS_DONE_KEY, &done.to_string())
            .map_err(|e| {
                web_sys::console::warn_2(
                    &"agora-web: writing localStorage failed, so the passkey check explains itself every time:".into(),
                    &e,
                );
                super::StorageRefused(described(&e))
            })
    }

    /// See [`super::get`]: the prompt is opened here, synchronously
    pub fn get(
        options: &serde_json::Value,
    ) -> LocalBoxFuture<'static, Result<serde_json::Value, TapFailed>> {
        let started = start(options);
        let asked = options.pointer("/extensions/prf").is_some();
        Box::pin(async move {
            let credential = Settled::new(started?).await.map_err(|e| failure(&e))?;
            if credential.is_null() || credential.is_undefined() {
                return Err(TapFailed::Failed("no passkey answer came back".into()));
            }
            to_json(&credential, asked)
        })
    }

    /// `target[name]`, `undefined` when it can't be read (also
    /// [`crate::webcrypto`]'s)
    pub(crate) fn field(target: &JsValue, name: &str) -> JsValue {
        Reflect::get(target, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
    }

    fn set(target: &JsValue, name: &str, value: &JsValue) -> Result<(), TapFailed> {
        Reflect::set(target, &JsValue::from_str(name), value)
            .map(|_| ())
            .map_err(|e| TapFailed::Failed(described(&e)))
    }

    /// `navigator.credentials.get({publicKey})`, called now
    fn start(options: &serde_json::Value) -> Result<Promise, TapFailed> {
        let window = web_sys::window().ok_or_else(|| TapFailed::Unsupported("no window".into()))?;
        let credentials = field(&field(&window, "navigator"), "credentials");
        let get = field(&credentials, "get");
        let get: Function = get
            .dyn_into()
            .map_err(|_| TapFailed::Unsupported("no passkeys (WebAuthn) in this browser".into()))?;
        let public_key = request_options(&window, options)?;
        let argument = Object::new();
        set(&argument, "publicKey", &public_key)?;
        let promise = get
            .call1(&credentials, &argument)
            .map_err(|e| failure(&e))?;
        promise
            .dyn_into::<Promise>()
            .map_err(|_| TapFailed::Failed("credentials.get answered no promise".into()))
    }

    /// The options as the browser takes them: through
    /// `PublicKeyCredential.parseRequestOptionsFromJSON` where it exists,
    /// else with the binary fields (the challenge, each credential's id)
    /// decoded from base64url here
    fn request_options(
        window: &JsValue,
        options: &serde_json::Value,
    ) -> Result<JsValue, TapFailed> {
        let text = serde_json::to_string(options).map_err(|e| TapFailed::Failed(e.to_string()))?;
        let parsed = JSON::parse(&text).map_err(|e| TapFailed::Failed(described(&e)))?;
        let class = field(window, "PublicKeyCredential");
        if class.is_undefined() {
            return Err(TapFailed::Unsupported(
                "no passkeys (WebAuthn) in this browser".into(),
            ));
        }
        if let Ok(parse) = field(&class, "parseRequestOptionsFromJSON").dyn_into::<Function>() {
            return parse.call1(&class, &parsed).map_err(|e| failure(&e));
        }
        let binary = RequestBinary::of(options)?;
        let salts = PrfSalts::of(options)?;
        set(&parsed, "challenge", &bytes(&binary.challenge))?;
        if let Ok(allowed) = field(&parsed, "allowCredentials").dyn_into::<Array>() {
            for (credential, id) in allowed.iter().zip(&binary.allowed) {
                set(&credential, "id", &bytes(id))?;
            }
        }
        let prf = field(&field(&parsed, "extensions"), "prf");
        if let Some(salt) = &salts.eval {
            set(&field(&prf, "eval"), "first", &bytes(salt))?;
        }
        let by_credential = field(&prf, "evalByCredential");
        for (id, salt) in &salts.by_credential {
            set(&field(&by_credential, id), "first", &bytes(salt))?;
        }
        Ok(parsed)
    }

    /// `bytes` as an `ArrayBuffer`
    fn bytes(bytes: &[u8]) -> JsValue {
        Uint8Array::from(bytes).buffer().into()
    }

    /// An `ArrayBuffer` field's bytes; `None` when absent
    fn bytes_field(target: &JsValue, name: &str) -> Option<Vec<u8>> {
        let value = field(target, name);
        if value.is_null() || value.is_undefined() {
            return None;
        }
        Some(Uint8Array::new(&value).to_vec())
    }

    /// A JS value as JSON, through `JSON.stringify`; the text is cleared
    /// once read
    fn as_json(value: &JsValue) -> Result<serde_json::Value, TapFailed> {
        let text = JSON::stringify(value)
            .map_err(|e| TapFailed::Failed(described(&e)))?
            .as_string()
            .unwrap_or_default();
        let read = serde_json::from_str(&text).map_err(|e| TapFailed::Failed(e.to_string()));
        super::clear_string(text);
        read
    }

    /// `delete target.clientExtensionResults.prf.results`, so a PRF result
    /// a JS object carries is never stringified into the page's memory
    fn drop_prf_results(target: &JsValue) {
        let prf = field(&field(target, "clientExtensionResults"), "prf");
        if prf.is_object() {
            // A refused delete leaves `results` to `with_prf`, which clears it
            let _ = Reflect::delete_property::<Object>(
                prf.unchecked_ref(),
                &JsValue::from_str("results"),
            );
        }
    }

    /// `credential.toJSON()` where the browser has it, else the same shape
    /// by hand ([`Answer`]); either way with the PRF result
    /// ([`super::with_prf`])
    fn to_json(credential: &JsValue, asked: bool) -> Result<serde_json::Value, TapFailed> {
        super::answer_with_prf(|| prf_result(credential), || json_of(credential), asked)
    }

    /// `getClientExtensionResults().prf`: the result's bytes (its buffer
    /// then cleared) and `enabled`
    fn prf_result(credential: &JsValue) -> (Option<Vec<u8>>, Option<bool>) {
        let Ok(results) = field(credential, "getClientExtensionResults").dyn_into::<Function>()
        else {
            return (None, None);
        };
        let Ok(results) = results.call0(credential) else {
            return (None, None);
        };
        let prf = field(&results, "prf");
        let enabled = field(&prf, "enabled").as_bool();
        let first = field(&field(&prf, "results"), "first");
        if first.is_null() || first.is_undefined() {
            return (None, enabled);
        }
        let view = Uint8Array::new(&first);
        let bytes = view.to_vec();
        view.fill(0, 0, view.length());
        (Some(bytes), enabled)
    }

    /// `credential.toJSON()` where the browser has it, else the same shape
    /// by hand ([`Answer`])
    fn json_of(credential: &JsValue) -> Result<serde_json::Value, TapFailed> {
        if let Ok(to_json) = field(credential, "toJSON").dyn_into::<Function>() {
            let object = to_json.call0(credential).map_err(|e| failure(&e))?;
            drop_prf_results(&object);
            return as_json(&object);
        }
        let response = field(credential, "response");
        let required = |name: &str| {
            bytes_field(&response, name)
                .ok_or_else(|| TapFailed::Failed(format!("the passkey's answer has no {name}")))
        };
        // No results, or results that aren't an object: none
        let extensions = match field(credential, "getClientExtensionResults").dyn_into::<Function>()
        {
            Ok(f) => match as_json(&{
                let results = f.call0(credential).map_err(|e| failure(&e))?;
                let prf = field(&results, "prf");
                if prf.is_object() {
                    // Its `ArrayBuffer` would stringify to `{}`: nothing to keep
                    let _ = Reflect::delete_property::<Object>(
                        prf.unchecked_ref(),
                        &JsValue::from_str("results"),
                    );
                }
                results
            })? {
                serde_json::Value::Object(results) => results,
                _ => serde_json::Map::new(),
            },
            Err(_) => serde_json::Map::new(),
        };
        Answer {
            id: field(credential, "id").as_string().unwrap_or_default(),
            kind: field(credential, "type").as_string().unwrap_or_default(),
            raw_id: bytes_field(credential, "rawId").unwrap_or_default(),
            attachment: field(credential, "authenticatorAttachment").as_string(),
            extensions,
            client_data_json: required("clientDataJSON")?,
            authenticator_data: required("authenticatorData")?,
            signature: required("signature")?,
            user_handle: bytes_field(&response, "userHandle"),
        }
        .to_json()
    }

    /// A DOMException's `name: message`, or whatever it says of itself
    /// A JS error in words: its `name` and `message` (also
    /// [`crate::webcrypto`]'s)
    pub(crate) fn described(e: &JsValue) -> String {
        let name = field(e, "name").as_string();
        let message = field(e, "message").as_string();
        match (name, message) {
            (Some(name), Some(message)) => format!("{name}: {message}"),
            (Some(name), None) => name,
            (None, Some(message)) => message,
            (None, None) => js_sys::JsString::from(e.clone()).into(),
        }
    }

    /// What a refused prompt means: WebAuthn's `NotAllowedError` is a
    /// cancel or a timeout (the two aren't told apart, by design)
    fn failure(e: &JsValue) -> TapFailed {
        match field(e, "name").as_string().as_deref() {
            Some("NotAllowedError" | "AbortError") => TapFailed::Cancelled,
            Some("NotSupportedError" | "SecurityError") => TapFailed::Unsupported(described(e)),
            _ => TapFailed::Failed(described(e)),
        }
    }

    /// A promise as a future, without wasm-bindgen-futures: `then` stores
    /// the outcome and wakes the task
    pub(crate) struct Settled {
        state: Rc<RefCell<State>>,
        /// Kept alive until the promise settles: resolved, rejected
        _handlers: [Handler; 2],
    }

    /// A promise's `then` callback
    type Handler = Closure<dyn FnMut(JsValue)>;

    #[derive(Default)]
    struct State {
        outcome: Option<Result<JsValue, JsValue>>,
        waker: Option<Waker>,
    }

    impl Settled {
        pub(crate) fn new(promise: Promise) -> Self {
            let state = Rc::new(RefCell::new(State::default()));
            let settle = |ok: bool| {
                let state = state.clone();
                Closure::<dyn FnMut(JsValue)>::new(move |value: JsValue| {
                    let mut state = state.borrow_mut();
                    state.outcome = Some(if ok { Ok(value) } else { Err(value) });
                    if let Some(waker) = state.waker.take() {
                        waker.wake();
                    }
                })
            };
            let (resolved, rejected) = (settle(true), settle(false));
            // The promise `then2` makes is dropped: both outcomes are handled
            let _ = promise.then2(&resolved, &rejected);
            Self {
                state,
                _handlers: [resolved, rejected],
            }
        }
    }

    impl Future for Settled {
        type Output = Result<JsValue, JsValue>;

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            let mut state = self.state.borrow_mut();
            match state.outcome.take() {
                Some(outcome) => Poll::Ready(outcome),
                None => {
                    state.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// base64url both ways, as WebAuthn's JSON writes it (no padding)
    #[test]
    fn base64url_round_trips() {
        for bytes in [
            &b""[..],
            b"f",
            b"fo",
            b"foo",
            b"foob",
            b"fooba",
            b"foobar",
            &[0xfb, 0xff, 0xfe],
        ] {
            let text = to_b64url(bytes);
            assert!(!text.contains('='), "{text}");
            assert_eq!(from_b64url(&text).as_deref(), Some(bytes), "{text}");
        }
        assert_eq!(to_b64url(b"foobar"), "Zm9vYmFy");
        assert_eq!(to_b64url(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(from_b64url("not base64!"), None);
    }

    /// Anything that isn't base64url as WebAuthn writes it is refused, not
    /// read as something else: standard base64's `+` and `/`, padding, a
    /// length no encoding has, and bits an encoder would have zeroed
    #[test]
    fn malformed_base64url_is_refused() {
        for text in [
            "+__-", "-__+", "/w", "_w/", "Zm9vYg==", "Zm9vYg=", "Zg=", "A", "Zm9vY",
            // "f" is "Zg"; "Zh" has the leftover bits set
            "Zh", " Zg", "Zg\n",
        ] {
            assert_eq!(from_b64url(text), None, "{text:?}");
        }
        assert_eq!(from_b64url("Zg").as_deref(), Some(&b"f"[..]));
        assert_eq!(from_b64url("").as_deref(), Some(&b""[..]));
    }

    fn json(text: &str) -> serde_json::Value {
        serde_json::from_str(text).unwrap()
    }

    /// The hand-built path decodes the challenge and each allowed
    /// credential's id, in order, and refuses options it can't read
    #[test]
    fn the_request_options_binary_members_are_decoded() {
        // "challenge", [1, 2, 3] and [0xfb, 0xff], base64url
        let options = json(
            r#"{"challenge": "Y2hhbGxlbmdl", "rpId": "localhost",
                "allowCredentials": [{"type": "public-key", "id": "AQID"},
                                     {"type": "public-key", "id": "-_8"}],
                "userVerification": "required"}"#,
        );
        assert_eq!(
            RequestBinary::of(&options).unwrap(),
            RequestBinary {
                challenge: b"challenge".to_vec(),
                allowed: vec![vec![1, 2, 3], vec![0xfb, 0xff]],
            }
        );
        let none = json(r#"{"challenge": "AAAA"}"#);
        assert_eq!(
            RequestBinary::of(&none).unwrap().allowed,
            Vec::<Vec<u8>>::new()
        );
        for bad in [
            r#"{"rpId": "localhost"}"#,
            r#"{"challenge": "AA+A"}"#,
            r#"{"challenge": 7}"#,
            r#"{"challenge": "AAAA", "allowCredentials": [{"id": "a/b"}]}"#,
            r#"{"challenge": "AAAA", "allowCredentials": [{"type": "public-key"}]}"#,
            r#"{"challenge": "AAAA", "allowCredentials": {"id": "AAAA"}}"#,
        ] {
            assert!(
                matches!(RequestBinary::of(&json(bad)), Err(TapFailed::Failed(_))),
                "{bad}"
            );
        }
    }

    /// The answer built by hand has `toJSON()`'s shape, which the server
    /// reads (`AssertionResponse`): binary members base64url, the optional
    /// ones only when present
    #[test]
    fn the_answer_is_built_in_to_jsons_shape() {
        let answer = Answer {
            id: "a2V5".into(),
            kind: "public-key".into(),
            raw_id: b"key".to_vec(),
            attachment: Some("platform".into()),
            extensions: serde_json::Map::new(),
            client_data_json: b"{}".to_vec(),
            authenticator_data: vec![0; 3],
            signature: vec![0x30, 0x45],
            user_handle: Some(b"user".to_vec()),
        };
        assert_eq!(
            answer.to_json().unwrap(),
            json(
                r#"{"id": "a2V5", "type": "public-key", "rawId": "a2V5",
                    "authenticatorAttachment": "platform",
                    "clientExtensionResults": {},
                    "response": {"clientDataJSON": "e30", "authenticatorData": "AAAA",
                                 "signature": "MEU", "userHandle": "dXNlcg"}}"#
            )
        );
        // No attachment and no user handle: left out
        let bare = Answer::default().to_json().unwrap();
        assert!(bare.get("authenticatorAttachment").is_none(), "{bare}");
        assert!(bare["response"].get("userHandle").is_none(), "{bare}");
        assert_eq!(bare["clientExtensionResults"], json("{}"));
    }

    /// The stored count: unset is 0, a count reads as itself, and anything
    /// else reads as 0 with a reason for the console (the next check
    /// overwrites it)
    #[test]
    fn the_stored_count_is_read_leniently_and_says_so() {
        assert_eq!(stored_count(None), (0, None));
        assert_eq!(stored_count(Some("3")), (3, None));
        assert_eq!(stored_count(Some(" 7 ")), (7, None));
        for odd in ["", "x", "-1", "4294967296", "1.5"] {
            let (done, said) = stored_count(Some(odd));
            assert_eq!(done, 0, "{odd:?}");
            let said = said.expect(odd);
            assert!(
                said.contains(CHECKS_DONE_KEY) && said.contains("read as 0"),
                "{said}"
            );
        }
    }

    /// Off the browser: not looked at, and no storage, said as a refusal
    #[test]
    fn off_the_browser_the_check_acts_on_a_press_only() {
        assert!(!attention().looked_at());
        assert_eq!(attention().last_input, None);
        assert!(checks_done().is_err());
        assert!(set_checks_done(1).is_err());
    }

    /// PRF's salts are decoded for the hand-built path: `eval` and each
    /// credential's, its key kept as text; a malformed one or a second
    /// salt is refused, never passed on as text
    #[test]
    fn prf_salts_are_decoded() {
        let options = json(
            r#"{"challenge": "AAAA", "extensions": {"prf": {
                "eval": {"first": "AQID"},
                "evalByCredential": {"-_8": {"first": "BAUG"}}}}}"#,
        );
        assert_eq!(
            PrfSalts::of(&options).unwrap(),
            PrfSalts {
                eval: Some(vec![1, 2, 3]),
                by_credential: vec![("-_8".into(), vec![4, 5, 6])],
            }
        );
        assert_eq!(
            PrfSalts::of(&json(r#"{"challenge": "AAAA"}"#)).unwrap(),
            PrfSalts::default()
        );
        for bad in [
            r#"{"extensions": {"prf": {"eval": {"first": "a+b"}}}}"#,
            r#"{"extensions": {"prf": {"eval": {"first": "AQID", "second": "AQID"}}}}"#,
            r#"{"extensions": {"prf": {"evalByCredential": {"a/b": {"first": "AQID"}}}}}"#,
            r#"{"extensions": {"prf": {"evalByCredential": [1]}}}"#,
        ] {
            assert!(
                matches!(PrfSalts::of(&json(bad)), Err(TapFailed::Failed(_))),
                "{bad}"
            );
        }
    }

    /// The PRF result goes into the answer as base64url, over whatever a
    /// `toJSON()` put there (a stringified `ArrayBuffer`'s `{}`); with none,
    /// no `results` is left to be read as one
    #[test]
    fn the_prf_result_is_put_in_the_answer() {
        let mut answer = json(
            r#"{"id": "a2V5", "clientExtensionResults": {"prf": {"results": {"first": {}}}}}"#,
        );
        with_prf(&mut answer, Some(vec![1, 2, 3]), Some(true), true);
        assert_eq!(
            answer["clientExtensionResults"],
            json(r#"{"prf": {"enabled": true, "results": {"first": "AQID"}}}"#)
        );
        let mut bare = json(r#"{"id": "a2V5"}"#);
        with_prf(&mut bare, None, None, true);
        assert_eq!(
            bare,
            json(r#"{"id": "a2V5", "clientExtensionResults": {}}"#)
        );
        let mut stale = json(r#"{"clientExtensionResults": {"prf": {"results": {"first": {}}}}}"#);
        with_prf(&mut stale, None, Some(false), true);
        assert_eq!(
            stale["clientExtensionResults"],
            json(r#"{"prf": {"enabled": false}}"#)
        );
    }

    /// A Chrome-style `toJSON()` answer carries the result as base64 text:
    /// it never survives into the answer, which holds only what was read
    /// as bytes; and a tap that didn't ask for PRF is left with none
    #[test]
    fn a_tojson_prf_text_never_survives() {
        let chrome = r#"{"id": "a2V5", "clientExtensionResults":
            {"prf": {"enabled": true, "results": {"first": "c2VjcmV0LXByZi1vdXRwdXQ"}}}}"#;
        let mut answer = json(chrome);
        with_prf(&mut answer, Some(vec![7; 32]), Some(true), true);
        let sent = answer.to_string();
        assert!(!sent.contains("c2VjcmV0LXByZi1vdXRwdXQ"), "{sent}");
        assert_eq!(
            answer["clientExtensionResults"]["prf"]["results"]["first"],
            to_b64url(&[7; 32])
        );
        let mut unasked = json(chrome);
        with_prf(&mut unasked, Some(vec![7; 32]), Some(true), false);
        assert_eq!(unasked["clientExtensionResults"], json("{}"));
        // Bytes read but no result given: the old text goes all the same
        let mut none = json(chrome);
        with_prf(&mut none, None, Some(true), true);
        assert!(!none.to_string().contains("c2VjcmV0"), "{none}");
    }

    /// A browser that returns the same extension-results object each time:
    /// the result is read before the answer's JSON deletes it, so it
    /// survives into the answer
    #[test]
    fn the_prf_result_is_read_before_it_is_deleted() {
        use std::cell::RefCell;
        // The one object: its `results` present until the JSON is made
        let object = RefCell::new(Some(vec![9u8; 32]));
        let answer = answer_with_prf(
            || (object.borrow().clone(), Some(true)),
            || {
                object.borrow_mut().take();
                Ok(json(
                    r#"{"id": "a2V5", "clientExtensionResults": {"prf": {"enabled": true}}}"#,
                ))
            },
            true,
        )
        .unwrap();
        assert_eq!(
            answer["clientExtensionResults"]["prf"]["results"]["first"],
            to_b64url(&[9; 32])
        );
        assert!(object.borrow().is_none(), "deleted after the read");
    }

    /// Wrapped or not, the `publicKey` part is what the prompt takes
    #[test]
    fn the_public_key_part_is_read_either_way() {
        let inner: serde_json::Value =
            serde_json::from_str(r#"{"challenge":"AAAA","rpId":"localhost"}"#).unwrap();
        assert_eq!(public_key(&inner), &inner);
        let wrapped: serde_json::Value =
            serde_json::from_str(r#"{"publicKey":{"challenge":"AAAA","rpId":"localhost"}}"#)
                .unwrap();
        assert_eq!(public_key(&wrapped), &inner);
    }
}
