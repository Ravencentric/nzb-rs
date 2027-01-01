use std::collections::BTreeMap;

use crate::iter;

/// NZB `<meta type="...">` values defined by the
/// [`Metadata Defined Types` in the NZB specification][0].
///
/// [0]: https://sabnzbd.org/wiki/extra/nzb-spec
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MetaType {
    Title,
    Password,
    Tag,
    Category,
}

impl MetaType {
    /// Parse a string into a [`MetaType`] (case-insensitive).
    ///
    /// Returns `None` if the string does not match a known metadata type.
    fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("title") {
            Some(MetaType::Title)
        } else if s.eq_ignore_ascii_case("password") {
            Some(MetaType::Password)
        } else if s.eq_ignore_ascii_case("tag") {
            Some(MetaType::Tag)
        } else if s.eq_ignore_ascii_case("category") {
            Some(MetaType::Category)
        } else {
            None
        }
    }
}

/// Represents optional creator-definable metadata in an NZB.
///
/// Whitespace-only values and keys are ignored when parsing, building, or
/// deserializing. Standard metadata keys (`title`, `category`, `password`,
/// `tag`) belong on their dedicated fields and are ignored if passed through
/// [`MetaBuilder::extra`] or [`MetaBuilder::extras`]. Extra keys are trimmed
/// and stored lowercased.
///
/// When parsed from XML, if multiple `title` or `category` entries appear in
/// `<head>`, the first non-blank value wins.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Meta {
    title: Option<String>,
    passwords: Vec<String>,
    tags: Vec<String>,
    category: Option<String>,
    extras: BTreeMap<String, Vec<String>>,
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Meta {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Default, serde::Deserialize)]
        #[serde(default)]
        struct RawMeta {
            title: Option<String>,
            passwords: Vec<String>,
            tags: Vec<String>,
            category: Option<String>,
            extras: BTreeMap<String, Vec<String>>,
        }

        let raw = RawMeta::deserialize(deserializer)?;
        let mut builder = Meta::builder();
        if let Some(title) = raw.title {
            builder = builder.title(title);
        }
        builder = builder.passwords(raw.passwords);
        builder = builder.tags(raw.tags);
        if let Some(category) = raw.category {
            builder = builder.category(category);
        }
        for (key, values) in raw.extras {
            for value in values {
                builder = builder.extra(&key, value);
            }
        }
        Ok(builder.build())
    }
}

/// Builder for constructing a [`Meta`] instance, created by [`Meta::builder`].
///
/// This type has no standalone constructor or [`Default`] implementation; use
/// [`Meta::builder`] to create one.
///
/// Whitespace-only keys and values are ignored. Standard metadata keys
/// (`title`, `category`, `password`, `tag`) must use their dedicated setter
/// methods and are ignored by [`MetaBuilder::extra`] and [`MetaBuilder::extras`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MetaBuilder {
    title: Option<String>,
    passwords: Vec<String>,
    tags: Vec<String>,
    category: Option<String>,
    extras: BTreeMap<String, Vec<String>>,
}

impl MetaBuilder {
    /// Sets the title.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        let title = title.into();
        if !title.trim().is_empty() {
            self.title = Some(title);
        }
        self
    }

    /// Sets the category.
    #[must_use]
    pub fn category(mut self, category: impl Into<String>) -> Self {
        let category = category.into();
        if !category.trim().is_empty() {
            self.category = Some(category);
        }
        self
    }

    /// Appends a password.
    #[must_use]
    pub fn password(mut self, password: impl Into<String>) -> Self {
        let password = password.into();
        if !password.trim().is_empty() {
            self.passwords.push(password);
        }
        self
    }

    /// Appends multiple passwords.
    #[must_use]
    pub fn passwords(mut self, passwords: impl IntoIterator<Item = impl Into<String>>) -> Self {
        for password in passwords {
            self = self.password(password);
        }
        self
    }

    /// Appends a tag.
    #[must_use]
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        let tag = tag.into();
        if !tag.trim().is_empty() {
            self.tags.push(tag);
        }
        self
    }

    /// Appends multiple tags.
    #[must_use]
    pub fn tags(mut self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        for tag in tags {
            self = self.tag(tag);
        }
        self
    }

    /// Adds an extra metadata entry for `key`.
    ///
    /// Keys are trimmed and stored lowercased. Whitespace-only keys/values and
    /// standard metadata keys (`title`, `category`, `password`, `tag`,
    /// case-insensitive) are ignored.
    #[must_use]
    pub fn extra(mut self, key: impl AsRef<str>, value: impl Into<String>) -> Self {
        let key = key.as_ref().trim();
        if key.is_empty() || MetaType::parse(key).is_some() {
            return self;
        }

        let value = value.into();
        if value.trim().is_empty() {
            return self;
        }

        self.extras.entry(key.to_lowercase()).or_default().push(value);
        self
    }

    /// Appends multiple extra metadata `(key, value)` entries.
    ///
    /// Keys are trimmed and stored lowercased. Whitespace-only keys/values and
    /// standard metadata keys (`title`, `category`, `password`, `tag`,
    /// case-insensitive) are ignored.
    #[must_use]
    pub fn extras(mut self, entries: impl IntoIterator<Item = (impl AsRef<str>, impl Into<String>)>) -> Self {
        for (key, value) in entries {
            self = self.extra(key, value);
        }
        self
    }

    /// Consumes the builder and returns the constructed [`Meta`] instance.
    #[inline]
    #[must_use]
    pub fn build(self) -> Meta {
        Meta {
            title: self.title,
            passwords: self.passwords,
            tags: self.tags,
            category: self.category,
            extras: self.extras,
        }
    }
}

impl Meta {
    /// Creates an empty [`Meta`] instance.
    #[inline]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new [`MetaBuilder`] instance.
    #[inline]
    #[must_use]
    pub fn builder() -> MetaBuilder {
        MetaBuilder {
            title: None,
            passwords: Vec::new(),
            tags: Vec::new(),
            category: None,
            extras: BTreeMap::new(),
        }
    }

    /// Parse `<meta>` fields from an NZB document.
    ///
    /// Extracts metadata from `<meta>` elements under `<head>` according
    /// to the [NZB specification’s `Metadata Defined Types`][0].
    ///
    /// Supported types:
    /// - `title` (single)
    /// - `password` (multiple allowed)
    /// - `tag` (multiple allowed)
    /// - `category` (single)
    ///
    /// If multiple `title` or `category` entries are present, the first one wins.
    /// Any other `<meta type="...">` entries are stored as extra metadata.
    ///
    /// [0]: <https://sabnzbd.org/wiki/extra/nzb-spec>
    ///
    /// # Example
    ///
    /// ```xml
    /// <head>
    ///     <meta type="title">Your File!</meta>
    ///     <meta type="password">secret</meta>
    ///     <meta type="tag">HD</meta>
    ///     <meta type="category">TV</meta>
    /// </head>
    /// ```
    pub(crate) fn parse(nzb: &roxmltree::Document<'_>) -> Self {
        let mut title: Option<String> = None;
        let mut passwords: Vec<String> = Vec::new();
        let mut tags: Vec<String> = Vec::new();
        let mut category: Option<String> = None;
        let mut extras: BTreeMap<String, Vec<String>> = BTreeMap::new();

        let metas = nzb
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("head"))
            .flat_map(|head| head.children())
            .filter(|n| n.has_tag_name("meta"));

        for meta in metas {
            let Some(key) = meta.attribute("type").map(str::trim).filter(|k| !k.is_empty()) else {
                continue;
            };

            // An XML comment can precede or split the text of a single value.
            let parts = meta
                .children()
                .filter(roxmltree::Node::is_text)
                .filter_map(|n| n.text());
            if parts.clone().all(|part| part.trim().is_empty()) {
                continue;
            }
            let collect_text = || parts.collect::<String>();

            match MetaType::parse(key) {
                Some(MetaType::Title) => {
                    title.get_or_insert_with(collect_text);
                }
                Some(MetaType::Password) => passwords.push(collect_text()),
                Some(MetaType::Tag) => tags.push(collect_text()),
                Some(MetaType::Category) => {
                    category.get_or_insert_with(collect_text);
                }
                None => {
                    extras.entry(key.to_lowercase()).or_default().push(collect_text());
                }
            }
        }

        Meta {
            title,
            passwords,
            tags,
            category,
            extras,
        }
    }

    /// Human-readable title associated with the NZB.
    #[inline]
    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Password entries associated with the NZB.
    #[inline]
    #[must_use]
    pub fn passwords(&self) -> &[String] {
        &self.passwords
    }

    /// Tags associated with the NZB.
    #[inline]
    #[must_use]
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// Category associated with the NZB.
    #[inline]
    #[must_use]
    pub fn category(&self) -> Option<&str> {
        self.category.as_deref()
    }

    /// Non-standard metadata values associated with `key`, or an empty slice if absent.
    ///
    /// Lookup trims whitespace and is case-insensitive.
    #[must_use]
    pub fn extra(&self, key: impl AsRef<str>) -> &[String] {
        let key = key.as_ref().trim();
        if key.is_empty() {
            return &[];
        }

        if key.is_ascii() && !key.bytes().any(|b| b.is_ascii_uppercase()) {
            self.extras.get(key).map_or(&[], Vec::as_slice)
        } else {
            let lower = key.to_lowercase();
            self.extras.get(&lower).map_or(&[], Vec::as_slice)
        }
    }

    /// Iterator over non-standard `(key, values)` metadata entries, with lowercased
    /// keys in sorted order.
    #[inline]
    pub fn extras(&self) -> iter::ExtrasIter<'_> {
        iter::ExtrasIter::new(&self.extras)
    }

    /// Returns [`true`] if no metadata fields are populated.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.passwords.is_empty()
            && self.tags.is_empty()
            && self.category.is_none()
            && self.extras.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;
    use rstest::rstest;

    use super::*;

    fn parse_metadata_from_xml(xml: &str) -> Meta {
        let doc = Document::parse(xml.trim()).expect("valid XML");
        Meta::parse(&doc)
    }

    #[rstest]
    #[case::title("title", Some(MetaType::Title))]
    #[case::password("password", Some(MetaType::Password))]
    #[case::tag("tag", Some(MetaType::Tag))]
    #[case::category("category", Some(MetaType::Category))]
    #[case::upper_title("TITLE", Some(MetaType::Title))]
    #[case::mixed_password("PaSsWoRd", Some(MetaType::Password))]
    #[case::mixed_tag("TaG", Some(MetaType::Tag))]
    #[case::upper_category("CATEGORY", Some(MetaType::Category))]
    #[case::custom("x-custom", None)]
    #[case::unknown("unknown", None)]
    #[case::empty("", None)]
    #[case::whitespace(" ", None)]
    fn test_metatype_parse(#[case] input: &str, #[case] expected: Option<MetaType>) {
        assert_eq!(MetaType::parse(input), expected);
    }

    #[test]
    fn test_supported_meta_types() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta type="title">My Title</meta>
                    <meta type="password">secret</meta>
                    <meta type="tag">HD</meta>
                    <meta type="category">TV</meta>
                </head>
            </nzb>
            "#,
        );

        assert_eq!(meta.title(), Some("My Title"));
        assert_eq!(meta.passwords(), ["secret"]);
        assert_eq!(meta.tags(), ["HD"]);
        assert_eq!(meta.category(), Some("TV"));
        assert_eq!(meta.extras().len(), 0);
    }

    #[test]
    fn test_multiple_passwords_and_tags_in_order() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta type="password">one</meta>
                    <meta type="password">two</meta>
                    <meta type="tag">HD</meta>
                    <meta type="tag">x265</meta>
                </head>
            </nzb>
            "#,
        );

        assert_eq!(meta.passwords(), ["one", "two"]);
        assert_eq!(meta.tags(), ["HD", "x265"]);
    }

    #[test]
    fn test_first_single_value_meta_wins() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta type="title">First</meta>
                    <meta type="title">Second</meta>
                    <meta type="category">Movies</meta>
                    <meta type="category">TV</meta>
                </head>
            </nzb>
            "#,
        );

        assert_eq!(meta.title(), Some("First"));
        assert_eq!(meta.category(), Some("Movies"));
    }

    #[test]
    fn test_captures_extra_meta_types() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta type="title">Known</meta>
                    <meta type="X-Custom">First</meta>
                    <meta type="x-custom">Second</meta>
                    <meta type="imdb">tt1234567</meta>
                    <meta type="ÜBER">unicode</meta>
                    <meta type="   ">Blank key</meta>
                    <meta type="empty-val">   </meta>
                </head>
            </nzb>
            "#,
        );

        assert_eq!(meta.title(), Some("Known"));
        assert!(meta.passwords().is_empty());
        assert!(meta.tags().is_empty());
        assert!(meta.category().is_none());

        assert_eq!(meta.extra("x-custom"), ["First", "Second"]);
        assert_eq!(meta.extra("X-CUSTOM"), ["First", "Second"]);
        assert_eq!(meta.extra("imdb"), ["tt1234567"]);
        assert_eq!(meta.extra("über"), ["unicode"]);
        assert_eq!(meta.extra("ÜBER"), ["unicode"]);
        assert_eq!(meta.extra("empty-val"), &[] as &[String]);
        assert_eq!(meta.extra("missing"), &[] as &[String]);
        assert_eq!(meta.extra("title"), &[] as &[String]);

        let extras: Vec<_> = meta.extras().collect();
        assert_eq!(
            extras,
            [
                ("imdb", &["tt1234567".to_string()][..]),
                ("x-custom", &["First".to_string(), "Second".to_string()][..]),
                ("über", &["unicode".to_string()][..]),
            ]
        );
        assert_eq!(meta.extras().len(), 3);
        assert_eq!(
            meta.extras().rev().map(|(k, _)| k).collect::<Vec<_>>(),
            ["über", "x-custom", "imdb"]
        );
    }

    #[test]
    fn test_meta_type_is_case_insensitive_in_parser() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta type="TITLE">Upper</meta>
                    <meta type="PaSsWoRd">secret</meta>
                </head>
            </nzb>
            "#,
        );
        assert_eq!(meta.title(), Some("Upper"));
        assert_eq!(meta.passwords(), ["secret"]);
    }

    #[test]
    fn test_ignores_meta_outside_head() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <meta type="title">Direct Child</meta>
                <file>
                    <meta type="category">Nested</meta>
                </file>
                <head>
                    <meta type="tag">Valid</meta>
                </head>
            </nzb>
            "#,
        );
        assert_eq!(meta.title(), None);
        assert_eq!(meta.category(), None);
        assert_eq!(meta.tags(), ["Valid"]);
    }

    #[test]
    fn test_meta_text_around_comments() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta type="title"><!-- source -->Field Notes</meta>
                    <meta type="title">Fallback</meta>
                    <meta type="tag">Arts <!-- separator -->&amp; Crafts</meta>
                    <meta type="tag"> <!-- blank --> </meta>
                    <meta type="x-note"> <!-- source -->padded </meta>
                </head>
            </nzb>
            "#,
        );

        assert_eq!(meta.title(), Some("Field Notes"));
        assert_eq!(meta.tags(), ["Arts & Crafts"]);
        assert_eq!(meta.extra("x-note"), [" padded "]);
    }

    #[test]
    fn test_drops_whitespace_only_meta_values() {
        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta type="title">   </meta>
                    <meta type="title">Actual Title</meta>
                    <meta type="password">   </meta>
                    <meta type="password"> padded </meta>
                    <meta type="tag">	</meta>
                    <meta type="category"></meta>
                    <meta type="x-note">   </meta>
                    <meta type="x-note"> kept </meta>
                </head>
            </nzb>
            "#,
        );
        assert_eq!(meta.title(), Some("Actual Title"));
        assert_eq!(meta.passwords(), [" padded "]);
        assert!(meta.tags().is_empty());
        assert_eq!(meta.category(), None);
        assert_eq!(meta.extra("x-note"), [" kept "]);
    }

    #[test]
    fn test_empty_head_and_missing_meta_type() {
        let empty = parse_metadata_from_xml("<nzb><head/></nzb>");
        assert!(empty.is_empty());

        let meta = parse_metadata_from_xml(
            r#"
            <nzb>
                <head>
                    <meta>Missing type attribute</meta>
                    <meta type="title">Kept</meta>
                </head>
            </nzb>
            "#,
        );
        assert_eq!(meta.title(), Some("Kept"));
        assert_eq!(meta.extras().len(), 0);
    }

    #[test]
    fn test_meta_builder() {
        assert_eq!(Meta::new(), Meta::default());
        assert_eq!(Meta::builder().build(), Meta::default());

        let meta = Meta::builder()
            .title("My Release")
            .title("   ")
            .category("Movies")
            .password("pw1")
            .passwords(["   ", "pw2"])
            .tag("HD")
            .tags(["", "x265"])
            .extra("X-Source", "Indexer")
            .extras([
                ("x-source", "Backup"),
                ("imdb", "tt1234567"),
                ("   ", "ignored"),
                ("x-blank", "   "),
                ("TITLE", "Fake"),
            ])
            .extra("CATEGORY", "TV")
            .extra("TAG", "HEVC")
            .extra("PASSWORD", "pw3")
            .build();

        assert_eq!(meta.title(), Some("My Release"));
        assert_eq!(meta.category(), Some("Movies"));
        assert_eq!(meta.passwords(), ["pw1", "pw2"]);
        assert_eq!(meta.tags(), ["HD", "x265"]);
        assert_eq!(meta.extra("x-source"), ["Indexer", "Backup"]);
        assert_eq!(meta.extra(String::from("X-SOURCE")), ["Indexer", "Backup"]);
        assert_eq!(meta.extra("imdb"), ["tt1234567"]);
        assert!(meta.extra("title").is_empty());
        assert_eq!(meta.extras().len(), 2);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_meta_serde_roundtrip_and_normalization() {
        let meta = Meta::builder()
            .title("My Release")
            .category("TV")
            .password("secret")
            .tag("HD")
            .extra("imdb", "tt1234567")
            .build();

        let json = serde_json::to_string(&meta).unwrap();
        let roundtripped: Meta = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtripped, meta);

        let partial: Meta = serde_json::from_str(r#"{"title": "Only Title"}"#).unwrap();
        assert_eq!(partial.title(), Some("Only Title"));
        assert!(partial.passwords().is_empty());
        assert_eq!(partial.extras().len(), 0);

        let messy: Meta = serde_json::from_str(
            r#"{
                "title": "   ",
                "extras": {
                    "X-Foo": ["val", "  "],
                    "TITLE": ["Fake"],
                    "CATEGORY": ["TV"],
                    "PASSWORD": ["pw"],
                    "TAG": ["HD"]
                }
            }"#,
        )
        .unwrap();
        assert_eq!(messy.title(), None);
        assert_eq!(messy.category(), None);
        assert!(messy.passwords().is_empty());
        assert!(messy.tags().is_empty());
        assert_eq!(messy.extra("x-foo"), ["val"]);
        assert_eq!(messy.extras().len(), 1);

        let explicit: Meta = serde_json::from_str(
            r#"{
                "title": "Real",
                "category": "Movies",
                "passwords": ["p1"],
                "tags": ["HD"],
                "extras": {
                    "TITLE": ["Fake"],
                    "CATEGORY": ["TV"],
                    "PASSWORD": ["p2"],
                    "TAG": ["x265"]
                }
            }"#,
        )
        .unwrap();
        assert_eq!(explicit.title(), Some("Real"));
        assert_eq!(explicit.category(), Some("Movies"));
        assert_eq!(explicit.passwords(), ["p1"]);
        assert_eq!(explicit.tags(), ["HD"]);
        assert_eq!(explicit.extras().len(), 0);
    }

    #[test]
    fn test_meta_is_empty() {
        assert!(Meta::new().is_empty());
    }

    #[rstest]
    #[case::title(Meta::builder().title("My Release").build())]
    #[case::category(Meta::builder().category("Movies").build())]
    #[case::password(Meta::builder().password("secret").build())]
    #[case::tag(Meta::builder().tag("HD").build())]
    #[case::extra(Meta::builder().extra("imdb", "tt1234567").build())]
    fn test_meta_is_not_empty(#[case] meta: Meta) {
        assert!(!meta.is_empty());
    }
}
