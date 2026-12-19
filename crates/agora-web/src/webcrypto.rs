//! The browser's WebCrypto for the operator poster's private-message key
//! (agentkit's `Portal::hold_x25519`; agora `docs/design-operator-posting.md`,
//! Track B, "Unlock" and "The read path").
//!
//! A generation's X25519 private key is imported **non-extractable**, for
//! `deriveBits` only (`importKey("pkcs8", …, {name: "X25519"}, false,
//! ["deriveBits"])`): the page can use it while it holds the handle, and
//! can't read it back. A browser without X25519 in WebCrypto is refused
//! (`KeyRefused::Unsupported`), with no fallback to a key held in wasm (the
//! design's decision, 2026-11-23). Through `js_sys::Reflect`, as
//! [`crate::passkey`] does, so no web-sys feature or crate is added.
//!
//! **What is cleared:** the JS copy of the PKCS#8 (filled with zeros once
//! `importKey` has settled, whatever the outcome, by the future
//! [`hold_x25519`] returns: agentkit always awaits it), and the JS copy of each
//! agreement's result (once copied into agentkit's `Zeroizing`). **Out of
//! reach:** the browser's own copies inside WebCrypto.

use std::rc::Rc;

use agora_agentkit::ui::dm_read::{HeldX25519, KeyRefused};

/// `futures`' `LocalBoxFuture`, without the crate
type LocalBoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + 'a>>;

/// `pkcs8` (RFC 8410's form of an X25519 private key) handed to the
/// browser to hold non-extractable. The bytes are copied before this
/// returns. Off the browser (the host tests), refused as unsupported
pub fn hold_x25519(
    pkcs8: &[u8],
) -> LocalBoxFuture<'static, Result<Rc<dyn HeldX25519>, KeyRefused>> {
    #[cfg(target_arch = "wasm32")]
    return wasm::hold(pkcs8);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = pkcs8;
        Box::pin(std::future::ready(Err(KeyRefused::Unsupported(
            "not in a browser".into(),
        ))))
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::rc::Rc;

    use agora_agentkit::{
        envelope::EncryptionPublicKey,
        ui::dm_read::{HeldX25519, KeyRefused, Zeroizing},
    };
    use web_sys::{
        js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array},
        wasm_bindgen::{JsCast, JsValue},
    };

    use super::LocalBoxFuture;
    use crate::passkey::wasm::{Settled, described};

    fn field(target: &JsValue, name: &str) -> JsValue {
        Reflect::get(target, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
    }

    /// `crypto.subtle`, or why there is none
    fn subtle() -> Result<JsValue, KeyRefused> {
        let window =
            web_sys::window().ok_or_else(|| KeyRefused::Unsupported("no window".into()))?;
        let subtle = field(&field(&window, "crypto"), "subtle");
        if subtle.is_undefined() || subtle.is_null() {
            return Err(KeyRefused::Unsupported(
                "no WebCrypto (crypto.subtle) on this page".into(),
            ));
        }
        Ok(subtle)
    }

    /// `subtle[method](...args)`, as a promise
    fn call(subtle: &JsValue, method: &str, args: &Array) -> Result<Promise, KeyRefused> {
        let function: Function = field(subtle, method)
            .dyn_into()
            .map_err(|_| KeyRefused::Unsupported(format!("no crypto.subtle.{method}")))?;
        function
            .apply(subtle, args)
            .map_err(|e| refused(&e))?
            .dyn_into::<Promise>()
            .map_err(|_| KeyRefused::Failed(format!("crypto.subtle.{method} answered no promise")))
    }

    /// `{name: "X25519"}`, plus `public` for `deriveBits`
    fn algorithm(public: Option<&JsValue>) -> Result<Object, KeyRefused> {
        let algorithm = Object::new();
        let set = |name: &str, value: &JsValue| {
            Reflect::set(&algorithm, &JsValue::from_str(name), value)
                .map(|_| ())
                .map_err(|e| KeyRefused::Failed(described(&e)))
        };
        set("name", &JsValue::from_str("X25519"))?;
        if let Some(public) = public {
            set("public", public)?;
        }
        Ok(algorithm)
    }

    /// A refusal: `NotSupportedError` (no X25519) is this browser's lack,
    /// anything else a failure
    fn refused(e: &JsValue) -> KeyRefused {
        match field(e, "name").as_string().as_deref() {
            Some("NotSupportedError") => KeyRefused::Unsupported(described(e)),
            _ => KeyRefused::Failed(described(e)),
        }
    }

    /// See [`super::hold_x25519`]
    pub fn hold(pkcs8: &[u8]) -> LocalBoxFuture<'static, Result<Rc<dyn HeldX25519>, KeyRefused>> {
        // The JS copy, made now; cleared once the import has settled
        let buffer = Uint8Array::new_with_length(pkcs8.len() as u32);
        buffer.copy_from(pkcs8);
        let started = subtle().and_then(|subtle| {
            let algorithm: JsValue = algorithm(None)?.into();
            let args = Array::of5(
                &JsValue::from_str("pkcs8"),
                &buffer,
                &algorithm,
                &JsValue::FALSE,
                &Array::of1(&JsValue::from_str("deriveBits")),
            );
            Ok((subtle.clone(), call(&subtle, "importKey", &args)?))
        });
        Box::pin(async move {
            let outcome = match started {
                Ok((subtle, promise)) => Settled::new(promise)
                    .await
                    .map(|key| (subtle, key))
                    .map_err(|e| refused(&e)),
                Err(e) => Err(e),
            };
            buffer.fill(0, 0, buffer.length());
            let (subtle, key) = outcome?;
            // Imported as asked: a key the page could read back, or
            // anything but a private X25519 key, is refused
            if field(&key, "extractable").is_truthy() {
                return Err(KeyRefused::Failed(
                    "the browser made the key extractable".into(),
                ));
            }
            let kind = field(&key, "type").as_string();
            let name = field(&field(&key, "algorithm"), "name").as_string();
            if kind.as_deref() != Some("private") || name.as_deref() != Some("X25519") {
                return Err(KeyRefused::Failed(format!(
                    "the browser gave another key than a private X25519 one ({kind:?}, {name:?})"
                )));
            }
            Ok(Rc::new(Held { subtle, key }) as Rc<dyn HeldX25519>)
        })
    }

    /// A non-extractable X25519 `CryptoKey`
    struct Held {
        subtle: JsValue,
        key: JsValue,
    }

    impl HeldX25519 for Held {
        fn agree(
            &self,
            public: &EncryptionPublicKey,
        ) -> LocalBoxFuture<'static, Result<Zeroizing<[u8; 32]>, String>> {
            let (subtle, key) = (self.subtle.clone(), self.key.clone());
            let raw = Uint8Array::from(&public.as_bytes()[..]);
            Box::pin(async move {
                let algorithm = algorithm(None).map_err(|e| e.to_string())?;
                let args = Array::of5(
                    &JsValue::from_str("raw"),
                    &raw,
                    &algorithm,
                    &JsValue::TRUE,
                    &Array::new(),
                );
                let public = call(&subtle, "importKey", &args).map_err(|e| e.to_string())?;
                let public = Settled::new(public).await.map_err(|e| described(&e))?;
                let algorithm = algorithm_with(&public)?;
                let args = Array::of3(&algorithm, &key, &JsValue::from_f64(256.0));
                let bits = call(&subtle, "deriveBits", &args).map_err(|e| e.to_string())?;
                let bits = Settled::new(bits).await.map_err(|e| described(&e))?;
                let bytes = Uint8Array::new(&bits);
                if bytes.length() != 32 {
                    bytes.fill(0, 0, bytes.length());
                    return Err(format!("deriveBits gave {} bytes, not 32", bytes.length()));
                }
                let mut shared = Zeroizing::new([0u8; 32]);
                bytes.copy_to(&mut shared[..]);
                bytes.fill(0, 0, 32);
                Ok(shared)
            })
        }
    }

    fn algorithm_with(public: &JsValue) -> Result<Object, String> {
        algorithm(Some(public)).map_err(|e| e.to_string())
    }
}
