//! Parse a document and lay it out for one viewport.
use super::*;

#[cfg(test)]
pub fn render(html: &[u8], width: usize) -> Result<Page> {
    render_resources(html, width, &Default::default())
}
#[cfg(test)]
pub fn render_resources(
    html: &[u8],
    width: usize,
    resources: &std::collections::BTreeMap<String, String>,
) -> Result<Page> {
    render_with_policy(html, width, resources, "https://metis.invalid/", &[])
}
pub fn render_with_policy(
    html: &[u8],
    width: usize,
    resources: &std::collections::BTreeMap<String, String>,
    document_url: &str,
    headers: &[String],
) -> Result<Page> {
    render_with_policy_in_mode(
        html,
        width,
        resources,
        document_url,
        headers,
        crate::limits::ResourceMode::Standard,
    )
}
pub fn render_with_policy_in_mode(
    html: &[u8],
    width: usize,
    resources: &std::collections::BTreeMap<String, String>,
    document_url: &str,
    headers: &[String],
    mode: crate::limits::ResourceMode,
) -> Result<Page> {
    render_with_styles(
        html,
        width,
        crate::css_import::Sources {
            raw: resources,
            expanded: &Default::default(),
        },
        document_url,
        headers,
        mode,
    )
}
pub fn render_with_styles(
    html: &[u8],
    width: usize,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
    mode: crate::limits::ResourceMode,
) -> Result<Page> {
    let parsed = ParsedDocument::parse(html, mode)?;
    render_parsed(&parsed, width, sources, document_url, headers)
}

/// Parsed layout input. Recompute CSS and page state for each viewport.
pub struct ParsedDocument {
    pub(super) document: Html,
    pub(super) link_index: std::rc::Rc<links::Index>,
    pub(super) text_cache: Option<std::rc::Rc<std::cell::RefCell<incremental::TextCache>>>,
    pub(super) inline_position: bool,
    pub(super) has_scopes: bool,
    pub(super) live: bool,
    /// Something in it may be a dialog.
    pub(super) dialog: bool,
    /// Lay it out as a tree of boxes.
    pub new_layout: bool,
    /// See `Layout::pictures`.
    pub pictures: Option<std::rc::Rc<Pictures>>,
    /// The row at the top of the screen, as far as the page's scripts know.
    pub row: usize,
    pub(super) bytes: usize,
    pub(super) nodes: usize,
    /// Script and style files a page of this mode may load.
    files: usize,
}

impl ParsedDocument {
    pub fn parse(html: &[u8], mode: crate::limits::ResourceMode) -> Result<Self> {
        Self::build(html, mode, Html::parse_document)
    }

    pub(super) fn build(
        html: &[u8],
        mode: crate::limits::ResourceMode,
        read: impl Fn(&str) -> Html,
    ) -> Result<Self> {
        if html.len() > mode.page_bytes_ceiling() {
            bail!("HTML exceeds input limit");
        }
        let text = String::from_utf8_lossy(html);
        let document = read(&text);
        let nodes = document.tree.nodes().count();
        if nodes > MAX_NODES {
            bail!("DOM node limit exceeded");
        }
        Ok(Self {
            files: crate::limits::Limits::for_mode(mode).resource_count,
            link_index: std::rc::Rc::new(links::Index::new(&document)),
            text_cache: None,
            // Text-only snapshot updates cannot change style attributes.
            inline_position: document
                .tree
                .nodes()
                .filter_map(ElementRef::wrap)
                .any(|el| {
                    el.value().attr("style").is_some_and(|s| {
                        s.as_bytes()
                            .windows(8)
                            .any(|w| w.eq_ignore_ascii_case(b"position"))
                    })
                }),
            document,
            has_scopes: false,
            live: false,
            // `METIS_LAYOUT=new cargo test` runs the layout tests against the new layout.
            new_layout: cfg!(test) && std::env::var_os("METIS_LAYOUT").is_some_and(|v| v == "new"),
            pictures: None,
            row: 0,
            dialog: text.contains("dialog"),
            // Limit both markup size and expansion from many small elements.
            bytes: html.len(),
            nodes,
        })
    }

    #[cfg(test)]
    pub(crate) fn select_count(&self, query: &scraper::Selector) -> usize {
        self.document.select(query).count()
    }

    /// Keep the last good snapshot and its style scopes after a script failure.
    /// Disclosures now use the same readable fallback as static documents.
    pub fn detach_runtime(&mut self) {
        self.live = false;
    }

    pub fn cacheable(&self) -> bool {
        self.bytes <= 512 * 1024 && self.nodes <= 6000
    }

    /// Larger trees are only retained after the worker sees repeated layout
    /// requests for a static document with no JavaScript heap to compete with.
    pub fn cacheable_for_static_reflow(&self) -> bool {
        self.bytes <= 1536 * 1024 && self.nodes <= 32_000
    }
}

pub fn render_parsed(
    parsed: &ParsedDocument,
    viewport: impl Into<crate::Viewport>,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
) -> Result<Page> {
    render_parsed_view(
        parsed,
        viewport.into(),
        sources,
        document_url,
        headers,
        false,
    )
}

/// What the head of a document says and what it asks for, before anything is laid out.
struct Survey {
    page: Page,
    sheet: scopes::Sheets,
    policy: crate::csp::Policy,
    /// The document names more files than it may load.
    left_out: bool,
}

/// The policies, base address and resources of a document, without laying it out: what the
/// broker needs to know before it can fetch anything.
pub fn discover(
    html: &[u8],
    viewport: crate::Viewport,
    document_url: &str,
    headers: &[String],
    mode: crate::limits::ResourceMode,
) -> Result<Page> {
    let parsed = ParsedDocument::parse(html, mode)?;
    let none = Default::default();
    let sources = crate::css_import::Sources {
        raw: &none,
        expanded: &none,
    };
    let survey = survey(&parsed, viewport, sources, document_url, headers)?;
    let mut page = survey.page;
    if survey.left_out {
        page.warnings.push(crate::protocol::FILES_LEFT_OUT.into());
    }
    page.validate()?;
    Ok(page)
}

fn survey(
    parsed: &ParsedDocument,
    viewport: crate::Viewport,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
) -> Result<Box<Survey>> {
    let document = &parsed.document;
    let resources = sources.raw;
    let policies = crate::csp::combined(document, headers)?;
    let policy = crate::csp::Policy::new(document_url, &policies);
    let base_url = crate::html_tree::base_href(document)
        .and_then(|href| url::Url::parse(document_url).ok()?.join(href).ok())
        .filter(|url| policy.base(url))
        .map_or_else(|| document_url.to_owned(), |url| url.to_string());
    let title = Selector::parse("title")
        .ok()
        .and_then(|s| {
            document
                .select(&s)
                .find(|node| crate::html_tree::active(*node))
                .map(|e| {
                    safe_text(&e.text().collect::<String>())
                        .replace(['\n', '\t'], " ")
                        .chars()
                        .take(512)
                        .collect()
                })
        })
        .unwrap_or_default();
    let has_script = document.tree.nodes().any(|n| {
        ElementRef::wrap(n)
            .is_some_and(|e| e.value().name() == "script" && crate::html_tree::active(e))
    });
    let mut sheet = scopes::Sheets::new(viewport, document, parsed.has_scopes);
    let mut requested = Vec::new();
    // Module hints only use request slots the stylesheets and scripts left over.
    let mut hints = Vec::new();
    let mut skipped = 0usize;
    let mut admit = |list: &mut Vec<Resource>, resource: Resource| {
        if !resource.admissible() {
            skipped += 1;
        } else if list.len() < LISTED && !list.contains(&resource) {
            list.push(resource);
        }
    };
    // Styles whose media does not apply now: the first to go when there are too many files.
    let mut idle = std::collections::HashSet::new();
    let page_url = url::Url::parse(document_url).ok();
    // Styles that several shadow trees use are written once, in the first of them.
    let shared_styles: std::collections::HashMap<&str, scraper::ElementRef<'_>> =
        if parsed.has_scopes {
            document
                .select(&Selector::parse("style[data-metis-node-id]").expect("static selector"))
                .filter_map(|style| Some((style.value().attr("data-metis-node-id")?, style)))
                .collect()
        } else {
            Default::default()
        };
    for node in document
        .select(&Selector::parse("style,link,script[src]").expect("static selector"))
        .filter(|node| crate::html_tree::active(*node))
    {
        match node.value().name() {
            "style" if sheet.matches_media(node.value().attr("media")) => {
                let same = node.value().attr("data-metis-same");
                let source = same.and_then(|id| shared_styles.get(id)).unwrap_or(&node);
                let text = source.text().collect::<String>();
                if policy.inline(&text, false, false, node.value().attr("nonce")) {
                    sheet.add_inline(node, &text);
                }
            }
            // Module graph hints: fetched like scripts so the worker can resolve `import`
            // from this prefetched set without any network access of its own.
            "link"
                if node.value().attr("rel").is_some_and(|r| {
                    r.split_whitespace()
                        .any(|s| s.eq_ignore_ascii_case("modulepreload"))
                }) =>
            {
                if let Some(href) = node.value().attr("href") {
                    admit(
                        &mut hints,
                        Resource {
                            target: href.into(),
                            script: true,
                            nonce: node.value().attr("nonce").map(str::to_owned),
                            integrity: node.value().attr("integrity").map(str::to_owned),
                            use_credentials: node
                                .value()
                                .attr("crossorigin")
                                .is_some_and(|value| value.eq_ignore_ascii_case("use-credentials")),
                            cors: true,
                        },
                    );
                }
            }
            "link"
                if node.value().attr("rel").is_some_and(|r| {
                    r.split_whitespace()
                        .any(|s| s.eq_ignore_ascii_case("stylesheet"))
                }) =>
            {
                if let Some(href) = node.value().attr("href") {
                    if url::Url::parse(&base_url)
                        .and_then(|u| u.join(href))
                        .is_ok_and(|u| policy.resource(&u, false, node.value().attr("nonce")))
                    {
                        if let Some(content) = resources.get(href).filter(|body| {
                            node.value().attr("disabled").is_none()
                                && sheet.matches_media(node.value().attr("media"))
                                && node
                                    .value()
                                    .attr("integrity")
                                    .is_none_or(|s| crate::csp::integrity_matches(s, body))
                        }) {
                            sheet
                                .document
                                .add(sources.expanded.get(href).unwrap_or(content));
                        }
                    }
                    if !sheet.matches_media(node.value().attr("media")) {
                        idle.insert(href.to_owned());
                    }
                    {
                        admit(
                            &mut requested,
                            Resource {
                                target: href.into(),
                                script: false,
                                nonce: node.value().attr("nonce").map(str::to_owned),
                                integrity: node.value().attr("integrity").map(str::to_owned),
                                use_credentials: node.value().attr("crossorigin").is_some_and(
                                    |value| value.eq_ignore_ascii_case("use-credentials"),
                                ),
                                cors: node.value().attr("crossorigin").is_some(),
                            },
                        );
                    }
                }
            }
            "script" if crate::html_tree::script_kind(node.value()).is_some() => {
                let fetched = |src: &&str| !crate::runtime::is_data_address(src);
                if let Some(src) = node.value().attr("src").filter(fetched) {
                    let module = node
                        .value()
                        .attr("type")
                        .is_some_and(|v| v.eq_ignore_ascii_case("module"));
                    let cors = module || node.value().attr("crossorigin").is_some();
                    // Another server's advertising or telemetry is never asked for, so it
                    // takes none of the places for files.
                    let tracker = url::Url::parse(&base_url)
                        .and_then(|base| base.join(src))
                        .is_ok_and(|target| {
                            page_url
                                .as_ref()
                                .is_some_and(|page| target.origin() != page.origin())
                                && crate::blocklist::blocked(&target, !cors)
                        });
                    if !tracker {
                        admit(
                            &mut requested,
                            Resource {
                                target: src.into(),
                                script: true,
                                nonce: node.value().attr("nonce").map(str::to_owned),
                                integrity: node.value().attr("integrity").map(str::to_owned),
                                use_credentials: node
                                    .value()
                                    .attr("crossorigin")
                                    .is_some_and(|v| v.eq_ignore_ascii_case("use-credentials")),
                                cors,
                            },
                        );
                    }
                }
            }
            _ => {}
        }
    }
    let files = parsed.files;
    let left_out = requested.len() > files;
    let mut requested = share_places(requested, &idle, files);
    for hint in hints {
        if requested.len() < files {
            requested.push(hint);
        }
    }
    let page = Page {
        version: 1,
        title,
        resources: requested,
        csp: false,
        policies,
        base_url,
        url: document_url.into(),
        warnings: has_script
            .then(|| "JavaScript not executed yet".into())
            .into_iter()
            .chain((skipped > 0).then(|| {
                format!("Skipped {skipped} script or style links with an unusable address")
            }))
            .collect(),
        ..Page::default()
    };
    // On the heap: the layout that follows recurses, and its caller's frame stays small.
    Ok(Box::new(Survey {
        page,
        sheet,
        policy,
        left_out,
    }))
}

/// How many of the files a page names are looked at to choose those it loads.
const LISTED: usize = 512;

/// The files to load when a page names more than it may. Many small stylesheets must not leave
/// no place for its scripts, nor the other way round: each kind is sure of half, takes what the
/// other leaves, and keeps its first files. Scripts that do not fit in their half are parts of
/// an application that cannot start without the rest, so then the stylesheets come first: the
/// page the server wrote is read as it was meant to look. Those in `idle`, of no use as the page stands, get
/// the places nobody else wants. The order of the page is kept.
fn share_places(
    listed: Vec<Resource>,
    idle: &std::collections::HashSet<String>,
    files: usize,
) -> Vec<Resource> {
    if listed.len() <= files {
        return listed;
    }
    let waits = |file: &Resource| idle.contains(&file.target);
    let ready = |script: bool| {
        let files = listed.iter().filter(|file| !waits(file));
        files.filter(|file| file.script == script).count()
    };
    let (styles, scripts) = (ready(false), ready(true));
    let kept = if scripts > files / 2 {
        files / 8
    } else {
        scripts
    };
    let styles = styles.min(files.saturating_sub(kept));
    let mut places = [styles, scripts.min(files - styles)];
    let mut left = files - places[0] - places[1];
    let mut chosen = vec![false; listed.len()];
    for (file, chosen) in listed.iter().zip(&mut chosen) {
        let places = match waits(file) {
            true => &mut left,
            false => &mut places[usize::from(file.script)],
        };
        if *places > 0 {
            *places -= 1;
            *chosen = true;
        }
    }
    let mut chosen = chosen.into_iter();
    listed
        .into_iter()
        .filter(|_| chosen.next().unwrap_or_default())
        .collect()
}

pub fn render_parsed_view(
    parsed: &ParsedDocument,
    viewport: crate::Viewport,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
    reader: bool,
) -> Result<Page> {
    let read = || survey(parsed, viewport, sources, document_url, headers);
    let lay_out = |survey| {
        lay_out(
            parsed,
            viewport,
            sources,
            document_url,
            headers,
            reader,
            survey,
        )
    };
    let says = |page: &Page| (page.lines.iter()).any(|line| line.contains(char::is_alphanumeric));
    let (page, veiled) = lay_out(read()?)?;
    if !veiled || says(&page) || !page.images.is_empty() {
        return Ok(page);
    }
    // Some pages hide everything until a script of theirs has chosen the colours. When that
    // script did not run, the text is worth more than the flash it was meant to avoid.
    let mut again = read()?;
    again.sheet.reveal = true;
    let (shown, _) = lay_out(again)?;
    Ok(if says(&shown) { shown } else { page })
}

/// The page, and whether `visibility` hid something in it.
fn lay_out(
    parsed: &ParsedDocument,
    viewport: crate::Viewport,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
    reader: bool,
    mut survey: Box<Survey>,
) -> Result<(Page, bool)> {
    let width = viewport.columns;
    let document = &parsed.document;
    // The reading view still comes from the first layout.
    if parsed.new_layout && !reader {
        let tree = flow::Document {
            html: document,
            sheet: &survey.sheet,
            policy: &survey.policy,
            links: &parsed.link_index,
            pictures: parsed.pictures.clone(),
            live: parsed.live,
            row: parsed.row,
        };
        let page = flow::render(tree, std::mem::take(&mut survey.page), width)?;
        return Ok((page, survey.sheet.veiled.get()));
    }
    let mut layout = Layout {
        page: survey.page,
        line: String::new(),
        cells: 0,
        width: width.clamp(10, 240),
        page_width: width.clamp(10, 240),
        nested: 0,
        link_index: parsed.link_index.clone(),
        text_cache: parsed.text_cache.clone(),
        left: 0,
        space: false,
        visited: 0,
        visible_glyphs: 0,
        video_labels: 0,
        written_frames: 0,
        labels: None,
        painting: true,
        sheet: std::rc::Rc::new(survey.sheet),
        style: TextStyle::default(),
        policy: survey.policy,
        fill_items: Vec::new(),
        hoisted: Vec::new(),
        header_rows: 0,
        sunk: Vec::new(),
        hoisting: None,
        live: parsed.live,
        dialog: None,
        floats: Vec::new(),
        last_item: None,
        item_row: None,
        align: 0,
        overlays: Vec::new(),
        anchored: None,
        pictures: parsed.pictures.clone(),
    };
    if let Some((root, parent, depth)) = reader.then(|| layout.reading_root(document)).flatten() {
        layout.page.reader = true;
        layout.text_cache = None;
        layout.left = width.saturating_sub(88).min(16) / 2;
        layout.width = layout.width.min(layout.left + 88);
        layout.walk(*root, depth, &parent)?;
        if layout.visible_glyphs == 0 {
            drop(layout);
            let page = render_parsed(parsed, viewport, sources, document_url, headers)?;
            return Ok((page, false));
        }
    } else {
        if parsed.inline_position || parsed.dialog || layout.sheet.may_have_fixed() {
            layout.hoist_top_fixed(document)?;
            layout.header_rows = layout.page.lines.len();
        }
        layout.walk(document.tree.root(), 0, &crate::css::Style::default())?;
    }
    layout.finish_floats()?;
    layout.finish_overlays()?;
    // Banners first, then the pinned launchers, so that the pinned rows are the last ones.
    let mut sunk = std::mem::take(&mut layout.sunk);
    sunk.sort_by_key(|item| item.3);
    let mut dock = None;
    for (id, parent, depth, pinned) in sunk {
        if let Some(node) = document.tree.get(id) {
            layout.finish_floats()?;
            if pinned && dock.is_none() {
                layout.finish_dialog(document)?;
            }
            if pinned && dock.is_none() {
                dock = Some(layout.page.lines.len());
            }
            layout.hoisting = Some(id);
            layout.walk(node, depth, &parent)?;
            layout.hoisting = None;
        }
    }
    layout.finish_floats()?;
    layout.finish_overlays()?;
    layout.finish_dialog(document)?;
    // At most eight rows (a launcher with its invitation bubble), and only if something was laid out there.
    layout.page.dock = dock.filter(|&start| {
        start < layout.page.lines.len() && layout.page.lines.len() - start <= MAX_DOCK_ROWS
    });
    // An empty trailing link can still point to the current line.
    if layout.page.lines.is_empty()
        || layout
            .page
            .links
            .iter()
            .any(|l| l.line >= layout.page.lines.len())
        || layout
            .page
            .images
            .iter()
            .any(|i| i.line >= layout.page.lines.len())
    {
        layout.flush()?;
    }
    layout.page.headings.sort_unstable();
    layout.page.headings.dedup();
    // A cosmetic pass must never be able to invalidate a page: keep the result only if it validates.
    if layout
        .page
        .lines
        .iter()
        .any(|line| line.trim_start().starts_with('[') || line.contains('•'))
    {
        let mut joined = layout.page.clone();
        join_stranded_markers(&mut joined);
        if joined.validate().is_ok() {
            layout.page = joined;
        }
    }
    drop_empty_bullets(&mut layout.page);
    compact_blank_runs(&mut layout.page);
    drop_invisible_text_colors(&mut layout.page);
    layout.page.validate()?;
    let veiled = layout.sheet.veiled.get();
    Ok((layout.page, veiled))
}
