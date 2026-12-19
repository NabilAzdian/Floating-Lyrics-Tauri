#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "windows")]
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            concat!(
                "--disable-gpu-shader-disk-cache ",
                "--disk-cache-size=4194304 ",
                "--media-cache-size=1048576 ",
                "--renderer-process-limit=1 ",
                "--js-flags=--max-old-space-size=48 ",
                "--disable-features=Translate,msEdgeAccountConsistency,OptimizationHints,AutofillServerCommunication,InterestFeedContentSuggestions ",
                "--disable-background-networking ",
                "--disable-component-update ",
                "--disable-extensions ",
                "--disable-sync"
            ),
        );
    }

    floating_lyrics_rust_lib::run()
}
