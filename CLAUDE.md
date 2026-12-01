# Working on Sloth

## Every new Writer feature is documented in the Guide

Sloth Writer has built-in help, the **Guide** (Help window → Guide; a `?`
beside builders, views and windows; ⇧⌘/ for the page about what's showing).
Any feature added or changed must be documented there in the same change:

- Its pages are Markdown in `writer/help/*.md`, listed in `TOPICS` in
  `writer/src/help.rs` (that file describes the small Markdown it reads).
  Add a page for a new area, or a section to the page it belongs on, and link
  related pages with `[text](page-id)`.
- A new window, view or builder gets a `?` with
  `about_ui::help_button(ui, "page-id")`, and an arm in
  `WriterApp::context_help` so ⇧⌘/ finds it.
- A new builder guide gets a worked example for every step in
  `writer/src/examples.rs`, from the sample story (or sample essay). The tests
  there fail until it has one.
- Write it in Writer's voice: plain, short, what you can do and where to find
  it. Shortcuts with the Mac's symbols (⌘ ⌥ ⇧); they're shown the PC's way
  on Windows and Linux.

`cargo test help` checks every page is listed once and every link goes
somewhere.
