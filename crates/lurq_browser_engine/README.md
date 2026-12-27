# lurq_browser_engine

The browser under [lurq_browser](https://crates.io/crates/lurq_browser): pages of the engine the system has, drawn into
textures that another renderer draws from, with no window and no copy of a frame: WebView2 into Direct3D textures on
Windows, WebKit into `CVPixelBuffer`s on macOS.

It knows nothing of [lurq](https://github.com/ivanzaida/lurq). An app on lurq takes `lurq_browser`, which shows the
pages, draws what they open and has the tools for an agent. This crate is for a renderer of another kind: implement
`FrameSink`, start an `Engine`, open a `Page`.

- A page is asked and driven by its handle from any thread. What comes later is a `Pending`: a future of no runtime's,
  that can be waited for too, though not on the browser's own thread: on macOS that is the app's main one.
- What a page wants (a window, a file, a dialog, a permission) is a `Request` the app answers.
- Cookies and storage are the profile's (`Engine::data`), with no page open.

For Windows, and macOS 14.4 and later: elsewhere the crate is empty.
