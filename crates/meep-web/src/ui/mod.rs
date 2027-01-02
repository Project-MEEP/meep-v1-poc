//! What Meep's pages share (spec 010), and the page of the technical log. Shared so far: the texts of a template,
//! what a page with a form needs, and how a page asks the store. The templates are in `templates/`;
//! `templates/ui/layout.html` is the frame. Its header holds "Close Meep" only; the navigation and the styles are
//! still to come (T007, T008, T012).

pub(crate) mod form;
pub mod log;
pub(crate) mod store;
pub(crate) mod text;
