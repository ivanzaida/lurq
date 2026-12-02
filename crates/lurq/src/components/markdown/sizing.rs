//! How a Markdown document takes its width: filling the width it is given (the default), or fitting its content
//! up to it ([`MarkdownProps::fit_content`](super::MarkdownProps::fit_content)).

use crate::node::dimension::Dimension;

pub(super) const FILL_WIDTH: Dimension = Dimension::Pct(100.0);
