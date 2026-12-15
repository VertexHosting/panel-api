use super::{Error, invalid};
use cssparser::{ParseError, ParseErrorKind, Parser, ParserInput, Token};
use std::collections::BTreeMap;

type CssError<'a> = ParseError<'a, String>;

/// Keep the same token boundaries for published CSS and browser previews.
/// A URL in a comment or quoted string must never turn into a network request.
#[derive(serde::Serialize)]
#[serde(untagged)]
pub enum Part {
    Text(String),
    File { asset: String },
}

// Relative URLs resolve against the published stylesheet, even on a separate API origin.
pub fn rewrite(source: &str, files: &BTreeMap<String, Vec<u8>>) -> Result<String, Error> {
    let mut css = String::new();
    for part in parse(source)? {
        match part {
            Part::Text(text) => css.push_str(&text),
            Part::File { asset } => {
                if !files.contains_key(&asset) {
                    return Err(invalid(format!("Missing asset {asset}")));
                }
                css.push_str(&format!(r#"url("{asset}")"#));
            }
        }
    }
    Ok(css)
}

pub fn parse(source: &str) -> Result<Vec<Part>, Error> {
    let source = source.trim_start_matches('\u{feff}');
    if source.contains('\0') {
        return Err(invalid("Invalid character in theme.css"));
    }

    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    let mut sheet = Stylesheet {
        source,
        parts: Vec::new(),
        offset: 0,
        rules: 0,
    };
    sheet.walk(&mut parser, 0).map_err(|error| {
        let message = match error.kind {
            ParseErrorKind::Custom(message) => message,
            _ => "Invalid CSS token or URL".to_owned(),
        };
        invalid(format!(
            "theme.css line {}: {message}",
            error.location.line + 1
        ))
    })?;
    if sheet.rules == 0 {
        return Err(invalid("theme.css must contain a CSS rule"));
    }
    sheet
        .parts
        .push(Part::Text(source[sheet.offset..].to_owned()));
    Ok(sheet.parts)
}

struct Stylesheet<'a> {
    source: &'a str,
    parts: Vec<Part>,
    offset: usize,
    rules: usize,
}

impl Stylesheet<'_> {
    fn asset<'i>(
        &mut self,
        input: &Parser<'i, '_>,
        start: cssparser::SourcePosition,
        url: &str,
    ) -> Result<(), CssError<'i>> {
        let path = url.strip_prefix("./").unwrap_or(url);
        if !input.slice_from(start).ends_with(')')
            || !path.starts_with("assets/")
            || path.len() > 200
            || !path
                .split('/')
                .all(|segment| !segment.is_empty() && !segment.starts_with('.'))
        {
            return Err(input
                .new_custom_error("URL must reference a file in this theme's assets/ directory"));
        }

        if self.parts.len() >= 4096 {
            return Err(input.new_custom_error("Too many asset references"));
        }
        self.parts.push(Part::Text(
            self.source[self.offset..start.byte_index()].to_owned(),
        ));
        self.parts.push(Part::File {
            asset: path.to_owned(),
        });
        self.offset = input.position().byte_index();
        Ok(())
    }

    fn walk<'i>(&mut self, input: &mut Parser<'i, '_>, depth: usize) -> Result<(), CssError<'i>> {
        if depth > 48 {
            return Err(input.new_custom_error("Too many nested CSS blocks"));
        }
        loop {
            let start = input.position();
            let Ok(token) = input.next_including_whitespace_and_comments() else {
                return Ok(());
            };
            let token = token.clone();
            if token.is_parse_error() {
                return Err(input.new_custom_error("Malformed CSS"));
            }

            // cssparser decodes escapes in at-keywords, functions and URLs.
            match token {
                Token::AtKeyword(name)
                    if !matches!(
                        name.to_ascii_lowercase().as_str(),
                        "media"
                            | "supports"
                            | "container"
                            | "keyframes"
                            | "-webkit-keyframes"
                            | "font-face"
                            | "font-feature-values"
                            | "font-palette-values"
                            | "page"
                            | "layer"
                            | "property"
                            | "scope"
                            | "starting-style"
                            | "counter-style"
                            | "view-transition"
                            | "position-try"
                    ) =>
                {
                    return Err(input.new_custom_error(format!("@{name} is not allowed")));
                }
                Token::Function(ref name)
                    if matches!(
                        name.to_ascii_lowercase().as_str(),
                        "image-set"
                            | "-webkit-image-set"
                            | "image"
                            | "src"
                            | "expression"
                            | "-moz-image-rect"
                            | "paint"
                            | "url-prefix"
                    ) =>
                {
                    return Err(input.new_custom_error(format!(
                        "Use package url() references instead of {name}()"
                    )));
                }
                Token::UnquotedUrl(path) => self.asset(input, start, &path)?,
                Token::Function(name) if name.eq_ignore_ascii_case("url") => {
                    let path =
                        input.parse_nested_block(|nested| Ok(nested.expect_string_cloned()?))?;
                    self.asset(input, start, &path)?;
                }
                Token::Function(_)
                | Token::ParenthesisBlock
                | Token::SquareBracketBlock
                | Token::CurlyBracketBlock => {
                    let close = match token {
                        Token::SquareBracketBlock => ']',
                        Token::CurlyBracketBlock => {
                            self.rules += 1;
                            '}'
                        }
                        _ => ')',
                    };
                    let end = input.parse_nested_block(|nested| {
                        self.walk(nested, depth + 1)?;
                        Ok(nested.position())
                    })?;
                    if !input.slice_from(end).ends_with(close) {
                        return Err(input.new_custom_error("Unclosed CSS block"));
                    }
                }
                _ => {}
            }
        }
    }
}
