# Changelog

Sloth uses semantic versioning (major.minor.patch).

## 1.5.0

- File → Open URL… (⇧⌘O): type or paste a web address and the text file there opens in a new untitled tab, named after it, ready to edit or save. RSS and Atom feeds come as readable text: the feed's title, then each post as a heading with its date, link and words (Markdown, so the preview shows it nicely). Untick "Turn RSS and Atom feeds into readable text" to get the feed as it is. Pictures and other files that aren't text are turned away.

## 1.4.0

- Seasonal themes: one for each month, in View → Theme → Seasonal and in Settings. January Frost, February Hearth, March Thaw, April Showers, May Blossom, June Meadow, July Seaside, August Dusk, September Orchard, October Harvest, November Rain and December Pine. Or This Month, which changes by itself as the months go by.

## 1.3.0

- Sloth runs on Windows and Linux as well as the Mac, with downloads for each: a Windows installer (which adds Sloth to Explorer's Open with menu for text files) or zip, and a Linux AppImage or .tar.gz. There the menus are in the window and shortcuts use Ctrl. Printing is Mac-only for now.

## 1.2.0

- Twenty more colour themes, 26 in all, in View → Theme and Settings, grouped into light and dark. New light ones: Paper, GitHub Light, One Light, Gruvbox Light, Catppuccin Latte, Rosé Pine Dawn, Everforest Light and High Contrast Light. New dark ones: Lamplight (warm and low-glare), GitHub Dark, One Dark, Nord, Dracula, Gruvbox Dark, Tokyo Night, Catppuccin Mocha, Rosé Pine, Everforest Dark, Monokai and High Contrast Dark.

## 1.1.0

- Untitled documents are kept when you quit: no "Save changes?" for them. They're back, still unsaved, in their place among the tabs at the next launch (while Settings → "Reopen the windows and tabs from last time" is on; with it off, Sloth asks as before).
- Recent files are in the Dock icon's menu too, the same list as File → Open Recent.
- The Markdown preview shows pictures (`![…](picture.png)`, relative to the document), and scrolls along with the editor. It lines up a section at a time (by heading), so tall pictures don't pull the two apart.
- Printing keeps the code's colours (the light theme's, for paper) and its line numbers, when they're on in the View menu. Wrapped lines stay clear of the numbers.
- Saving keeps the file's Finder tags, colour label and other extended attributes, its access list, and its creation date (they were lost when the new version was swapped in).

## 1.0.0

- Settings window (⌘, or Sloth → Settings…) with every option in one place: theme, font and size, what to show, indentation, and files.
- New setting: reopen the windows and tabs from last time (on by default).
- An app icon: a content sloth on a branch.
- Faster with large documents: the word count no longer recounts big files on every frame.
- The status bar says "1 line" rather than "1 lines".

## 0.8.0

- Print (⌘P) through the standard macOS print dialog, which also offers Save as PDF. Pages have the file name, date and page numbers.
- Multiple windows: File → New Window (⇧⌘N), Close Window (⇧⌘W), and Window → Move Tab to New Window. Each window has its own tabs and find bar.
- Quitting asks about unsaved changes in every window, and the windows and their tabs are reopened at the next launch.

## 0.7.0

- Syntax highlighting for code, Markdown and config files (about 75 languages, detected from the file name or a `#!` line). Colours follow the chosen theme. Turn it off in View → Syntax Highlighting. Plain text and files over 2 MB aren't highlighted.
- The status bar shows the language.
- Markdown preview (⌥⌘P, View → Markdown Preview): a rendered view beside Markdown documents. Images aren't shown yet.

## 0.6.0

- Regular-expression search: turn on ".*" in the find bar. Replacements can use $1, $2 or ${name} to insert parts of the match. An invalid pattern shows a short explanation.
- Find in All Tabs (⇧⌘F, or "All Tabs" in the find bar): a panel listing every match in every open tab, with line numbers. Click a result to jump to it.
- Recent searches: ↑ and ↓ in the find field step through them. They're remembered between launches.
- Faster searching: all searches use the regex engine, and results are reused until the text or the search changes.

## 0.5.0

- Auto-indent: a new line starts with the previous line's indentation (View → Indentation → Auto-Indent).
- Indent and Outdent selected lines (⌘] and ⌘[); Tab and Shift-Tab do the same for multi-line selections.
- Indent with tabs or spaces, and a tab width of 2, 4 or 8 (View → Indentation).
- The current line is highlighted (View → Highlight Current Line), and matching brackets are outlined.
- Word count in the status bar, or words and characters for the selection.
- View → Font: choose any installed fixed-width font, such as Menlo or SF Mono.
- Drag tabs to reorder them. Right-click a tab for Close Other Tabs and Close Tabs to the Right (also in the File menu).
- The status bar shortens long file paths instead of overlapping the details on the right.

## 0.4.0

- Files keep their text encoding when saved. Non-UTF-8 files (e.g. Windows Latin 1, Shift JIS) are detected on open instead of being damaged.
- File → Reopen with Encoding and File → Convert to Encoding, with 17 common encodings.
- Line endings (LF or CRLF) are kept when saving, and can be changed in File → Line Endings.
- The status bar shows the encoding and line endings, e.g. "UTF-8 · LF".
- If characters can't be stored in a file's encoding, Sloth offers to save as UTF-8. If a file wasn't read cleanly, Sloth asks before saving over it.
- Saves are atomic: a temporary file is written and then swapped into place, so a crash or full disk can't leave a half-written file. Permissions and symlinks are kept.
- Crash recovery: copies of unsaved documents are written every few seconds, and Sloth offers to restore them after a crash.

## 0.3.0

- Open files from Finder: double-click (once Sloth is the default app for a type), Open With, or drop them on the Dock icon.
- File → Open Recent, with Clear Menu.
- Tabs that were open when you quit are reopened next launch.
- Files changed by another program reload automatically; if you have unsaved edits, Sloth asks whether to reload or keep your version. Deleted files are flagged.
- Go to Line (⌘L), with optional column (e.g. 12:5).
- File → Revert to Saved.
- The text area is now named for VoiceOver.
- scripts/install.sh builds Sloth.app and installs it in Applications.

## 0.2.0

- Tabs: open several documents at once. ⌘W closes a tab; Window → Show Next/Previous Tab switches.
- Open… can select several files; dropping several files opens them all.
- Find and replace (⌘F, ⌥⌘F), with match case and whole-word options, Find Next/Previous (⌘G, ⇧⌘G) and Replace All.
- Save dialog offers Plain Text, Markdown or Any Format, and adds the extension automatically.
- About window with version and build information.
- Help menu with a keyboard shortcut reference and these release notes.

## 0.1.0

- Plain-text editing with line numbers, word wrap and zoom.
- New, Open, Save and Save As, with a prompt before losing unsaved changes.
- Native macOS menu bar.
- Colour themes, and settings remembered between launches.
