//! Opening an external address from app code — the one entry point every
//! link tap goes through.
//!
//! A message body, a link-preview card and a file attachment all hand their
//! address here instead of reaching for a platform API: web opens it in a new
//! tab (`window.open`), Android hands it to the system with a `VIEW` intent
//! (which is what makes a link open in a browser on a phone), and any other
//! target returns false until a desktop port fills that in.
//!
//! The scheme gate is the security boundary: only `http://` and `https://`
//! reach a platform, so a `javascript:` or `intent:` URL inside a message
//! body can never be handed to the browser or to Android's activity
//! launcher. `is_openable` is the pure half of that check, tested below.

/// Whether `url` may be handed to a platform to open: an `http://` or
/// `https://` address with a host, and no whitespace or control character
/// anywhere in it (a newline or tab inside a URL is a parser-confusion trick,
/// and a control character would reach Java's `Uri.parse` verbatim).
///
/// Everything else is refused — the other schemes (`javascript:`, `intent:`,
/// `file:`, `data:`, `mailto:`), a bare scheme with no host, an empty string,
/// and anything malformed enough to have no `//`.
pub(crate) fn is_openable(url: &str) -> bool {
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if let Some(r) = url.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    // No whitespace or control character (C0, DEL, C1) anywhere — host, path,
    // query, fragment. A newline or tab inside a URL is a parser-confusion
    // trick, and a control character reaches Java's `Uri.parse` verbatim.
    if rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    // The authority runs to the first `/`, `?` or `#`; drop any userinfo
    // (`user:pass@`) so the host is what comes after the last `@`.
    let authority = rest.find(['/', '?', '#']).map_or(rest, |i| &rest[..i]);
    let host = authority.rsplit('@').next().unwrap_or(authority);
    // Non-empty, and not just a port (`https://:8443/` has no host).
    !host.is_empty() && !host.starts_with(':')
}

/// Open `url` outside the app. False when the address is not openable or the
/// platform refused (no browser window here, no Activity to hand the intent
/// to); true when it was handed off.
pub fn open(url: &str) -> bool {
    if !is_openable(url) {
        return false;
    }
    #[cfg(target_os = "android")]
    {
        match open_android(url) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("[open_url] could not open {url}: {e}");
                false
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(w) = web_sys::window() {
            let _ = w.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
            return true;
        }
        false
    }
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    {
        // No desktop shell yet: a later port fills this in.
        false
    }
}

/// Hand the address to Android: `Uri.parse` it into an `android.net.Uri`,
/// wrap it in an `ACTION_VIEW` intent carrying `FLAG_ACTIVITY_NEW_TASK`
/// (0x10000000, needed because the intent starts from the app's own thread
/// rather than from an Activity result), and `startActivity` it on the
/// Activity. Same JNI shape as `android_ui.rs`: the ndk context's `JavaVM`,
/// this thread attached, the context object used as the Activity.
#[cfg(target_os = "android")]
fn open_android(url: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    const NEW_TASK: i32 = 0x1000_0000;

    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    // SAFETY: the context object is the Activity the wrapper mounted us in;
    // `JObject::from_raw` borrows it, the JNI call below does not take
    // ownership.
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };

    let uri_class = env
        .find_class("android/net/Uri")
        .map_err(|e| e.to_string())?;
    let action = env
        .new_string("android.intent.action.VIEW")
        .map_err(|e| e.to_string())?;
    let target = env.new_string(url).map_err(|e| e.to_string())?;
    let uri = env
        .call_static_method(
            &uri_class,
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(&target)],
        )
        .and_then(|v| v.l())
        .map_err(|e| e.to_string())?;

    let intent = env
        .new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&action), JValue::Object(&uri)],
        )
        .map_err(|e| e.to_string())?;
    env.call_method(&intent, "addFlags", "(I)V", &[JValue::Int(NEW_TASK)])
        .map_err(|e| e.to_string())?;
    env.call_method(
        &activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[JValue::Object(&intent)],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_openable;

    #[test]
    fn plain_http_and_https_are_openable() {
        assert!(is_openable("https://example.com"));
        assert!(is_openable("http://example.com"));
        assert!(is_openable("https://example.com/path"));
        assert!(is_openable("http://example.com/a/b?c=d#e"));
        assert!(is_openable("https://sub.domain.example.co.uk/x"));
        // A port, an IPv4 host, a bracketed IPv6 host, userinfo.
        assert!(is_openable("https://example.com:8443/x"));
        assert!(is_openable("http://127.0.0.1:3000/x"));
        assert!(is_openable("https://[2001:db8::1]/x"));
        assert!(is_openable("https://user@example.com/x"));
        // Trailing punctuation from a sentence keeps the host intact.
        assert!(is_openable("https://example.com."));
        assert!(is_openable("https://example.com,ok"));
    }

    #[test]
    fn other_schemes_are_refused() {
        for url in [
            "javascript:alert(1)",
            "JAVASCRIPT:alert(1)",
            "intent://scan/#Intent;scheme=http;end",
            "file:///etc/passwd",
            "data:text/html,<script>alert(1)</script>",
            "mailto:someone@example.com",
            "tel:+15551234567",
            "ftp://example.com/x",
            "ws://example.com",
            "chrome://settings",
            "content://media/external",
        ] {
            assert!(!is_openable(url), "{url} must not open");
        }
    }

    #[test]
    fn bare_or_hostless_addresses_are_refused() {
        for url in [
            "",
            " ",
            "example.com",
            "//example.com",
            "https://",
            "http://",
            "https:///path",
            "https://?q=1",
            "https://#frag",
            "https://:8443/x",
            "http://user@/x",
            "https:/example.com",
            "https:example.com",
            "httpx://example.com",
            "httpsX://example.com",
        ] {
            assert!(!is_openable(url), "{url:?} must not open");
        }
    }

    #[test]
    fn whitespace_and_control_characters_are_refused() {
        for url in [
            "https://exa mple.com",
            "https://example.com/a b",
            "https://example.com\t/x",
            "https://example.com\n/x",
            "https://exa\nmple.com",
            "https://example.com/\r\nX-Injected: 1",
            "https://example.com/\u{7f}",
            "https://example.com/\u{85}",
            " https://example.com",
            "https://example.com ",
        ] {
            assert!(!is_openable(url), "{url:?} must not open");
        }
    }

    #[test]
    fn malformed_input_is_refused() {
        for url in [
            "\u{ffff}https://example.com",
            "https://\u{0}/x",
            "https://\u{1}/x",
            "http://\u{7}/x",
        ] {
            assert!(!is_openable(url), "{url:?} must not open");
        }
    }

    /// The gate checks the SCHEME, the host's presence, and stray whitespace /
    /// control characters. It does not validate URL syntax inside an http(s)
    /// address — a bracket or a bad percent-escape in the host or path stays
    /// an http(s) URL either way, and the browser (web) or `Uri.parse`
    /// (Android) is what rejects it. Pinned here so nobody reads this as a
    /// syntax validator: what matters is that no non-http scheme can reach a
    /// platform, which the exact `https://` / `http://` prefix match guarantees.
    #[test]
    fn odd_syntax_inside_an_http_url_is_not_the_gates_concern() {
        for url in [
            "https://exa[mple.com",
            "https://example.com/%",
            "http://[::1/x",
            "https://example.com/a\\b",
        ] {
            assert!(is_openable(url), "{url:?} is still an http(s) address");
        }
    }
}
