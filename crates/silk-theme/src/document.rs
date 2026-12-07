use crate::error::ThemeError;

/// Minimal reader for the TOML subset theme files use:
/// `[section]` headers, `key = "value"` pairs and `#` comments.
pub(crate) struct Document {
    pub sections: Vec<Section>,
}

pub(crate) struct Section {
    pub name: String,
    pub line: usize,
    pub entries: Vec<Entry>,
}

pub(crate) struct Entry {
    pub key: String,
    pub value: String,
    pub line: usize,
}

enum Line {
    Section(String),
    Entry(Entry),
}

impl Document {
    pub fn parse(text: &str) -> Result<Self, ThemeError> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut sections: Vec<Section> = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let content = raw.trim();
            if content.is_empty() || content.starts_with('#') {
                continue;
            }
            match parse_line(content, line)? {
                Line::Section(name) => sections.push(Section {
                    name,
                    line,
                    entries: Vec::new(),
                }),
                Line::Entry(entry) => sections
                    .last_mut()
                    .ok_or_else(|| ThemeError::new(line, "key outside of a [section]"))?
                    .entries
                    .push(entry),
            }
        }
        Ok(Self { sections })
    }

    /// The last value given for `key` in any `[section]` of that name.
    pub fn find(&self, section: &str, key: &str) -> Option<&Entry> {
        self.sections
            .iter()
            .filter(|s| s.name == section)
            .flat_map(|s| &s.entries)
            .rfind(|e| e.key == key)
    }
}

fn parse_line(content: &str, line: usize) -> Result<Line, ThemeError> {
    if let Some(rest) = content.strip_prefix('[') {
        return parse_header(rest, line).map(Line::Section);
    }
    let (key, value) = content
        .split_once('=')
        .ok_or_else(|| ThemeError::new(line, "expected `key = \"value\"`"))?;
    let key = key.trim();
    if key.is_empty() {
        return Err(ThemeError::new(line, "missing key before `=`"));
    }
    Ok(Line::Entry(Entry {
        key: key.to_string(),
        value: parse_quoted(value.trim(), line)?,
        line,
    }))
}

fn parse_header(rest: &str, line: usize) -> Result<String, ThemeError> {
    let (name, after) = rest
        .split_once(']')
        .ok_or_else(|| ThemeError::new(line, "malformed section header"))?;
    let name = name.trim();
    if name.is_empty() || !ends_cleanly(after) {
        return Err(ThemeError::new(line, "malformed section header"));
    }
    Ok(name.to_string())
}

fn parse_quoted(text: &str, line: usize) -> Result<String, ThemeError> {
    let body = text
        .strip_prefix('"')
        .ok_or_else(|| ThemeError::new(line, "value must be a quoted string"))?;
    let (value, after) = body
        .split_once('"')
        .ok_or_else(|| ThemeError::new(line, "unterminated string"))?;
    if !ends_cleanly(after) {
        return Err(ThemeError::new(line, "unexpected text after value"));
    }
    Ok(value.to_string())
}

fn ends_cleanly(rest: &str) -> bool {
    let rest = rest.trim_start();
    rest.is_empty() || rest.starts_with('#')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sections_entries_and_comments() {
        let doc =
            Document::parse("# top\n[ui] # colors\ntext = \"#FFF\" # white\n\n[syntax]\nk=\"v\"\n")
                .expect("valid document");
        assert_eq!(doc.sections.len(), 2);
        assert_eq!(doc.sections[0].name, "ui");
        assert_eq!(
            doc.find("ui", "text").map(|e| e.value.as_str()),
            Some("#FFF")
        );
        assert_eq!(doc.find("syntax", "k").map(|e| e.line), Some(6));
    }

    #[test]
    fn last_duplicate_wins() {
        let doc = Document::parse("[ui]\na = \"1\"\na = \"2\"\n").expect("valid document");
        assert_eq!(doc.find("ui", "a").map(|e| e.value.as_str()), Some("2"));
    }

    #[test]
    fn tolerates_bom_and_crlf() {
        let doc = Document::parse("\u{feff}[ui]\r\na = \"1\"\r\n").expect("valid document");
        assert_eq!(doc.find("ui", "a").map(|e| e.line), Some(2));
    }

    #[test]
    fn reports_line_numbers() {
        let cases = [
            ("a = \"1\"", 1),
            ("[ui]\n\nbroken", 3),
            ("[ui]\na = 1", 2),
            ("[ui]\na = \"1", 2),
            ("[ui]\na = \"1\" x", 2),
            ("[ui\na = \"1\"", 1),
            ("[]", 1),
            ("[ui]\n= \"1\"", 2),
        ];
        for (text, line) in cases {
            let error = Document::parse(text).err().expect("should fail");
            assert_eq!(error.line, line, "{text:?}");
        }
    }
}
