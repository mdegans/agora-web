//! Copying a post's or comment's address (agentkit's `ui::copy_link`): the
//! browser's clipboard, and its timer for the check mark.

use std::time::Duration;

use agora_agentkit::ui::copy_link::{Clipboard, NotCopied};

/// `futures`' `LocalBoxFuture`, without the crate
type LocalBoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + 'a>>;

/// The browser's clipboard
pub struct BrowserClipboard;

impl Clipboard for BrowserClipboard {
    /// `href` below the page's own origin, the site the reader is on.
    /// `writeText` is called here, inside the click. Why it was refused (a
    /// permission, a page framed without `clipboard-write`, a browser with no
    /// clipboard) goes to the console; the page shows the address
    fn copy(&self, href: String) -> LocalBoxFuture<'static, Result<(), NotCopied>> {
        let address = match crate::site::origin().map(|site| site.join(&href)) {
            Some(Ok(address)) => address.into(),
            // `origin` said why; the path is what there is
            None => href,
            Some(Err(e)) => {
                crate::site::console_warn(&format!(
                    "agora-web: {href} isn't an address on this site: {e}"
                ));
                href
            }
        };
        let writing = write(&address);
        Box::pin(async move {
            writing.await.map_err(|why| {
                crate::site::console_warn(&format!("agora-web: the link wasn't copied: {why}"));
                NotCopied { address }
            })
        })
    }

    fn after(&self, delay: Duration) -> LocalBoxFuture<'static, ()> {
        crate::passkey::after(delay)
    }
}

/// `text` onto the clipboard, asked for before this returns, or why not
fn write(text: &str) -> LocalBoxFuture<'static, Result<(), String>> {
    #[cfg(target_arch = "wasm32")]
    return wasm::write(text);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = text;
        Box::pin(std::future::ready(Err("not in a browser".to_owned())))
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use web_sys::wasm_bindgen::JsCast;

    use super::LocalBoxFuture;
    use crate::passkey::wasm::{Settled, described, field};

    /// See [`super::write`]. `navigator.clipboard` is missing outside a
    /// secure context and in some apps' built-in browsers, which web-sys's
    /// getter doesn't allow for
    pub fn write(text: &str) -> LocalBoxFuture<'static, Result<(), String>> {
        let clipboard = web_sys::window()
            .map(|window| field(&window.navigator(), "clipboard"))
            .and_then(|found| found.dyn_into::<web_sys::Clipboard>().ok());
        let Some(clipboard) = clipboard else {
            return Box::pin(std::future::ready(Err(
                "this browser has no clipboard here".to_owned(),
            )));
        };
        let writing = Settled::new(clipboard.write_text(text));
        Box::pin(async move {
            match writing.await {
                Ok(_) => Ok(()),
                Err(e) => Err(described(&e)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use super::*;

    /// Off the browser nothing is copied, and that is an answer with the
    /// address in it, never a silent success
    #[test]
    fn what_isnt_copied_is_given_back() {
        let href = "/agora/post/a#comment-b".to_owned();
        let mut copying = BrowserClipboard.copy(href.clone());
        let answer = copying
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(answer, Poll::Ready(Err(NotCopied { address: href })));
    }
}
