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
//! The live generation's Ed25519 private key (Track B, B5: a sealed send
//! signs inside the envelope with it) is imported the same way, for `sign`
//! only (`importKey("pkcs8", …, {name: "Ed25519"}, false, ["sign"])`,
//! `agentkit`'s `Portal::hold_ed25519`). A browser without Ed25519 in
//! WebCrypto is refused (`KeyRefused::Unsupported`): it can still read
//! sealed messages, and can't send them sealed.
//!
//! **What is cleared:** the JS copy of the PKCS#8 (filled with zeros right
//! after the `importKey` call, which has copied it by then), and the JS copy of each
//! agreement's result (once copied into agentkit's `Zeroizing`). A
//! signature is not secret and is not cleared. **Out of reach:** the
//! browser's own copies inside WebCrypto.

use std::rc::Rc;

use agora_agentkit::ui::dm_read::{HeldEd25519, HeldX25519, KeyRefused};

use crate::passkey::LocalBoxFuture;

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

/// `pkcs8` (RFC 8410's form of an Ed25519 private key, its seed) handed to
/// the browser to hold non-extractable, for `sign`. As [`hold_x25519`]
pub fn hold_ed25519(
    pkcs8: &[u8],
) -> LocalBoxFuture<'static, Result<Rc<dyn HeldEd25519>, KeyRefused>> {
    #[cfg(target_arch = "wasm32")]
    return wasm::hold_signing(pkcs8);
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
        ui::dm_read::{HeldEd25519, HeldX25519, KeyRefused, Zeroizing},
    };
    use web_sys::{
        js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array},
        wasm_bindgen::{JsCast, JsValue},
    };

    use super::LocalBoxFuture;
    use crate::passkey::wasm::{Settled, described, field};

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
        named("X25519", public)
    }

    /// `{name}`, plus `public` when given
    fn named(name: &str, public: Option<&JsValue>) -> Result<Object, KeyRefused> {
        let algorithm = Object::new();
        let set = |name: &str, value: &JsValue| {
            Reflect::set(&algorithm, &JsValue::from_str(name), value)
                .map(|_| ())
                .map_err(|e| KeyRefused::Failed(described(&e)))
        };
        set("name", &JsValue::from_str(name))?;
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

    /// `pkcs8` imported non-extractable as `name`, for `usage` only; the JS
    /// copy cleared once `importKey` has it. The key is checked: private,
    /// of `name`, not extractable
    fn import(
        pkcs8: &[u8],
        name: &'static str,
        usage: &'static str,
    ) -> LocalBoxFuture<'static, Result<(JsValue, JsValue), KeyRefused>> {
        let buffer = Uint8Array::new_with_length(pkcs8.len() as u32);
        buffer.copy_from(pkcs8);
        let started = subtle().and_then(|subtle| {
            let algorithm: JsValue = named(name, None)?.into();
            let args = Array::of5(
                &JsValue::from_str("pkcs8"),
                &buffer,
                &algorithm,
                &JsValue::FALSE,
                &Array::of1(&JsValue::from_str(usage)),
            );
            Ok((subtle.clone(), call(&subtle, "importKey", &args)))
        });
        buffer.fill(0, 0, buffer.length());
        let started = started.and_then(|(subtle, promise)| Ok((subtle, promise?)));
        Box::pin(async move {
            let (subtle, promise) = started?;
            let key = Settled::new(promise).await.map_err(|e| refused(&e))?;
            if field(&key, "extractable").is_truthy() {
                return Err(KeyRefused::Failed(
                    "the browser made the key extractable".into(),
                ));
            }
            let kind = field(&key, "type").as_string();
            let algorithm = field(&field(&key, "algorithm"), "name").as_string();
            if kind.as_deref() != Some("private") || algorithm.as_deref() != Some(name) {
                return Err(KeyRefused::Failed(format!(
                    "the browser gave another key than a private {name} one ({kind:?}, {algorithm:?})"
                )));
            }
            // Usable for exactly what it was imported for, nothing more
            let usages = field(&key, "usages");
            let only = Array::is_array(&usages)
                && Array::from(&usages).length() == 1
                && Array::from(&usages).get(0).as_string().as_deref() == Some(usage);
            if !only {
                return Err(KeyRefused::Failed(format!(
                    "the browser gave the key other uses than {usage} only"
                )));
            }
            Ok((subtle, key))
        })
    }

    /// See [`super::hold_ed25519`]
    pub fn hold_signing(
        pkcs8: &[u8],
    ) -> LocalBoxFuture<'static, Result<Rc<dyn HeldEd25519>, KeyRefused>> {
        let imported = import(pkcs8, "Ed25519", "sign");
        Box::pin(async move {
            let (subtle, key) = imported.await?;
            Ok(Rc::new(Signing { subtle, key }) as Rc<dyn HeldEd25519>)
        })
    }

    /// A non-extractable Ed25519 `CryptoKey`
    struct Signing {
        subtle: JsValue,
        key: JsValue,
    }

    impl HeldEd25519 for Signing {
        fn sign(&self, message: &[u8]) -> LocalBoxFuture<'static, Result<[u8; 64], String>> {
            let (subtle, key) = (self.subtle.clone(), self.key.clone());
            let data = Uint8Array::from(message);
            Box::pin(async move {
                let algorithm: JsValue = named("Ed25519", None).map_err(|e| e.to_string())?.into();
                let args = Array::of3(&algorithm, &key, &data);
                let signed = call(&subtle, "sign", &args).map_err(|e| e.to_string())?;
                let signed = Settled::new(signed).await.map_err(|e| described(&e))?;
                let bytes = Uint8Array::new(&signed);
                if bytes.length() != 64 {
                    return Err(format!("sign gave {} bytes, not 64", bytes.length()));
                }
                let mut signature = [0u8; 64];
                bytes.copy_to(&mut signature[..]);
                Ok(signature)
            })
        }
    }

    /// See [`super::hold_x25519`]
    pub fn hold(pkcs8: &[u8]) -> LocalBoxFuture<'static, Result<Rc<dyn HeldX25519>, KeyRefused>> {
        let imported = import(pkcs8, "X25519", "deriveBits");
        Box::pin(async move {
            let (subtle, key) = imported.await?;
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
