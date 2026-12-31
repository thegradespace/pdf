//! Places [`crate::apply`] leaves as they are that may still hold the removed text (#2448
//! review): bookmark titles, attachments, the comments that remain, and XMP on objects other than
//! the catalog and the pages. Removing them is Remove hidden information's job (its bookmarks,
//! attachments, comments and metadata categories); applying redactions only counts them, so the
//! user can be told. Nothing here changes the document.
//!
//! The text is matched as the metadata check matches it ([`crate::metadata::Search`]), with a
//! work limit of its own. Every walk is bounded: outline items and name-tree nodes are each read
//! once (a seen-set for indirect ones) up to a cap, and the XMP walk is Remove hidden
//! information's own. What the attached files say is read too, plain text and PDFs, within the
//! bounds of the proof ([`crate::verify::attached`]).

use std::collections::HashSet;

use pdfcraft_cos::{Dict, Document, ObjRef, Object};

use crate::metadata::Search;
use crate::verify::attached::{Attached, Reader};
use crate::verify::limits::MAX_NESTING;

/// Places that may still hold the removed text after [`crate::apply`], which it doesn't change.
/// Remove hidden information removes them. Each count is of places, not of occurrences.
///
/// When the removed text couldn't be searched for (`unsearched`: the text of a removed glyph
/// isn't known, a form was removed unread, or there was too much removed text to collect or
/// search for, as for the metadata check), every place holding any text is counted, since any
/// of them may hold it. A count may also include places that couldn't be read or that lie past
/// a walk's cap (one for each walk cut short), which count as holding it, and, once the search's
/// work limit runs out, every place not yet checked that holds any text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Elsewhere {
    /// Bookmarks (outline items) whose title holds it.
    pub bookmarks: usize,
    /// Embedded files whose name in the document's list of attachments (`/EmbeddedFiles`),
    /// file name (`/F`, `/UF`), description (`/Desc`) or content holds it, and file attachment
    /// annotations whose file's does. The content of plain text files and PDFs is searched.
    pub attachments: usize,
    /// Attachments not counted above whose content couldn't be searched (a picture, an archive,
    /// an Office file, a locked or damaged PDF): they may hold it.
    pub unread_attachments: usize,
    /// Annotations left on the pages (not form field widgets or pop-ups) whose text
    /// (`/Contents`, rich text `/RC`, subject `/Subj`) or author (`/T`) holds it.
    pub comments: usize,
    /// XMP streams on objects other than the catalog and the pages (images, fonts, form
    /// XObjects, annotations…) whose text holds it, or that can't be read.
    pub xmp: usize,
    /// The removed text couldn't be searched for, so the counts are of every place that holds
    /// any text.
    pub unsearched: bool,
}

impl Elsewhere {
    /// All the places counted.
    pub fn total(&self) -> usize {
        [self.attachments, self.unread_attachments, self.comments, self.xmp].into_iter().fold(self.bookmarks, usize::saturating_add)
    }
}

/// The most outline items read.
const MAX_OUTLINE_ITEMS: usize = 100_000;
/// The most name-tree nodes read, and how deep the tree is followed.
const MAX_NAME_TREE_NODES: usize = 100_000;
const MAX_NAME_TREE_DEPTH: usize = 32;

/// Count the places that hold the `removed` text (see [`Elsewhere`]). `complete` is false when
/// the collection of removed text was cut short.
pub(crate) fn find(doc: &Document, removed: &[String], complete: bool) -> Elsewhere {
    let search = Search::of(removed, complete);
    if search.is_nothing() {
        return Elsewhere::default();
    }
    // A blank value holds nothing, even when everything counts.
    let hit = |o: Option<&Object>| {
        o.and_then(|o| doc.resolve(o).as_string().map(crate::metadata::text_string)).is_some_and(|t| !t.trim().is_empty() && search.text(&t))
    };
    // With a work limit of its own, so that a long attachment can't use up what the comments and
    // XMP are searched with.
    let files = Files { search: Search::of(removed, complete), reader: Reader::new() };
    let (attachments, unread_attachments) = attachments(doc, &hit, &files, 0);
    Elsewhere {
        bookmarks: bookmarks(doc, &hit),
        attachments,
        unread_attachments,
        comments: comments(doc, &search, &hit),
        xmp: xmp(doc, &search, false),
        unsearched: search.is_everything(),
    }
}

/// Outline items whose `/Title` holds the text.
fn bookmarks(doc: &Document, hit: &dyn Fn(Option<&Object>) -> bool) -> usize {
    let Some(root) = doc.root() else { return 0 };
    let Some(first) =
        doc.get(root).as_dict().and_then(|c| c.get(b"Outlines").cloned()).and_then(|o| doc.resolve(&o).as_dict()?.get(b"First").cloned())
    else {
        return 0;
    };
    let (mut n, mut read) = (0usize, 0usize);
    let mut seen = HashSet::new();
    let mut next = vec![first];
    while let Some(o) = next.pop() {
        if let Object::Ref(r) = &o
            && !seen.insert(*r)
        {
            continue;
        }
        let Some(item) = doc.resolve(&o).as_dict().cloned() else { continue };
        if read >= MAX_OUTLINE_ITEMS {
            // Items past the cap aren't read: count one for them.
            return n.saturating_add(1);
        }
        read += 1;
        n += usize::from(hit(item.get(b"Title")));
        next.extend([b"Next".as_slice(), b"First"].into_iter().filter_map(|k| item.get(k).cloned()));
    }
    n
}

/// What is known of whether an attachment holds the removed text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    No,
    /// Its content, or part of it, couldn't be searched.
    Unread,
    Yes,
}

/// What the content of the attachments is read and searched with.
struct Files {
    search: Search,
    reader: Reader,
}

impl Files {
    /// Does the file specification `spec` embed content that holds the text?
    fn content(&self, doc: &Document, spec: &Dict, depth: usize) -> Holds {
        let Some(embedded) = spec.get(b"EF").and_then(|e| doc.resolve(e).as_dict().cloned()) else { return Holds::No };
        let mut seen = HashSet::new();
        let mut found = Holds::No;
        for key in [b"F".as_slice(), b"UF", b"DOS", b"Mac", b"Unix"] {
            let Some(o) = embedded.get(key) else { continue };
            // `/F` and `/UF` are usually the same stream.
            if o.as_ref().is_some_and(|r| !seen.insert(r)) {
                continue;
            }
            let holds = match &*doc.resolve(o) {
                Object::Stream(s) => self.payload(&self.reader.read(doc, s), depth),
                Object::Null => Holds::No,
                _ => Holds::Unread,
            };
            match holds {
                Holds::Yes => return Holds::Yes,
                Holds::Unread => found = Holds::Unread,
                Holds::No => {}
            }
        }
        found
    }

    /// Does `text` hold it? Past the search's work limit, that isn't known.
    fn text(&self, text: &str) -> Holds {
        match !text.trim().is_empty() && self.search.text(text) {
            true if self.search.spent() => Holds::Unread,
            true => Holds::Yes,
            false => Holds::No,
        }
    }

    fn payload(&self, attached: &Attached, depth: usize) -> Holds {
        match attached {
            Attached::Unreadable => Holds::Unread,
            Attached::Text { text, whole } => {
                // Markup can split a word or spell it in entities: its text is searched as well.
                let marked_up = || text.trim_start().starts_with('<').then(|| crate::metadata::xml_values(text).join(" "));
                let holds = match self.text(text) {
                    Holds::No => marked_up().map_or(Holds::No, |t| self.text(&t)),
                    held => held,
                };
                if holds == Holds::No && !whole { Holds::Unread } else { holds }
            }
            Attached::Pdf(_) if depth >= MAX_NESTING => Holds::Unread,
            Attached::Pdf(inner) => self.document(inner, depth.saturating_add(1)),
        }
    }

    /// Does the attached PDF `doc` hold it, on a page, in its title and other entries, or in the
    /// places counted for the document itself?
    fn document(&self, doc: &Document, depth: usize) -> Holds {
        let mut unread = false;
        let mut held = |holds: Holds| {
            unread |= holds == Holds::Unread;
            holds == Holds::Yes
        };
        for page in pdfcraft_model::pages(doc) {
            if held(self.reader.page_text(doc, &page.dict).map_or(Holds::Unread, |t| self.text(&t))) {
                return Holds::Yes;
            }
        }
        let text_of = |o: Option<&Object>| o.and_then(|o| doc.resolve(o).as_string().map(crate::metadata::text_string)).unwrap_or_default();
        let info = doc.trailer().get(b"Info").and_then(|i| doc.resolve(i).as_dict().cloned()).unwrap_or_default();
        if info.iter().any(|(_, v)| held(self.text(&text_of(Some(v))))) {
            return Holds::Yes;
        }
        let hit = |o: Option<&Object>| {
            let t = text_of(o);
            !t.trim().is_empty() && self.search.text(&t)
        };
        let (files, unread_files) = attachments(doc, &hit, self, depth);
        let places = bookmarks(doc, &hit).saturating_add(comments(doc, &self.search, &hit)).saturating_add(xmp(doc, &self.search, true));
        if files > 0 || places > 0 {
            return if self.search.spent() { Holds::Unread } else { Holds::Yes };
        }
        if unread || unread_files > 0 { Holds::Unread } else { Holds::No }
    }
}

/// Embedded files in the `/EmbeddedFiles` name tree whose name, file name, description or
/// content holds the text, and file attachment annotations whose file's do; then those whose
/// content couldn't be searched. `depth` counts the PDFs `doc` is attached in.
fn attachments(doc: &Document, hit: &dyn Fn(Option<&Object>) -> bool, files: &Files, depth: usize) -> (usize, usize) {
    let mut unread = 0usize;
    let mut file = |name: Option<&Object>, spec: Option<&Object>| {
        let spec = spec.and_then(|s| doc.resolve(s).as_dict().cloned()).unwrap_or_default();
        if hit(name) || [b"F".as_slice(), b"UF", b"Desc"].iter().any(|k| hit(spec.get(k))) {
            return true;
        }
        let content = files.content(doc, &spec, depth);
        unread = unread.saturating_add(usize::from(content == Holds::Unread));
        content == Holds::Yes
    };
    let mut n = 0usize;
    let tree = doc
        .root()
        .and_then(|r| doc.get(r).as_dict()?.get(b"Names").cloned())
        .and_then(|names| doc.resolve(&names).as_dict()?.get(b"EmbeddedFiles").cloned());
    if let Some(tree) = tree {
        let mut seen = HashSet::new();
        let mut next = vec![(tree, 0usize)];
        let mut read = 0usize;
        while let Some((o, depth)) = next.pop() {
            if let Object::Ref(r) = &o
                && !seen.insert(*r)
            {
                continue;
            }
            let Some(node) = doc.resolve(&o).as_dict().cloned() else { continue };
            if read >= MAX_NAME_TREE_NODES || depth > MAX_NAME_TREE_DEPTH {
                // A node past the cap isn't read: count one for what it holds.
                n = n.saturating_add(1);
                break;
            }
            read += 1;
            if let Some(leaves) = node.get(b"Names").map(|l| doc.resolve(l)).and_then(|l| l.as_array().cloned()) {
                for pair in leaves.chunks(2) {
                    n += usize::from(file(pair.first(), pair.get(1)));
                }
            }
            if let Some(kids) = node.get(b"Kids").map(|k| doc.resolve(k)).and_then(|k| k.as_array().cloned()) {
                next.extend(kids.into_iter().map(|k| (k, depth.saturating_add(1))));
            }
        }
    }
    for page in pdfcraft_model::pages(doc) {
        for a in crate::annots_of(doc, &page.dict) {
            let Some(a) = doc.resolve(&a).as_dict().cloned() else { continue };
            if a.name(b"Subtype") == Some(b"FileAttachment".as_slice()) {
                n += usize::from(file(None, a.get(b"FS")));
            }
        }
    }
    (n, unread)
}

/// Annotations on the pages, other than form field widgets and pop-ups (which show their
/// parent's text), whose text or author holds it.
fn comments(doc: &Document, search: &Search, hit: &dyn Fn(Option<&Object>) -> bool) -> usize {
    let mut seen = HashSet::new();
    let mut n = 0usize;
    for page in pdfcraft_model::pages(doc) {
        for a in crate::annots_of(doc, &page.dict) {
            if let Some(r) = a.as_ref()
                && !seen.insert(r)
            {
                continue;
            }
            let Some(a) = doc.resolve(&a).as_dict().cloned() else { continue };
            if matches!(a.name(b"Subtype"), Some(b"Widget" | b"Popup")) {
                continue;
            }
            // Rich text is XHTML: its text is searched, not its markup. A rich text stream that
            // can't be read counts as holding it.
            let rich = a.get(b"RC").is_some_and(|o| rich_text(doc, o).is_none_or(|t| !t.trim().is_empty() && search.text(&t)));
            n += usize::from(rich || [b"Contents".as_slice(), b"T", b"Subj"].iter().any(|k| hit(a.get(k))));
        }
    }
    n
}

/// The text of a rich text string or stream (`/RC`), markup left out; `None` when a stream
/// can't be read (strictly, as UTF-8, within the XMP limit).
fn rich_text(doc: &Document, o: &Object) -> Option<String> {
    let xml = match &*doc.resolve(o) {
        Object::String(s) => crate::metadata::text_string(s),
        Object::Stream(s) if s.filters().len() <= 1 => {
            String::from_utf8(doc.with_direct_parms(s).decoded_first_filter_strict(crate::metadata::MAX_XMP_BYTES).ok()?).ok()?
        }
        Object::Stream(_) => return None,
        _ => return Some(String::new()),
    };
    Some(crate::metadata::xml_values(&xml).join(" "))
}

/// XMP streams on anything reachable from the catalog other than the catalog's and the pages'
/// own (`all`: those too), each counted once, that hold the text or can't be read.
fn xmp(doc: &Document, search: &Search, all: bool) -> usize {
    let scrubbed: HashSet<ObjRef> = if all { HashSet::new() } else { crate::metadata::catalog_and_pages(doc).into_iter().collect() };
    let Ok(values) = crate::sanitize::owned_values(doc, b"Metadata") else {
        // A graph too deep to walk: some XMP may be there, unread.
        return 1;
    };
    let mut seen = HashSet::new();
    let mut n = 0usize;
    for (holder, own, v) in values {
        if own && scrubbed.contains(&holder) {
            continue;
        }
        if let Some(r) = v.as_ref()
            && !seen.insert(r)
        {
            continue;
        }
        // An entry that isn't a stream holds no XMP.
        if !matches!(&*doc.resolve(&v), Object::Stream(_)) {
            continue;
        }
        n += usize::from(search.xmp(doc, &v));
    }
    n
}
