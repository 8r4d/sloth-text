//! File → Open URL…: fetch a text file or a feed from the web, for a new
//! untitled tab. RSS and Atom feeds can be turned into readable text
//! (Markdown: a heading for the feed, one for each item, with its date,
//! link and text).

use std::time::Duration;

use crate::text_format;

/// Bigger than this and it isn't a text file anyone wants in a tab.
const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// What came back, ready for a tab.
#[derive(Debug)]
pub struct Fetched {
    pub text: String,
    /// For the tab and Save As, from the feed's title or the URL.
    pub name: String,
    /// It was a feed, turned into readable text.
    pub was_feed: bool,
}

/// What was typed, as a URL to fetch: `https://` is added when there's no
/// scheme, `feed://` means https, and only http and https are fetched.
pub fn normalize_url(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Type or paste a web address.".into());
    }
    if input.contains(char::is_whitespace) {
        return Err("A web address has no spaces.".into());
    }
    let lower = input.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("feed://") {
        return Ok(format!("https://{}", &input[input.len() - rest.len()..]));
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Ok(input.to_owned());
    }
    if let Some((scheme, _)) = input.split_once("://") {
        return Err(format!("Sloth can open http and https addresses, not {scheme}."));
    }
    Ok(format!("https://{input}"))
}

/// Fetch `url` (already normalized). Runs on a background thread.
pub fn fetch(url: &str, feeds_as_text: bool) -> Result<Fetched, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .user_agent(format!("Sloth/{}", crate::version::VERSION))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| format!("Couldn't reach it: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        let reason = status.canonical_reason().unwrap_or("");
        return Err(format!("The server answered {} {reason}.", status.as_u16()).replace(" .", "."));
    }
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| format!("Couldn't read it: {e}"))?;
    from_bytes(url, &content_type, &bytes, feeds_as_text)
}

/// Turn what was fetched into text for a tab (the part `fetch` can test
/// without the network).
pub fn from_bytes(url: &str, content_type: &str, bytes: &[u8], feeds_as_text: bool) -> Result<Fetched, String> {
    if !looks_like_text(content_type, bytes) {
        let what = content_type.split(';').next().unwrap_or("").trim();
        return Err(if what.is_empty() {
            "That isn't a text file.".into()
        } else {
            format!("That isn't a text file (it's {what}).")
        });
    }
    let forced = charset(content_type).and_then(|c| encoding_rs::Encoding::for_label(c.as_bytes()));
    let text = text_format::decode(bytes, forced).text;
    if feeds_as_text && let Some(feed) = parse_feed(&text) {
        let name = format!("{}.md", file_stem(&feed.title).unwrap_or_else(|| name_from_url(url, "feed")));
        return Ok(Fetched { text: feed.to_markdown(), name, was_feed: true });
    }
    let name = url_file_name(url).unwrap_or_else(|| format!("{}.txt", name_from_url(url, "download")));
    Ok(Fetched { text, name, was_feed: false })
}

fn looks_like_text(content_type: &str, bytes: &[u8]) -> bool {
    let mime = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let binary_type = ["image/", "audio/", "video/", "font/"].iter().any(|p| mime.starts_with(p))
        || ["application/pdf", "application/zip", "application/gzip", "application/octet-stream"]
            .contains(&mime.as_str());
    // Servers often call text "octet-stream"; trust the bytes then, but not
    // for the types that are never text.
    if binary_type && mime != "application/octet-stream" {
        return false;
    }
    let head = &bytes[..bytes.len().min(8192)];
    // UTF-16 has zero bytes but starts with a BOM.
    let utf16 = head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]);
    utf16 || !head.contains(&0)
}

/// `text/plain; charset=ISO-8859-1` → `ISO-8859-1`.
fn charset(content_type: &str) -> Option<&str> {
    content_type.split(';').skip(1).find_map(|p| {
        let (key, value) = p.split_once('=')?;
        key.trim().eq_ignore_ascii_case("charset").then(|| value.trim().trim_matches('"'))
    })
}

/// The last part of the URL's path, if it looks like a file name.
fn url_file_name(url: &str) -> Option<String> {
    let path = url.split("://").nth(1)?.split(['?', '#']).next()?;
    let (_, path) = path.split_once('/')?;
    let last = path.rsplit('/').next()?;
    let last = percent_decode(last);
    (last.contains('.') && !last.starts_with('.')).then(|| last.replace(['/', '\\', ':'], "-"))
}

/// The site's name, for a file name: `www.example.com` → `example.com`.
fn name_from_url(url: &str, fallback: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|rest| rest.split(['/', '?', '#', ':']).next())
        .map(|host| host.trim_start_matches("www.").to_owned())
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

/// A title as a file name: no characters file systems mind, not too long.
fn file_stem(title: &str) -> Option<String> {
    let cleaned: String = title
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned: String = cleaned.chars().take(60).collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    (!cleaned.is_empty()).then(|| cleaned.to_owned())
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = s.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ----- feeds -------------------------------------------------------------------

#[derive(Debug, Default, PartialEq)]
struct Feed {
    title: String,
    description: String,
    link: String,
    items: Vec<Item>,
}

#[derive(Debug, Default, PartialEq)]
struct Item {
    title: String,
    date: String,
    link: String,
    text: String,
}

/// An RSS (0.9x, 1.0 or 2.0) or Atom feed, or `None` if the text isn't one.
fn parse_feed(text: &str) -> Option<Feed> {
    let start = text.trim_start();
    if !start.starts_with('<') {
        return None;
    }
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(start, options).ok()?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "rss" => {
            let channel = child(root, "channel")?;
            Some(rss_feed(channel, channel))
        }
        // RSS 1.0: the items sit beside the channel, not in it.
        "RDF" => Some(rss_feed(child(root, "channel")?, root)),
        "feed" => Some(atom_feed(root)),
        _ => None,
    }
}

fn rss_feed(channel: roxmltree::Node, items_in: roxmltree::Node) -> Feed {
    Feed {
        title: child_text(channel, "title"),
        description: html_to_text(&child_text(channel, "description")),
        link: child_text(channel, "link"),
        items: children(items_in, "item")
            .map(|item| Item {
                title: html_to_text(&child_text(item, "title")),
                date: first_of(item, &["pubDate", "date", "published", "updated"]),
                link: first_of(item, &["link", "guid"]),
                // The whole post where there is one (content:encoded).
                text: html_to_text(&first_of(item, &["encoded", "description"])),
            })
            .collect(),
    }
}

fn atom_feed(feed: roxmltree::Node) -> Feed {
    Feed {
        title: html_to_text(&child_text(feed, "title")),
        description: html_to_text(&child_text(feed, "subtitle")),
        link: atom_link(feed),
        items: children(feed, "entry")
            .map(|entry| Item {
                title: html_to_text(&child_text(entry, "title")),
                date: first_of(entry, &["published", "updated"]),
                link: atom_link(entry),
                text: html_to_text(&first_of(entry, &["content", "summary"])),
            })
            .collect(),
    }
}

/// `<link rel="alternate" href="…"/>`, or one with no `rel`.
fn atom_link(node: roxmltree::Node) -> String {
    children(node, "link")
        .find(|l| l.attribute("rel").is_none_or(|r| r == "alternate"))
        .and_then(|l| l.attribute("href"))
        .unwrap_or("")
        .to_owned()
}

fn children<'a, 'i>(node: roxmltree::Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = roxmltree::Node<'a, 'i>> {
    node.children().filter(move |n| n.is_element() && n.tag_name().name() == name)
}

fn child<'a, 'i>(node: roxmltree::Node<'a, 'i>, name: &'static str) -> Option<roxmltree::Node<'a, 'i>> {
    children(node, name).next()
}

/// All the text inside the first child called `name` (Atom's XHTML
/// content has elements in it), trimmed.
fn child_text(node: roxmltree::Node, name: &'static str) -> String {
    child(node, name)
        .map(|c| c.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect::<String>())
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn first_of(node: roxmltree::Node, names: &[&'static str]) -> String {
    names.iter().map(|n| child_text(node, n)).find(|t| !t.is_empty()).unwrap_or_default()
}

impl Feed {
    fn to_markdown(&self) -> String {
        let mut out = String::new();
        let title = if self.title.is_empty() { "Feed" } else { &self.title };
        out.push_str(&format!("# {title}\n"));
        for line in [&self.description, &self.link] {
            if !line.is_empty() {
                out.push_str(&format!("\n{line}\n"));
            }
        }
        for item in &self.items {
            let title = if item.title.is_empty() { "(untitled)" } else { &item.title };
            out.push_str(&format!("\n## {title}\n"));
            let about: Vec<&str> = [&item.date, &item.link].into_iter().filter(|s| !s.is_empty()).map(String::as_str).collect();
            if !about.is_empty() {
                out.push_str(&format!("\n{}\n", about.join("  \n")));
            }
            if !item.text.is_empty() {
                out.push_str(&format!("\n{}\n", item.text));
            }
        }
        out
    }
}

/// HTML (as feeds carry it) as plain text: paragraphs and line breaks kept,
/// list items as `- `, tags dropped, entities decoded.
fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else {
            out.push_str(&rest[lt..]);
            rest = "";
            break;
        };
        let tag = &rest[lt + 1..lt + gt];
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        let closing = tag.starts_with('/');
        match name.as_str() {
            "br" => out.push('\n'),
            "li" if !closing => out.push_str("\n- "),
            "p" | "div" | "ul" | "ol" | "blockquote" | "pre" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "tr" | "table" => {
                out.push_str("\n\n")
            }
            _ => {}
        }
        // Scripts and styles: drop what's inside too.
        if !closing && (name == "script" || name == "style") {
            let end = format!("</{name}");
            let after = &rest[lt + gt + 1..];
            rest = match after.to_ascii_lowercase().find(&end) {
                Some(i) => after[i..].find('>').map_or("", |j| &after[i + j + 1..]),
                None => "",
            };
            continue;
        }
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(rest);
    let text = decode_entities(&out);
    // Tidy the spacing: words separated by single spaces, at most one blank
    // line between paragraphs.
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = if line == "-" { String::new() } else { line };
        if line.is_empty() && lines.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let decoded = after.find(';').filter(|&semi| semi <= 10).and_then(|semi| {
            let entity = &after[..semi];
            let c = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "hellip" => Some('…'),
                "mdash" => Some('—'),
                "ndash" => Some('–'),
                "lsquo" => Some('‘'),
                "rsquo" => Some('’'),
                "ldquo" => Some('“'),
                "rdquo" => Some('”'),
                "copy" => Some('©'),
                _ => entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((c, semi))
        });
        match decoded {
            Some((c, semi)) => {
                out.push(c);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_get_a_scheme_and_only_the_web_ones_are_fetched() {
        assert_eq!(normalize_url("  example.com/notes.txt ").unwrap(), "https://example.com/notes.txt");
        assert_eq!(normalize_url("http://example.com").unwrap(), "http://example.com");
        assert_eq!(normalize_url("feed://example.com/rss").unwrap(), "https://example.com/rss");
        assert!(normalize_url("").is_err());
        assert!(normalize_url("ftp://example.com/a.txt").is_err());
        assert!(normalize_url("two words").is_err());
    }

    #[test]
    fn a_text_file_comes_as_it_is_named_after_the_url() {
        let got = from_bytes("https://example.com/docs/read%20me.txt?x=1", "text/plain", b"Hello\r\nthere", true).unwrap();
        assert_eq!(got.text, "Hello\nthere");
        assert_eq!(got.name, "read me.txt");
        assert!(!got.was_feed);
        let got = from_bytes("https://www.example.com/", "text/html", b"<p>hi</p>", true).unwrap();
        assert_eq!(got.name, "example.com.txt");
        assert_eq!(got.text, "<p>hi</p>", "web pages come as their HTML");
    }

    #[test]
    fn the_charset_header_is_used() {
        let got = from_bytes("https://e.com/a.txt", "text/plain; charset=\"ISO-8859-1\"", b"caf\xe9", true).unwrap();
        assert_eq!(got.text, "café");
    }

    #[test]
    fn pictures_and_binaries_are_refused() {
        assert!(from_bytes("https://e.com/a.png", "image/png", b"\x89PNG", true).is_err());
        assert!(from_bytes("https://e.com/a", "application/octet-stream", b"ab\0cd", true).is_err());
        assert!(from_bytes("https://e.com/a", "application/octet-stream", b"plain words", true).is_ok());
    }

    const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/">
<channel>
  <title>Slow News</title>
  <link>https://example.com/</link>
  <description>Things, &lt;b&gt;slowly&lt;/b&gt;.</description>
  <item>
    <title>First &amp; best</title>
    <link>https://example.com/1</link>
    <pubDate>Mon, 28 Dec 2026 09:00:00 GMT</pubDate>
    <description>Short.</description>
    <content:encoded><![CDATA[<p>One paragraph.</p><p>Two &mdash; <a href="x">linked</a>.</p><ul><li>a</li><li>b</li></ul>]]></content:encoded>
  </item>
  <item><title>Second</title><description>Just this.</description></item>
</channel>
</rss>"#;

    #[test]
    fn an_rss_feed_becomes_readable_text() {
        let got = from_bytes("https://example.com/rss", "application/rss+xml", RSS.as_bytes(), true).unwrap();
        assert!(got.was_feed);
        assert_eq!(got.name, "Slow News.md");
        assert_eq!(
            got.text,
            "# Slow News\n\nThings, slowly.\n\nhttps://example.com/\n\
             \n## First & best\n\nMon, 28 Dec 2026 09:00:00 GMT  \nhttps://example.com/1\n\
             \nOne paragraph.\n\nTwo — linked.\n\n- a\n- b\n\
             \n## Second\n\nJust this.\n"
        );
    }

    #[test]
    fn feeds_can_come_as_they_are() {
        let got = from_bytes("https://example.com/rss", "application/rss+xml", RSS.as_bytes(), false).unwrap();
        assert!(!got.was_feed);
        assert_eq!(got.text, RSS);
        assert_eq!(got.name, "example.com.txt");
    }

    #[test]
    fn an_atom_feed_becomes_readable_text() {
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom">
          <title>Atom Things</title>
          <link rel="self" href="https://e.com/atom.xml"/>
          <link href="https://e.com/"/>
          <entry>
            <title type="html">A &lt;i&gt;post&lt;/i&gt;</title>
            <link rel="alternate" href="https://e.com/post"/>
            <updated>2026-12-29T10:00:00Z</updated>
            <content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><p>Hi there.</p></div></content>
          </entry>
        </feed>"#;
        let feed = parse_feed(atom).unwrap();
        assert_eq!(feed.link, "https://e.com/");
        assert_eq!(feed.items[0].title, "A post");
        assert_eq!(feed.items[0].link, "https://e.com/post");
        assert_eq!(feed.items[0].date, "2026-12-29T10:00:00Z");
        assert_eq!(feed.items[0].text, "Hi there.");
    }

    #[test]
    fn an_rss_1_feed_has_its_items_beside_the_channel() {
        let rdf = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/">
          <channel><title>Old Style</title></channel>
          <item><title>One</title><dc:date>2026-01-01</dc:date></item>
        </rdf:RDF>"#;
        let feed = parse_feed(rdf).unwrap();
        assert_eq!(feed.title, "Old Style");
        assert_eq!(feed.items[0].date, "2026-01-01");
    }

    #[test]
    fn other_xml_is_not_a_feed() {
        assert!(parse_feed("<html><body>hi</body></html>").is_none());
        assert!(parse_feed("plain text").is_none());
    }

    #[test]
    fn html_is_tidied_into_text() {
        assert_eq!(html_to_text("a<br>b<script>x<y</script> c &#233;&#x2019; &bogus; AT&T"), "a\nb c é’ &bogus; AT&T");
    }
}

/// Fetches a real feed: `cargo test -p sloth -- --ignored live`.
#[cfg(test)]
#[test]
#[ignore = "needs the network"]
fn live_feed_and_text_file() {
    let feed = fetch("https://blog.rust-lang.org/feed.xml", true).unwrap();
    assert!(feed.was_feed, "{}", &feed.text[..200.min(feed.text.len())]);
    println!("{}\n{}", feed.name, &feed.text[..600.min(feed.text.len())]);
    let text = fetch("https://www.rfc-editor.org/rfc/rfc2119.txt", true).unwrap();
    assert_eq!(text.name, "rfc2119.txt");
    assert!(text.text.contains("MUST"));
}
