//! The About and Help window: the Guide (help.rs), keyboard shortcuts,
//! the version, release notes and acknowledgements. Opened from More →
//! Help, the start screen, a ? beside a builder, view or window (at its
//! page of the Guide), or ⇧⌘/ (⌘?) at the page for what's showing.

use eframe::egui::{self, RichText};

use super::WriterApp;
use crate::version;

/// The pages of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HelpPage {
    Guide,
    About,
    Shortcuts,
    ReleaseNotes,
    Acknowledgements,
}

/// Who made it.
const AUTHOR: &str = "Brad Salomons";

/// The open-source work Writer is built on: name, what it does here, its
/// licence, and where it lives. (Keep in step with Cargo.toml.)
const LIBRARIES: &[(&str, &str, &str, &str)] = &[
    ("egui and eframe", "the whole interface", "MIT or Apache-2.0", "https://github.com/emilk/egui"),
    ("winit", "windows on every platform", "Apache-2.0", "https://github.com/rust-windowing/winit"),
    ("Harper", "grammar checks", "Apache-2.0", "https://github.com/automattic/harper"),
    ("fst", "Harper's dictionary", "Unlicense or MIT", "https://github.com/BurntSushi/fst"),
    ("spellbook", "spelling, from Hunspell dictionaries", "MPL-2.0", "https://github.com/helix-editor/spellbook"),
    ("pulldown-cmark", "reading Markdown", "MIT", "https://github.com/raphlinus/pulldown-cmark"),
    ("krilla", "compiling to PDF", "MIT or Apache-2.0", "https://github.com/LaurenzV/krilla"),
    ("rustybuzz", "shaping text for PDFs", "MIT", "https://github.com/harfbuzz/rustybuzz"),
    ("docx-rs", "compiling to Word", "MIT", "https://github.com/bokuweb/docx-rs"),
    ("hayro", "showing PDFs in research", "Apache-2.0 or MIT", "https://github.com/LaurenzV/hayro"),
    ("image", "showing pictures in research", "MIT or Apache-2.0", "https://github.com/image-rs/image"),
    ("fontique and read-fonts", "finding and reading your fonts", "Apache-2.0 or MIT", "https://github.com/linebender/parley"),
    ("syntect", "colouring code", "MIT", "https://github.com/trishume/syntect"),
    ("similar", "comparing snapshots", "Apache-2.0", "https://github.com/mitsuhiko/similar"),
    ("roxmltree", "importing from Scrivener", "MIT or Apache-2.0", "https://github.com/RazrFalcon/roxmltree"),
    ("encoding_rs and chardetng", "opening text in any encoding", "Apache-2.0 or MIT, and BSD-3-Clause", "https://github.com/hsivonen/encoding_rs"),
    ("zip", "backups", "MIT", "https://github.com/zip-rs/zip2"),
    ("ureq", "syncing with the web helper, and looking up verbs", "MIT or Apache-2.0", "https://github.com/algesten/ureq"),
    ("serde, serde_json and ron", "saving projects and settings", "MIT or Apache-2.0", "https://github.com/serde-rs/serde"),
    ("chrono", "dates", "MIT or Apache-2.0", "https://github.com/chronotope/chrono"),
    ("regex", "finding and replacing", "MIT or Apache-2.0", "https://github.com/rust-lang/regex"),
    ("rfd", "open and save dialogs", "MIT", "https://github.com/PolyMeilex/rfd"),
    ("arboard", "the clipboard", "MIT or Apache-2.0", "https://github.com/1Password/arboard"),
    ("opener", "opening links and files", "MIT or Apache-2.0", "https://github.com/Seeker14491/opener"),
    ("trash", "moving files to the Trash", "MIT", "https://github.com/ArturKovacs/trash"),
    ("keyring", "keeping the helper's key safe on Windows", "MIT or Apache-2.0", "https://github.com/hwchen/keyring-rs"),
    ("objc2", "talking to macOS", "MIT", "https://github.com/madsmtm/objc2"),
];

/// Fonts and word lists that come with it.
const MATERIALS: &[(&str, &str, &str, &str)] = &[
    ("Lucide", "Writer's icons", "ISC", "https://lucide.dev"),
    ("Ubuntu, Hack, Noto Emoji and Emoji Icon Font", "the interface's fonts, with egui", "Ubuntu Font Licence, MIT and OFL-1.1", "https://github.com/emilk/egui/tree/main/crates/epaint_default_fonts"),
    ("SCOWL and Hunspell dictionaries", "English word lists for spelling, by Kevin Atkinson and others", "SCOWL licence", "http://wordlist.sourceforge.net"),
    ("Open English WordNet", "the stronger verbs built in, from its verbs and their definitions", "CC-BY 4.0", "https://en-word.net"),
    ("Norvig's word counts", "choosing the common verbs, from the Google Web corpus", "MIT", "https://norvig.com/ngrams/"),
    ("Datamuse", "stronger verbs looked up online, if that's on", "free API", "https://www.datamuse.com/api/"),
];

/// Every keyboard shortcut, by where it applies.
const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    ("Project", &[
        ("Open Project", "\u{2318}O"),
        ("New Document", "\u{2318}N"),
        ("New Folder", "\u{2325}\u{2318}N"),
        ("Save Everything Now", "\u{2318}S"),
        ("Compile", "\u{21e7}\u{2318}E"),
        ("App Settings", "\u{2318},"),
        ("Project Settings", "\u{2325}\u{2318},"),
        ("Help", "\u{2318}?"),
        ("Quit (saving first)", "\u{2318}Q"),
    ]),
    ("Writing", &[
        ("Bold", "\u{2318}B"),
        ("Italic", "\u{2318}I"),
        ("Note (not compiled): <!-- … -->", "\u{21e7}\u{2318}A"),
        ("Em dash", "- -"),
        ("Split at Cursor", "\u{2318}K"),
        ("Discovery Note", "\u{2318}D"),
        ("Remove Blank Lines", "\u{21e7}\u{2318}L"),
        ("Scene Break (the project's own, if it has one)", "\u{21e7}\u{2318}\u{21a9}"),
        ("Take a Snapshot", "\u{2318}5"),
    ]),
    ("View", &[
        ("Focus Mode (Esc to leave)", "\u{2325}\u{2318}F"),
        ("Binder", "\u{2325}\u{2318}B"),
        ("Inspector", "\u{2325}\u{2318}I"),
        ("Highlight Repeated Words", "\u{2325}\u{2318}R"),
        ("Slothenings, Corkboard, Outline", "\u{2318}1, \u{2318}2, \u{2318}3"),
        ("Add Comment", "\u{2325}\u{2318}K"),
        ("Split View", "\u{2318}\\"),
        ("Open in Split View", "\u{2325}-click"),
        ("Canvas", "\u{2325}\u{2318}C"),
    ]),
    ("Find", &[
        ("Find", "\u{2318}F"),
        ("Find in Project", "\u{21e7}\u{2318}F"),
        ("Find Next", "\u{2318}G"),
        ("Find Previous", "\u{21e7}\u{2318}G"),
        ("Close Find", "Esc"),
    ]),
];

const TIPS: &[&str] = &[
    "Right-click in the text for Bold, Italic, Heading, Quote, Note, Scene Break, Change Case, Remove Blank Lines and Split at Cursor.",
    "Write notes to yourself <!-- like this -->: they're left out of word counts and the compiled book.",
    "A line with only # on it is a scene break. Prefer +++ or another mark? Choose it in Project Settings, and \u{21e7}\u{2318}\u{21a9} puts it in.",
    "Build a Plot\u{2026} (in More, or Notes' right-click menu) walks through a story structure, from Story Circle to Save the Cat!, a beat at a time: your answers become a document in Notes with a heading per beat, ready for Break Up when it's time to draft.",
    "The Tracker (\u{2318}4, beside Corkboard and Outline) is a grid of who's in which scene, and how long anyone's away. Pick Threads above it, after making a Threads folder, to see where each of the story's questions opens and closes.",
    "A story in one document? \u{2318}4 on it shows its Story Map: each character and thread along the story from start to end. Tag a thread [[The debt|opens]] where it's raised, [[The debt]] where it moves along and [[The debt|closes]] where it's answered, and the map says what's left open or goes quiet. Right-click \u{2192} Thread puts the tags in for you, the threads open where you are first. Select words and right-click for Track This\u{2026} to follow them too.",
    "Plan in the Tracker: right-click a square to note what a character or thread does in that scene, and turn on Notes to read the grid as a plot outline. Right-click the marks over the columns to add scenes you haven't written yet, and a name to choose what its row warns about.",
    "Style\u{2026} (in More, or \u{2325}\u{2318}Y to mark them) looks for clich\u{e9}s, wordy phrases, hedges, long sentences and slips out of your tense, on this computer, with no AI. Hover a marked word to see why.",
    "Turn on Adverbs in Style\u{2026} and right-click a marked adverb for a stronger verb, in your sentence's tense: \u{201c}walked wearily\u{201d} \u{2192} trudged, plodded. Keep your own in Stronger Verbs\u{2026}, under Adverbs in Style\u{2026}.",
    "Style marks grammar too (\u{2325}\u{2318}Y), checked on your computer by Harper: right-click a green mark for its fix, like \u{201c}should of\u{201d} \u{2192} \u{201c}should have\u{201d}.",
    "Writing a short story? Set the project's kind to Short Fiction and the status bar says whether it's flash, a short story or a novelette. Bookends, in More, puts its first and last paragraphs side by side.",
    "Build a Character\u{2026} (right-click Characters, or a character) asks about a character a question at a time, from a quick sketch to a full arc, and puts the answers in their profile. Build an Essay\u{2026} (More, or right-click in the Manuscript) walks an essay's shape, from Argument to Personal Essay, into a draft with its synopsis, target and tags.",
    "Select a word, right-click, Add to Glossary\u{2026}: the project's glossary is one document of # terms and their definitions, kept A to Z, and can go at the end of a compiled book.",
    "Keep PDFs and pictures in the project to look at as you write: Add File\u{2026} in the binder's right-click menu, or drop them on the window.",
    "Refer to a profile (a source, concept, theme or character) with [[its name]] where it comes up: typing [[ offers names (or makes a new one), hover to see it, \u{2318}-click to open it. Renaming a profile renames its references, and Compile can turn references to Sources into footnotes and a list of works cited. Like notes, references are left out of word counts and the compiled book, and each profile lists where it's referenced.",
    "Link to another document the same way, with [[its title]]: hover to see its synopsis, \u{2318}-click to open it beside. A document's inspector lists what it links to and what links to it, and renaming a document renames the links to it.",
    "Right-click in the binder for more: new profile folders, snapshots, Open in Split View, and on a folder, Set Status or Set Label for everything in it at once.",
    "Double-click a binder item to rename it.",
    "Posting somewhere? Copy, beside the word count in the inspector, puts the document's text on the clipboard with its formatting, ready to paste into WordPress, without notes or comments.",
    "Give documents keywords in the inspector, then filter a folder's corkboard or outline by one (the menu beside Outline) to see everything that has it, across chapters. A globe on a card means it has a web address: click it to open the post.",
    "Wrote several pieces in one document? Right-click it in the binder and choose Break Up\u{2026}: each part, from a heading or a scene break, becomes a document of its own. Combine into One Document\u{2026} (on a folder) and Combine with Next\u{2026} put them back together. For essays, tick Documents \u{2192} Their titles as headings in Compile.",
    "\u{2318}1 shows a folder (or the one the open document is in) as Slothenings: all its documents as one text to read and write through. \u{2318}2 is the corkboard, \u{2318}3 the outline.",
    "Comment on a passage: select it and press \u{2325}\u{2318}K. The comment goes in the margin beside it; Resolve takes it out of the text and keeps it under Resolved Comments in the inspector, to reopen. Short of room? Click the comments count in the status bar to put the cards away.",
    "\u{2325}\u{2318}R highlights repeated words: echoes close together are tinted, and the words on your watch list (App Settings \u{2192} Writing) underlined.",
    "For a burst of writing, click Sprint in the status bar and pick a time. The words you write in it are counted, and Statistics keeps the week's sprints.",
    "In Focus mode (\u{2325}\u{2318}F), the paragraph you're writing stays bright and the rest fade back. Turn that off in App Settings \u{2192} Writing.",
    "To replace, choose Replace\u{2026} in the find bar (\u{2318}F). With the whole project's matches showing (\u{21e7}\u{2318}F), Replace All changes every document, after asking, and snapshots each one first.",
    "Mobile Notes (in More\u{2026}) is a notepad for jotting on your phone: on the web it's first in each project, with a New Entry button that adds the date and time. On the Mac it opens beside what you're writing. Any document can be the notepad: tick Mobile notepad in its inspector. Notes added on both sides between syncs are all kept.",
    "The Canvas (\u{2325}\u{2318}C) puts every document on one surface, strung to the profiles it refers to, whatever the binder's order. Double-click it for a note of your own; drag from a card's pin to another card to tie a string between them (right-click the string to say what it means). Right-click a note to make it a document. When it gets crowded, set Depth to 1 to see each chapter as one card, its strings gathered together.",
    "Coming from Scrivener? Close the project and choose Import from Scrivener… on the start screen.",
    "Click the goal ring (\"Today\") in the status bar for writing statistics, goals, and a calendar of the year's writing. Reaching the day's goal is celebrated once a day.",
    "Right-click an underlined word for spelling suggestions, Learn Spelling or Ignore Spelling.",
];

impl WriterApp {
    pub(super) fn help_window(&mut self, ctx: &egui::Context) {
        let Some(mut page) = self.help else { return };
        let mut open = true;
        egui::Window::new("Sloth Writer")
            .id(egui::Id::unique("help"))
            .open(&mut open)
            .collapsible(false)
            .default_size([720.0, 560.0])
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut page, HelpPage::Guide, "Guide");
                    ui.selectable_value(&mut page, HelpPage::About, "About");
                    ui.selectable_value(&mut page, HelpPage::Shortcuts, "Keyboard Shortcuts");
                    ui.selectable_value(&mut page, HelpPage::ReleaseNotes, "Release Notes");
                    ui.selectable_value(&mut page, HelpPage::Acknowledgements, "Acknowledgements");
                });
                ui.separator();
                if page == HelpPage::Guide {
                    self.guide_page(ui);
                    return;
                }
                let icon = self.about_icon.get_or_insert_with(|| icon_texture(ctx)).clone();
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| match page {
                    HelpPage::Guide => {}
                    HelpPage::About => about_page(ui, &icon),
                    HelpPage::Shortcuts => shortcuts_page(ui),
                    HelpPage::ReleaseNotes => release_notes_page(ui),
                    HelpPage::Acknowledgements => acknowledgements_page(ui),
                });
            });
        self.help = open.then_some(page);
    }
}

/// Where a ? asks for a page of the Guide, until the app opens it.
const HELP_REQUEST: &str = "writer-help-request";

/// A small ? that opens `topic`'s page of the Guide.
pub(crate) fn help_button(ui: &mut egui::Ui, topic: &'static str) {
    let title = crate::help::topic(topic).map_or("Help", |t| t.title);
    if ui.small_button("?").on_hover_text(format!("Help: {title}")).clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(HELP_REQUEST), topic));
    }
}

impl WriterApp {
    /// Open the Guide at `topic`'s page.
    pub(crate) fn open_help(&mut self, topic: &str) {
        if crate::help::topic(topic).is_some() && self.help_topic != topic {
            let was = std::mem::replace(&mut self.help_topic, topic.to_owned());
            self.help_back.push(was);
        }
        self.help_search.clear();
        self.help = Some(HelpPage::Guide);
    }

    /// A ? clicked last frame: its page.
    pub(super) fn help_requests(&mut self, ctx: &egui::Context) {
        if let Some(topic) = ctx.data_mut(|d| d.remove_temp::<&'static str>(egui::Id::unique(HELP_REQUEST))) {
            self.open_help(topic);
        }
    }

    /// The page for what's showing, for ⇧⌘/.
    pub(super) fn context_help(&self) -> &'static str {
        if let Some(walk) = self.walks.iter().find(|w| w.open) {
            return walk.builder.help_topic();
        }
        if self.slow_popup.is_some() {
            return "slow-pages";
        }
        if self.moss_popup.is_some() {
            return "moss";
        }
        if self.story_kit.is_some() {
            return "short-stories";
        }
        if self.gathering.is_some() || self.lore_picker.is_some() || self.lore_resolving.is_some() {
            return "lore";
        }
        if self.sync_held.is_some() {
            return "syncing";
        }
        if self.generators.is_some() {
            return "generators";
        }
        if self.discovery.is_some() || self.show_discoveries {
            return "discovery-notes";
        }
        if self.project.is_none() {
            return "getting-started";
        }
        if self.prompter.is_some() {
            return "teleprompter";
        }
        if self.story_map.is_some() {
            return "story-map";
        }
        if self.canvas_open {
            return "canvas";
        }
        if self.showing_reckoning() {
            return "reckoner";
        }
        if self.compile_open {
            return "compile";
        }
        // A folder selected: the view it's shown in.
        if let Some(id) = self.selected.as_deref()
            && self.project.as_ref().and_then(|p| p.node(id)).is_some_and(|n| n.is_folder())
        {
            return match self.folder_views.get(id) {
                Some(super::views::FolderView::Tracker) => "tracker",
                _ => "views",
            };
        }
        "getting-started"
    }

    /// The Guide: its pages down the side (or what a search finds), and
    /// the page chosen.
    fn guide_page(&mut self, ui: &mut egui::Ui) {
        let mut go = None;
        let mut back = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                ui.add(egui::TextEdit::singleline(&mut self.help_search).hint_text("Search the Guide").desired_width(186.0));
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("guide-list").auto_shrink([false, false]).show(ui, |ui| {
                    if self.help_search.trim().is_empty() {
                        for group in crate::help::groups() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(group).small().weak());
                            for t in crate::help::TOPICS.iter().filter(|t| t.group == group) {
                                if ui.selectable_label(self.help_topic == t.id, t.title).clicked() {
                                    go = Some(t.id.to_owned());
                                }
                            }
                        }
                    } else {
                        let found = crate::help::search(&self.help_search);
                        if found.is_empty() {
                            ui.weak("Nothing about that yet.");
                        }
                        for (t, line) in found {
                            if ui.selectable_label(self.help_topic == t.id, t.title).clicked() {
                                go = Some(t.id.to_owned());
                            }
                            ui.add(egui::Label::new(RichText::new(line).small().weak()).wrap());
                            ui.add_space(4.0);
                        }
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                if !self.help_back.is_empty() && ui.small_button("\u{2190} Back").clicked() {
                    back = true;
                }
                let topic = crate::help::topic(&self.help_topic).unwrap_or(&crate::help::TOPICS[0]);
                egui::ScrollArea::vertical().id_salt(("guide-page", topic.id)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 14.0);
                    if let Some(link) = show_topic(ui, topic) {
                        go = Some(link);
                    }
                });
            });
        });
        if back && let Some(was) = self.help_back.pop() {
            self.help_topic = was;
        } else if let Some(to) = go {
            if to.starts_with("https://") {
                let _ = opener::open(&to);
            } else if to != self.help_topic {
                self.help_back.push(std::mem::replace(&mut self.help_topic, to));
            }
        }
    }
}

/// A page of the Guide. Returns a link clicked.
fn show_topic(ui: &mut egui::Ui, topic: &crate::help::Topic) -> Option<String> {
    use crate::help::{Block, Inline};
    let mut clicked = None;
    let size = 14.5;
    let line = |ui: &mut egui::Ui, inlines: &[Inline], clicked: &mut Option<String>| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for x in inlines {
                match x {
                    Inline::Text { text, bold, italic, code } => {
                        let text = sloth_core::keys::shown(text);
                        let mut t = if *code { RichText::new(text).monospace().size(size - 1.0) } else { RichText::new(text).size(size) };
                        if *bold {
                            t = t.strong();
                        }
                        if *italic {
                            t = t.italics();
                        }
                        ui.label(t);
                    }
                    Inline::Link { text, to } => {
                        let hint = crate::help::topic(to).map_or(to.clone(), |t| t.title.to_owned());
                        if ui.link(RichText::new(text).size(size).color(ui.visuals().hyperlink_color)).on_hover_text(hint).clicked() {
                            *clicked = Some(to.clone());
                        }
                    }
                }
            }
        });
    };
    for block in crate::help::parse(topic.text) {
        match block {
            Block::Heading(1, h) => {
                ui.label(RichText::new(h).size(22.0).strong());
                ui.add_space(6.0);
            }
            Block::Heading(_, h) => {
                ui.add_space(10.0);
                ui.label(RichText::new(h).size(16.5).strong());
                ui.add_space(2.0);
            }
            Block::Paragraph(i) => {
                line(ui, &i, &mut clicked);
                ui.add_space(6.0);
            }
            Block::Bullet(i) => {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new("\u{2022}").size(size));
                    ui.vertical(|ui| line(ui, &i, &mut clicked));
                });
                ui.add_space(2.0);
            }
            Block::Tip(i) => {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .stroke(egui::Stroke::new(1.0, ui.visuals().hyperlink_color.gamma_multiply(0.4)))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| line(ui, &i, &mut clicked));
                ui.add_space(6.0);
            }
            Block::Example(e) => {
                egui::Frame::new()
                    .fill(ui.visuals().extreme_bg_color)
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(sloth_core::keys::shown(&e)).monospace());
                    });
                ui.add_space(6.0);
            }
        }
    }
    clicked
}

/// The app icon, for the About page.
pub(super) fn icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../icons/icon-512.png")).expect("icon is a valid PNG");
    let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    ctx.load_texture("writer-icon", image, egui::TextureOptions::LINEAR)
}

fn about_page(ui: &mut egui::Ui, icon: &egui::TextureHandle) {
    ui.vertical_centered(|ui| {
        ui.add_space(12.0);
        ui.add(egui::Image::new(icon).fit_to_exact_size(egui::vec2(96.0, 96.0)));
        ui.add_space(6.0);
        ui.label(RichText::new("Sloth Writer").size(26.0).strong());
        ui.label(format!("Version {}", version::VERSION));
        ui.label(RichText::new(version::build_info()).weak().small());
        ui.add_space(10.0);
        ui.label("A writing app for long projects: novels, scripts and anything else with chapters.");
        ui.add_space(4.0);
        ui.weak("Your work is kept as plain Markdown files in an ordinary folder.");
        ui.add_space(14.0);
        ui.label(format!("Made by {AUTHOR}."));
        ui.weak("Built on open-source work: see Acknowledgements.");
    });
}

/// Who made it, and the open-source work it stands on, with each one's
/// licence and a link.
fn acknowledgements_page(ui: &mut egui::Ui) {
    // Clear of the scroll bar.
    ui.set_max_width(ui.available_width() - 14.0);
    ui.add_space(6.0);
    ui.label(RichText::new(format!("Sloth Writer is made by {AUTHOR}.")).strong());
    ui.add(egui::Label::new("It stands on the work of many people who share their code, fonts and word lists. Thank you.").wrap());
    ui.add_space(10.0);
    for (heading, list) in [("Libraries", LIBRARIES), ("Fonts and word lists", MATERIALS)] {
        ui.strong(heading);
        ui.add_space(2.0);
        for (name, what, licence, url) in list {
            ui.horizontal(|ui| {
                ui.hyperlink_to(*name, *url).on_hover_text(*url);
                ui.label(RichText::new(*what).small().weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(*licence).small());
                });
            });
        }
        ui.add_space(10.0);
    }
    ui.weak("Each is used under its licence; the full text comes with its source, at the link.");
}

fn shortcuts_page(ui: &mut egui::Ui) {
    egui::Grid::new("writer-shortcuts").num_columns(2).spacing([40.0, 4.0]).show(ui, |ui| {
        for (n, (group, items)) in SHORTCUTS.iter().enumerate() {
            if n > 0 {
                ui.label(""); // a gap between groups
                ui.end_row();
            }
            ui.strong(*group);
            ui.end_row();
            for (what, keys) in *items {
                ui.label(*what);
                ui.monospace(sloth_core::keys::shown(keys));
                ui.end_row();
            }
        }
    });
    ui.add_space(10.0);
    ui.strong("Tips");
    for tip in TIPS {
        ui.label(format!("\u{2022}  {}", sloth_core::keys::shown(tip)));
    }
}

/// CHANGELOG.md, rendered simply.
fn release_notes_page(ui: &mut egui::Ui) {
    for line in version::CHANGELOG.lines() {
        if line.starts_with("# ") {
            continue; // the document's title
        } else if let Some(heading) = line.strip_prefix("## ") {
            ui.add_space(8.0);
            ui.heading(heading);
        } else if let Some(item) = line.strip_prefix("- ") {
            ui.label(format!("\u{2022}  {}", item.replace('`', "")));
        } else if line.trim().is_empty() {
            continue;
        } else if line.starts_with("Sloth Writer uses") {
            ui.label(RichText::new(line).weak());
        } else {
            ui.add_space(4.0);
            ui.strong(line);
        }
    }
}
