//! Whom WebKit tells of a page. It holds only the page's number: what it is told of one that is gone comes to nothing,
//! and what is asked for one is refused.

use std::{
  cell::{Cell, RefCell},
  ffi::c_void,
  rc::Rc,
};

use block2::DynBlock;
use objc2::{
  DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
  rc::Retained,
  runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{
  NSArray, NSData, NSDictionary, NSError, NSKeyValueChangeKey, NSString, NSURL, NSURLAuthenticationChallenge,
  NSURLCredential, NSURLResponse, NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{
  WKDownload, WKDownloadDelegate, WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction,
  WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy,
  WKOpenPanelParameters, WKPermissionDecision, WKScriptMessage, WKScriptMessageHandler, WKSecurityOrigin, WKUIDelegate,
  WKUserContentController, WKWebView, WKWebViewConfiguration, WKWebpagePreferences, WKWindowFeatures,
};

use super::{
  Host,
  asks::{self, Goes},
  hosted::Hosted,
  trust, wants,
};
use crate::{Dialog, PageEvent};

type Preferred = DynBlock<dyn Fn(WKNavigationActionPolicy, std::ptr::NonNull<WKWebpagePreferences>)>;
type Trusts = DynBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>;

#[derive(Default)]
pub(super) struct Hears {
  /// 0 for a view that is no page's yet.
  page: Cell<u64>,
  /// Where a view that is no page's yet is to go, once it is one's.
  waits: RefCell<Vec<Goes>>,
}

define_class!(
  // SAFETY: an object of its own.
  #[unsafe(super(NSObject))]
  #[thread_kind = MainThreadOnly]
  #[ivars = Hears]
  pub(super) struct Ears;

  unsafe impl NSObjectProtocol for Ears {}

  impl Ears {
    #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
    fn changed(
      &self,
      key: Option<&NSString>,
      _of: Option<&AnyObject>,
      _change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
      _context: *mut c_void,
    ) {
      if let (Some(page), Some(key)) = (Host::page(self.ivars().page.get()), key) {
        page.changed(&key.to_string());
      }
    }
  }

  unsafe impl WKScriptMessageHandler for Ears {
    #[unsafe(method(userContentController:didReceiveScriptMessage:))]
    fn said(&self, _of: &WKUserContentController, message: &WKScriptMessage) {
      // SAFETY: WebKit gives a whole message.
      let (body, frame, view) = unsafe { (message.body(), message.frameInfo(), message.webView()) };
      if let (Some(page), Ok(text)) = (view.and_then(|view| self.page(&view)), body.downcast::<NSString>()) {
        page.hear(&frame, &text.to_string());
      }
    }
  }

  unsafe impl WKNavigationDelegate for Ears {
    #[unsafe(method(webView:decidePolicyForNavigationAction:preferences:decisionHandler:))]
    fn goes(
      &self,
      view: &WKWebView,
      action: &WKNavigationAction,
      preferences: &WKWebpagePreferences,
      decide: &Preferred,
    ) {
      let goes = Goes::new(action, preferences, decide.copy());
      match self.page(view) {
        Some(page) => asks::goes(&page, goes),
        None if self.ivars().page.get() == 0 => self.ivars().waits.borrow_mut().push(goes),
        None => goes.decide(WKNavigationActionPolicy::Cancel),
      }
    }

    #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
    fn came(
      &self,
      view: &WKWebView,
      response: &WKNavigationResponse,
      decide: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
    ) {
      if let Some(page) = self.page(view) {
        page.responded(response);
      }
      decide.call((asks::shows(response),));
    }

    #[unsafe(method(webView:didStartProvisionalNavigation:))]
    fn started(&self, view: &WKWebView, _of: Option<&WKNavigation>) {
      self.with(view, |page| page.started());
    }

    #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
    fn never_came(&self, view: &WKWebView, of: Option<&WKNavigation>, why: &NSError) {
      self.with(view, |page| page.failed(why, true, of));
    }

    #[unsafe(method(webView:didCommitNavigation:))]
    fn arrived(&self, view: &WKWebView, of: Option<&WKNavigation>) {
      self.with(view, |page| page.arrive(of));
    }

    #[unsafe(method(webView:didFinishNavigation:))]
    fn finished(&self, view: &WKWebView, _of: Option<&WKNavigation>) {
      self.with(view, |page| page.loaded());
    }

    #[unsafe(method(webView:didFailNavigation:withError:))]
    fn broke(&self, view: &WKWebView, of: Option<&WKNavigation>, why: &NSError) {
      self.with(view, |page| page.failed(why, false, of));
    }

    #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
    fn challenged(&self, view: &WKWebView, by: &NSURLAuthenticationChallenge, answer: &Trusts) {
      match self.page(view) {
        Some(page) => trust::challenged(&page, by, answer.copy()),
        None => answer.call((NSURLSessionAuthChallengeDisposition::PerformDefaultHandling, std::ptr::null_mut())),
      }
    }

    #[unsafe(method(webViewWebContentProcessDidTerminate:))]
    fn fell(&self, view: &WKWebView) {
      self.with(view, |page| page.fall());
    }

    #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
    fn is_file(&self, _view: &WKWebView, _by: &WKNavigationAction, file: &WKDownload) {
      self.takes(file);
    }

    #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
    fn became_file(&self, _view: &WKWebView, _by: &WKNavigationResponse, file: &WKDownload) {
      self.takes(file);
    }
  }

  unsafe impl WKDownloadDelegate for Ears {
    #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
    fn saves(
      &self,
      file: &WKDownload,
      response: &NSURLResponse,
      name: &NSString,
      decide: &DynBlock<dyn Fn(*mut NSURL)>,
    ) {
      match Host::page(self.ivars().page.get()) {
        Some(page) => wants::download(&page, file, response, &name.to_string(), decide.copy()),
        None => decide.call((std::ptr::null_mut(),)),
      }
    }

    #[unsafe(method(download:didFailWithError:resumeData:))]
    fn not_saved(&self, _file: &WKDownload, _why: &NSError, _rest: Option<&NSData>) {}
  }

  unsafe impl WKUIDelegate for Ears {
    #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
    fn opens(
      &self,
      view: &WKWebView,
      set: &WKWebViewConfiguration,
      action: &WKNavigationAction,
      features: &WKWindowFeatures,
    ) -> Option<Retained<WKWebView>> {
      self.page(view).and_then(|page| asks::window(&page, set, action, features))
    }

    #[unsafe(method(webViewDidClose:))]
    fn closes(&self, view: &WKWebView) {
      self.with(view, |page| page.plan.say(PageEvent::CloseWanted));
    }

    #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
    fn alerts(&self, view: &WKWebView, said: &NSString, by: &WKFrameInfo, over: &DynBlock<dyn Fn()>) {
      let over = over.copy();
      match self.page(view) {
        Some(page) if said.to_string() == page.plan.of.secret => page.sleeps(over),
        page => wants::dialog(page, Dialog::Alert, said, None, by, move |_| over.call(())),
      }
    }

    #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
    fn confirms(&self, view: &WKWebView, said: &NSString, by: &WKFrameInfo, over: &DynBlock<dyn Fn(Bool)>) {
      let over = over.copy();
      let answered = move |said: Option<String>| over.call((said.is_some().into(),));
      wants::dialog(self.page(view), Dialog::Confirm, said, None, by, answered);
    }

    #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
    fn prompts(
      &self,
      view: &WKWebView,
      said: &NSString,
      suggested: Option<&NSString>,
      by: &WKFrameInfo,
      over: &DynBlock<dyn Fn(*mut NSString)>,
    ) {
      let over = over.copy();
      let answered = move |said: Option<String>| {
        let said = said.map(|said| NSString::from_str(&said));
        over.call((said.as_deref().map_or(std::ptr::null_mut(), |said| std::ptr::from_ref(said).cast_mut()),));
      };
      wants::dialog(self.page(view), Dialog::Prompt, said, suggested, by, answered);
    }

    #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
    fn captures(
      &self,
      view: &WKWebView,
      of: &WKSecurityOrigin,
      _by: &WKFrameInfo,
      what: WKMediaCaptureType,
      decide: &DynBlock<dyn Fn(WKPermissionDecision)>,
    ) {
      wants::captures(self.page(view), of, what, decide.copy());
    }

    #[unsafe(method(webView:requestDeviceOrientationAndMotionPermissionForOrigin:initiatedByFrame:decisionHandler:))]
    fn senses(
      &self,
      view: &WKWebView,
      of: &WKSecurityOrigin,
      _by: &WKFrameInfo,
      decide: &DynBlock<dyn Fn(WKPermissionDecision)>,
    ) {
      wants::senses(self.page(view), of, decide.copy());
    }

    #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
    fn files(
      &self,
      view: &WKWebView,
      how: &WKOpenPanelParameters,
      by: &WKFrameInfo,
      chosen: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
    ) {
      wants::files(self.page(view), how, by, chosen.copy());
    }
  }
);

impl Ears {
  pub(super) fn new(mtm: MainThreadMarker, page: u64) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(Hears {
      page: Cell::new(page),
      waits: RefCell::default(),
    });
    // SAFETY: the initializer of `NSObject`.
    unsafe { msg_send![super(this), init] }
  }

  pub(super) fn is_of(&self, page: u64) {
    self.ivars().page.set(page);
  }

  /// Where the view was to go before it was a page's.
  pub(super) fn waited(&self) -> Vec<Goes> {
    self.ivars().waits.take()
  }

  /// The page, where the view is still its own: one made anew has another.
  fn page(&self, view: &WKWebView) -> Option<Rc<Hosted>> {
    let page = Host::page(self.ivars().page.get())?;
    let own: &WKWebView = &page.view;
    std::ptr::eq(own, view).then_some(page)
  }

  fn with(&self, view: &WKWebView, does: impl FnOnce(&Rc<Hosted>)) {
    if let Some(page) = self.page(view) {
      does(&page);
    }
  }

  pub(super) fn takes(&self, file: &WKDownload) {
    // SAFETY: a download holds its delegate weakly.
    unsafe { file.setDelegate(Some(ProtocolObject::from_ref(self))) };
  }
}
