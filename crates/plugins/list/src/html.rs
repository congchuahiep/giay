//! The HTML the list kinds share: what an item of each kind carries.

use editor::HtmlElement;

/// The HTML attribute a task item writes its state in.
pub(super) const DATA_CHECKED: &str = "data-checked";

/// The task state `element` carries, or `None` when it is not a task element.
pub(super) fn data_checked(element: &HtmlElement) -> Option<bool> {
    element.attrs.get(DATA_CHECKED).map(|value| value == "true")
}

/// Whether `element` was written inside an ordered list.
pub(super) fn in_ordered_list(element: &HtmlElement) -> bool {
    element.attrs.get("ordered").is_some_and(|ordered| ordered == "true")
}
