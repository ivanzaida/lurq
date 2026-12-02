// What a document takes from a Markdown theme of its own (a link's states, its ring and its tooltip) is still told
// by `MarkdownProps::theme`, which is deprecated for the rest of a document's look.
#[allow(deprecated)]
#[cfg(feature = "markdown")]
mod markdown;
mod support;
