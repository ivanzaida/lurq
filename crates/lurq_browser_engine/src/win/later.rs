use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Deferral;

/// WebView2 waits, and often the page's scripts with it, until this is dropped.
pub(crate) struct Later(pub(crate) ICoreWebView2Deferral);

impl Drop for Later {
  fn drop(&mut self) {
    let _ = unsafe { self.0.Complete() };
  }
}
