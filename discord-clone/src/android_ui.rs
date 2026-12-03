//! Android-only window touches the framework has no API for yet.
//!
//! The status bar: the generated Android project uses a light system theme, so above the app sat a white bar with dark icons.
//! At startup the window's status and navigation bars take the app's own background and light icons. App code runs on
//! Android's UI thread (idealyst calls into the Activity inline), which Window's setters need. Elsewhere this does nothing.

#[cfg(target_os = "android")]
pub fn tint_system_bars() {
    if let Err(e) = tint() {
        eprintln!("[android_ui] could not tint the system bars: {e}");
    }
}

#[cfg(not(target_os = "android"))]
pub fn tint_system_bars() {}

#[cfg(target_os = "android")]
fn tint() -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    let argb = app_colour();
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
    let window = env
        .call_method(&activity, "getWindow", "()Landroid/view/Window;", &[])
        .and_then(|v| v.l())
        .map_err(|e| e.to_string())?;
    env.call_method(&window, "setStatusBarColor", "(I)V", &[JValue::Int(argb)]).map_err(|e| e.to_string())?;
    env.call_method(&window, "setNavigationBarColor", "(I)V", &[JValue::Int(argb)]).map_err(|e| e.to_string())?;
    // Light icons on the dark bar: clear SYSTEM_UI_FLAG_LIGHT_STATUS_BAR (0x2000) and _LIGHT_NAVIGATION_BAR (0x10), which the
    // light theme sets.
    let decor = env
        .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])
        .and_then(|v| v.l())
        .map_err(|e| e.to_string())?;
    let flags = env.call_method(&decor, "getSystemUiVisibility", "()I", &[]).and_then(|v| v.i()).map_err(|e| e.to_string())?;
    env.call_method(&decor, "setSystemUiVisibility", "(I)V", &[JValue::Int(flags & !0x2000 & !0x10)]).map_err(|e| e.to_string())?;
    Ok(())
}

/// The app's dark surface (the server rail's Discord grey) as an opaque ARGB int. A fixed value, not the theme's: this runs
/// at startup, before the theme is installed (reading it then panics the mount).
#[cfg(target_os = "android")]
fn app_colour() -> i32 {
    0xFF1E_1F22u32 as i32
}
