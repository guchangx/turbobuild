
use rayon::prelude::*;


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacroDef {
    Object(Option<String>),
    Function {
        params: Vec<String>,
        body: String,
    },
}

pub struct ProcessorDefines {
    pub macros: std::collections::HashMap<String, MacroDef>,
}

impl ProcessorDefines {
    pub fn new() -> Self {
        ProcessorDefines {
            macros: std::collections::HashMap::new(),
        }
    }

    //just x64 architecture
    pub fn msvc() -> Self {
        let buildin_macros = std::collections::HashMap::from([
            ("_WIN32".to_string(), MacroDef::Object(None)),
            ("_WIN64".to_string(), MacroDef::Object(None)),
            ("_MSC_EXTENSIONS".to_string(), MacroDef::Object(None)),
            ("_M_AMD64".to_string(), MacroDef::Object(Some("100".to_string()))),
            ("_M_X64".to_string(), MacroDef::Object(Some("100".to_string()))),
            ("_MT".to_string(), MacroDef::Object(None)),
            ("_INTEGRAL_MAX_BITS".to_string(), MacroDef::Object(Some("64".to_string()))),
            ("__STDC_HOSTED__".to_string(), MacroDef::Object(None)),
        ]);
        return ProcessorDefines {
            macros: buildin_macros,
        };
    }

    pub fn msvc_release() -> Self {
        let buildin_macros = std::collections::HashMap::from([

        ]);
        return ProcessorDefines {
            macros: buildin_macros,
        };
    }

    pub fn msvc_debug() -> Self {
        let buildin_macros = std::collections::HashMap::from([
            ("_DEBUG".to_string(), MacroDef::Object(None)),
        ]);
        return ProcessorDefines {
            macros: buildin_macros,
        };
    }

    pub fn derive_msc_ver(v: &str) -> Option<(String, String)> {
        let mut parts = v.trim().split('.');
        let major: u32 = parts.next()?.parse().ok()?;
        let minor: u32 = parts.next()?.parse().ok()?;
        let build: u32 = match parts.next() {
            Some(b) if !b.is_empty() => b.parse().ok()?,
            _ => 0,
        };

        // Toolset 14.xx (VS 2015–2022) maps to compiler 19.xx (e.g. 14.44.35207 -> 1944 / 194435207).
        let msc_ver = match major {
            14 if minor < 100 => 1900 + minor,
            19 if minor < 100 => 1900 + minor,
            _ => return None,
        };
        let msc_full_ver = format!("{msc_ver}{build:05}");
        Some((msc_ver.to_string(), msc_full_ver))
    }

    pub fn msvc_version(v: &str) -> Self {
        let mut buildin_macros = std::collections::HashMap::new();
        if let Some((msc_ver, msc_full_ver)) = Self::derive_msc_ver(v) {
            buildin_macros.insert("_MSC_VER".to_string(), MacroDef::Object(Some(msc_ver)));
            buildin_macros.insert("_MSC_FULL_VER".to_string(), MacroDef::Object(Some(msc_full_ver)));
        } else {
            log::warn!("unrecognized MSVC version string: {:?}", v);
        }
        ProcessorDefines {
            macros: buildin_macros,
        }
    }

    pub fn stl() -> Self {
        let buildin_macros = std::collections::HashMap::from([
            ("_HAS_ITERATOR_DEBUGGING".to_string(), MacroDef::Object(Some(0.to_string()))),
            ("_ITERATOR_DEBUG_LEVEL".to_string(), MacroDef::Object(Some(0.to_string()))),
            ("_SECURE_SCL".to_string(), MacroDef::Object(Some(0.to_string()))),
            ("_CPPLIB_VER".to_string(), MacroDef::Object(Some(650.to_string()))),
            ("_YVALS".to_string(), MacroDef::Object(None))
        ]);
        return ProcessorDefines {
            macros: buildin_macros,
        };
    }

    pub fn std(v: &str) -> Self {
        let normalized = v.trim().to_ascii_lowercase();
        let std_name = normalized
            .strip_prefix("/std:")
            .or_else(|| normalized.strip_prefix("-std:"))
            .or_else(|| normalized.strip_prefix("std:"))
            .unwrap_or(&normalized);

        let buildin_macros = match std_name {
            "c11" => std::collections::HashMap::from([(
                "__STDC_VERSION__".to_string(),
                MacroDef::Object(Some("201112L".to_string())),
            )]),
            "c17" => std::collections::HashMap::from([(
                "__STDC_VERSION__".to_string(),
                MacroDef::Object(Some("201710L".to_string())),
            )]),
            "clatest" => std::collections::HashMap::from([(
                "__STDC_VERSION__".to_string(),
                MacroDef::Object(Some("202312L".to_string())),
            )]),
            "c++14" => std::collections::HashMap::from([(
                "_MSVC_LANG".to_string(),
                MacroDef::Object(Some("201402L".to_string())),
            )]),
            "c++17" => std::collections::HashMap::from([(
                "_MSVC_LANG".to_string(),
                MacroDef::Object(Some("201703L".to_string())),
            )]),
            "c++20" => std::collections::HashMap::from([(
                "_MSVC_LANG".to_string(),
                MacroDef::Object(Some("202002L".to_string())),
            )]),
            "c++latest" => std::collections::HashMap::from([(
                "_MSVC_LANG".to_string(),
                MacroDef::Object(Some("202400L".to_string())),
            )]),
            "" => std::collections::HashMap::new(),
            _ => {
                log::warn!("Unrecognized /std option: '{}'", v);
                std::collections::HashMap::new()
            }
        };

        ProcessorDefines {
            macros: buildin_macros,    
        }
    }
}

fn trim(b: &[u8]) -> &[u8] {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    let n = b.iter().position(|&c| c != b' ' && c != b'\t').unwrap_or(b.len());
    let m = b.iter().rposition(|&c| c != b' ' && c != b'\t' && c != b'\n' && c != b'\r');

    match m {
        Some(idx) if idx >= n => &b[n..=idx],
        _ => &b[0..0],
    }
}

fn first_ident(s: &str) -> &str {
    let s = s.trim_start();
    let end = s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(s.len());
    &s[..end]
}

fn split_directive(b: &[u8]) -> (&[u8], &[u8]) {
    let end = b.iter().position(|&c| !c.is_ascii_alphanumeric() && c != b'_').unwrap_or(b.len());
    (&b[..end], if end < b.len() { trim(&b[end..]) } else { b"" })
}

fn splice_lines(content: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    let len = content.len();
    let mut i = 0;
    let mut first_splice = None;
    while i + 1 < len {
        if content[i] == b'\\'
            && (content[i + 1] == b'\n'
                || (content[i + 1] == b'\r' && i + 2 < len && content[i + 2] == b'\n'))
        {
            first_splice = Some(i);
            break;
        }
        i += 1;
    }

    let Some(mut i) = first_splice else {
        return std::borrow::Cow::Borrowed(content);
    };

    let mut spliced = Vec::with_capacity(len);
    spliced.extend_from_slice(&content[..i]);
    let mut chunk_start = i;
    while i < len {
        if content[i] == b'\\' && i + 1 < len {
            if content[i + 1] == b'\n' {
                spliced.extend_from_slice(&content[chunk_start..i]);
                i += 2;
                chunk_start = i;
                continue;
            } else if content[i + 1] == b'\r' && i + 2 < len && content[i + 2] == b'\n' {
                spliced.extend_from_slice(&content[chunk_start..i]);
                i += 3;
                chunk_start = i;
                continue;
            }
        }
        i += 1;
    }
    if chunk_start < len {
        spliced.extend_from_slice(&content[chunk_start..]);
    }
    std::borrow::Cow::Owned(spliced)
}

fn is_header_angle_context(line_prefix: &[u8]) -> bool {
    let Some(d) = trim(line_prefix).strip_prefix(b"#").map(trim) else {
        return false;
    };
    let (dir, rest) = split_directive(d);
    (dir == b"include" && rest.is_empty())
        || ((dir == b"if" || dir == b"elif")
            && trim(rest)
                .strip_suffix(b"(")
                .is_some_and(|before| trim(before).ends_with(b"__has_include")))
}

fn raw_string_end(src: &[u8], start: usize) -> Option<usize> {
    let len = src.len();
    let delimiter_start = start + 2;
    let max_open = len.min(delimiter_start + 17);
    let mut open = delimiter_start;
    while open < max_open {
        let c = src[open];
        if c == b'(' {
            break;
        }
        if c.is_ascii_whitespace() || matches!(c, b')' | b'\\') {
            return None;
        }
        open += 1;
    }
    if open >= max_open || src[open] != b'(' {
        return None;
    }
    let delimiter = &src[delimiter_start..open];
    let dlen = delimiter.len();
    let mut end = open + 1;
    while end < len {
        if src[end] == b')'
            && end + 1 + dlen < len
            && &src[end + 1..end + 1 + dlen] == delimiter
            && src[end + 1 + dlen] == b'"'
        {
            return Some(end + dlen + 2);
        }
        end += 1;
    }
    Some(len)
}

fn normalize_source(content: &[u8]) -> Vec<u8> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum LineState {
        Start,
        Directive,
        Code,
    }

    let content = content.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(content);
    let spliced = splice_lines(content);
    let src = spliced.as_ref();
    let len = src.len();

    // Only preprocessor directive lines are emitted, so reserve a modest fraction.
    let mut out = Vec::with_capacity((len / 4).min(65536).max(256));
    let mut i = 0;
    let mut state = LineState::Start;
    let mut line_start = 0;

    while i < len {
        match state {
            LineState::Start => {
                // Skip leading horizontal whitespace / CR / empty newlines quickly.
                while i < len && matches!(src[i], b' ' | b'\t' | b'\r' | b'\n') {
                    i += 1;
                }
                if i >= len {
                    break;
                }
                let c = src[i];
                if c == b'#' {
                    state = LineState::Directive;
                    line_start = out.len();
                    out.push(b'#');
                    i += 1;
                } else if c == b'/' && i + 1 < len && src[i + 1] == b'/' {
                    i += 2;
                    while i < len && src[i] != b'\n' {
                        i += 1;
                    }
                    if i < len {
                        i += 1;
                    }
                } else if c == b'/' && i + 1 < len && src[i + 1] == b'*' {
                    i += 2;
                    while i + 1 < len && !(src[i] == b'*' && src[i + 1] == b'/') {
                        i += 1;
                    }
                    i = if i + 1 < len { i + 2 } else { len };
                } else {
                    state = LineState::Code;
                }
            }
            LineState::Code => {
                // Fast scan over non-directive code: emit nothing, just track comments/strings/raw-strings.
                while i < len {
                    let c = src[i];
                    if c == b'\n' {
                        i += 1;
                        state = LineState::Start;
                        break;
                    } else if c == b'/' && i + 1 < len {
                        let next = src[i + 1];
                        if next == b'/' {
                            i += 2;
                            while i < len && src[i] != b'\n' {
                                i += 1;
                            }
                            if i < len {
                                i += 1;
                            }
                            state = LineState::Start;
                            break;
                        } else if next == b'*' {
                            i += 2;
                            let mut saw_newline = false;
                            while i + 1 < len && !(src[i] == b'*' && src[i + 1] == b'/') {
                                if src[i] == b'\n' {
                                    saw_newline = true;
                                }
                                i += 1;
                            }
                            i = if i + 1 < len { i + 2 } else { len };
                            if saw_newline {
                                state = LineState::Start;
                                break;
                            }
                        } else {
                            i += 1;
                        }
                    } else if c == b'R' && i + 1 < len && src[i + 1] == b'"' {
                        if let Some(end) = raw_string_end(src, i) {
                            i = end;
                        } else {
                            i += 1;
                        }
                    } else if c == b'"' {
                        i += 1;
                        while i < len {
                            let q = src[i];
                            i += 1;
                            if q == b'\\' && i < len {
                                i += 1;
                            } else if q == b'"' {
                                break;
                            } else if q == b'\n' {
                                state = LineState::Start;
                                break;
                            }
                        }
                        if state == LineState::Start {
                            break;
                        }
                    } else if c == b'\'' {
                        // Skip C++14 digit separator (e.g. 1'000) without entering char-literal scan.
                        if i > 0 && src[i - 1].is_ascii_alphanumeric() {
                            i += 1;
                            continue;
                        }
                        i += 1;
                        while i < len {
                            let q = src[i];
                            i += 1;
                            if q == b'\\' && i < len {
                                i += 1;
                            } else if q == b'\'' {
                                break;
                            } else if q == b'\n' {
                                state = LineState::Start;
                                break;
                            }
                        }
                        if state == LineState::Start {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            }
            LineState::Directive => {
                // Copy ordinary spans in bulk with extend_from_slice.
                let chunk_start = i;
                while i < len {
                    let c = src[i];
                    if matches!(c, b'\n' | b'/' | b'<' | b'"' | b'\'' | b'R') {
                        break;
                    }
                    i += 1;
                }
                if i > chunk_start {
                    out.extend_from_slice(&src[chunk_start..i]);
                }
                if i >= len {
                    break;
                }
                let c = src[i];
                if c == b'\n' {
                    out.push(b'\n');
                    i += 1;
                    state = LineState::Start;
                } else if c == b'<' && is_header_angle_context(&out[line_start..]) {
                    let hstart = i;
                    while i < len {
                        let hc = src[i];
                        i += 1;
                        if hc == b'>' {
                            break;
                        }
                        if hc == b'\n' {
                            state = LineState::Start;
                            break;
                        }
                    }
                    out.extend_from_slice(&src[hstart..i]);
                } else if c == b'R' && i + 1 < len && src[i + 1] == b'"' {
                    if let Some(end) = raw_string_end(src, i) {
                        let slice = &src[i..end];
                        if slice.contains(&b'\n') {
                            out.extend(slice.iter().map(|&b| if b == b'\n' { b' ' } else { b }));
                        } else {
                            out.extend_from_slice(slice);
                        }
                        i = end;
                    } else {
                        out.push(b'R');
                        i += 1;
                    }
                } else if c == b'/' && i + 1 < len && src[i + 1] == b'/' {
                    out.push(b' ');
                    i += 2;
                    while i < len && src[i] != b'\n' {
                        i += 1;
                    }
                } else if c == b'/' && i + 1 < len && src[i + 1] == b'*' {
                    out.push(b' ');
                    i += 2;
                    while i + 1 < len && !(src[i] == b'*' && src[i + 1] == b'/') {
                        if src[i] == b'\n' {
                            out.push(b'\n');
                            line_start = out.len();
                        }
                        i += 1;
                    }
                    i = if i + 1 < len { i + 2 } else { len };
                } else if c == b'"' || c == b'\'' {
                    let quote = c;
                    let qstart = i;
                    i += 1;
                    while i < len {
                        let qc = src[i];
                        i += 1;
                        if qc == b'\\' && i < len {
                            i += 1;
                        } else if qc == quote {
                            break;
                        } else if qc == b'\n' {
                            state = LineState::Start;
                            break;
                        }
                    }
                    out.extend_from_slice(&src[qstart..i]);
                } else {
                    out.push(c);
                    i += 1;
                }
            }
        }
    }
    out
}

fn literal_include_operand_with_kind(s: &str) -> Option<(&str, bool)> {
    let (closing, is_angle) = match s.as_bytes().first().copied()? {
        b'"' => ('"', false),
        b'<' => ('>', true),
        _ => return None,
    };
    let operand = &s[1..];
    Some((&operand[..operand.find(closing)?], is_angle))
}

fn expand_has_include(
    expr: &str,
    search_dirs: IncludeSearchDirs<'_>,
    sys_includes: &[std::path::PathBuf],
) -> String {
    const KW: &str = "__has_include";
    if !expr.contains(KW) { return expr.to_string(); }
    let mut out = String::new();
    let mut s = expr;
    loop {
        match s.find(KW) {
            None => { out.push_str(s); break; }
            Some(pos) => {
                let before_ok = pos == 0 || {
                    let c = s.as_bytes()[pos - 1];
                    !c.is_ascii_alphanumeric() && c != b'_'
                };
                let end_kw = pos + KW.len();
                let after_ok = end_kw >= s.len() || {
                    let c = s.as_bytes()[end_kw];
                    !c.is_ascii_alphanumeric() && c != b'_'
                };
                if !before_ok || !after_ok {
                    out.push_str(&s[..pos + 1]);
                    s = &s[pos + 1..];
                    continue;
                }
                out.push_str(&s[..pos]);
                let rest = s[end_kw..].trim_start();
                if !rest.starts_with('(') {
                    out.push_str("0");
                    s = rest;
                    continue;
                }
                let inner = rest[1..].trim_start();
                let (path, is_angle, tail) = if inner.starts_with('"') {
                    match inner[1..].find('"') {
                        None => { out.push_str("0"); s = &rest[1..]; continue; }
                        Some(e) => {
                            let p = &inner[1..e+1];
                            let a = inner[e+2..].trim_start();
                            let a = if a.starts_with(')') { &a[1..] } else { a };
                            (p, false, a)
                        }
                    }
                } else if inner.starts_with('<') {
                    match inner[1..].find('>') {
                        None => { out.push_str("0"); s = &rest[1..]; continue; }
                        Some(e) => {
                            let p = &inner[1..e+1];
                            let a = inner[e+2..].trim_start();
                            let a = if a.starts_with(')') { &a[1..] } else { a };
                            (p, true, a)
                        }
                    }
                } else {
                    out.push_str("0");
                    s = &rest[1..];
                    continue;
                };
                let found = if !is_angle {
                    search_dirs
                        .iter_quote()
                        .chain(sys_includes.iter().map(std::path::PathBuf::as_path))
                        .any(|inc| inc.join(path).is_file())
                } else {
                    search_dirs
                        .iter_angle()
                        .chain(sys_includes.iter().map(std::path::PathBuf::as_path))
                        .any(|inc| inc.join(path).is_file())
                };
                out.push_str(if found { "1" } else { "0" });
                s = tail;
            }
        }
    }
    out
}

pub fn expand_macros(
    expr: &str,
    defines: &std::collections::HashMap<String, MacroDef>,
) -> String {
    crate::compiler::expander::expand(expr, defines)
}

mod expr_eval {
    use std::collections::HashMap;
    use super::MacroDef;
    pub fn eval(expr: &str, defines: &HashMap<String, MacroDef>) -> i64 {
        let tokens = tokenize(expr);
        let mut pos = 0usize;
        parse_ternary(&tokens, &mut pos, defines)
    }
    #[derive(Debug, Clone, PartialEq)]
    enum Tok {
        Num(i64), Ident(String),
        LParen, RParen,
        Bang, Tilde, Plus, Minus, Star, Slash, Percent,
        LShift, RShift,
        Lt, Gt, Le, Ge, Eq, Ne,
        Amp, Caret, Pipe, AmpAmp, PipePipe,
        Question, Colon, Eof,
    }
    fn tokenize(s: &str) -> Vec<Tok> {
        let b = s.as_bytes();
        let mut pos = 0;
        let mut out = Vec::new();
        while pos < b.len() {
            while pos < b.len() && b[pos].is_ascii_whitespace() { pos += 1; }
            if pos >= b.len() { break; }
            let c = b[pos];
            if c.is_ascii_digit() {
                let start = pos;
                while pos < b.len() && (b[pos].is_ascii_alphanumeric() || b[pos] == b'_') { pos += 1; }
                out.push(Tok::Num(parse_int(&s[start..pos]))); continue;
            }
            if c == b'\'' {
                let start = pos;
                pos += 1;
                while pos < b.len() {
                    if b[pos] == b'\\' && pos + 1 < b.len() {
                        pos += 2;
                    } else if b[pos] == b'\'' {
                        pos += 1;
                        break;
                    } else {
                        pos += 1;
                    }
                }
                out.push(Tok::Num(parse_char(&s[start..pos])));
                continue;
            }
            if c.is_ascii_alphabetic() || c == b'_' {
                let start = pos;
                while pos < b.len() && (b[pos].is_ascii_alphanumeric() || b[pos] == b'_') { pos += 1; }
                out.push(Tok::Ident(s[start..pos].to_string())); continue;
            }
            pos += 1;
            match c {
                b'(' => out.push(Tok::LParen), b')' => out.push(Tok::RParen),
                b'~' => out.push(Tok::Tilde), b'*' => out.push(Tok::Star),
                b'/' => {
                    if pos < b.len() && b[pos] == b'/' {
                        break;
                    } else if pos < b.len() && b[pos] == b'*' {
                        pos += 1;
                        while pos + 1 < b.len() && !(b[pos] == b'*' && b[pos + 1] == b'/') {
                            pos += 1;
                        }
                        if pos + 1 < b.len() { pos += 2; } else { break; }
                    } else {
                        out.push(Tok::Slash);
                    }
                }
                b'%' => out.push(Tok::Percent),
                b'+' => out.push(Tok::Plus),  b'-' => out.push(Tok::Minus),
                b'?' => out.push(Tok::Question), b':' => out.push(Tok::Colon),
                b'^' => out.push(Tok::Caret),
                b'!' => if pos < b.len() && b[pos]==b'=' { pos+=1; out.push(Tok::Ne); } else { out.push(Tok::Bang); }
                b'<' => if pos < b.len() && b[pos]==b'<' { pos+=1; out.push(Tok::LShift); }
                        else if pos < b.len() && b[pos]==b'=' { pos+=1; out.push(Tok::Le); }
                        else { out.push(Tok::Lt); }
                b'>' => if pos < b.len() && b[pos]==b'>' { pos+=1; out.push(Tok::RShift); }
                        else if pos < b.len() && b[pos]==b'=' { pos+=1; out.push(Tok::Ge); }
                        else { out.push(Tok::Gt); }
                b'=' => if pos < b.len() && b[pos]==b'=' { pos+=1; out.push(Tok::Eq); }
                b'&' => if pos < b.len() && b[pos]==b'&' { pos+=1; out.push(Tok::AmpAmp); } else { out.push(Tok::Amp); }
                b'|' => if pos < b.len() && b[pos]==b'|' { pos+=1; out.push(Tok::PipePipe); } else { out.push(Tok::Pipe); }
                _ => {}
            }
        }
        out.push(Tok::Eof); out
    }
    fn parse_int(s: &str) -> i64 {
        let s = s.trim_end_matches(|c: char| matches!(c, 'u'|'U'|'l'|'L'));
        if s.starts_with("0x") || s.starts_with("0X") { i64::from_str_radix(&s[2..], 16).unwrap_or(0) }
        else if s.starts_with("0b") || s.starts_with("0B") { i64::from_str_radix(&s[2..], 2).unwrap_or(0) }
        else if s.len() > 1 && s.starts_with('0') { i64::from_str_radix(&s[1..], 8).unwrap_or(0) }
        else { s.parse().unwrap_or(0) }
    }
    fn parse_char(s: &str) -> i64 {
        let Some(inner) = s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) else {
            log::warn!("invalid character literal in preprocessor expression: {}", s);
            return 0;
        };
        let mut chars = inner.chars().peekable();
        let mut value = 0i64;
        while let Some(c) = chars.next() {
            let c = if c != '\\' {
                c as i64
            } else {
                match chars.next() {
                    Some('n') => 10, Some('r') => 13, Some('t') => 9,
                    Some('a') => 7, Some('b') => 8, Some('f') => 12, Some('v') => 11,
                    Some('\\') => 92, Some('\'') => 39, Some('"') => 34, Some('?') => 63,
                    Some('x') => {
                        let mut n = 0i64;
                        let mut digits = 0;
                        while let Some(d) = chars.peek().and_then(|c| c.to_digit(16)) {
                            chars.next();
                            n = n.wrapping_mul(16).wrapping_add(d as i64);
                            digits += 1;
                        }
                        if digits == 0 { log::warn!("invalid hex escape in character literal: {}", s); }
                        n
                    }
                    Some(c @ '0'..='7') => {
                        let mut n = c.to_digit(8).unwrap() as i64;
                        for _ in 0..2 {
                            let Some(d) = chars.peek().and_then(|c| c.to_digit(8)) else { break; };
                            chars.next();
                            n = n * 8 + d as i64;
                        }
                        n
                    }
                    _ => {
                        log::warn!("invalid escape in character literal: {}", s);
                        return 0;
                    }
                }
            };
            value = value.wrapping_shl(8) | c;
        }
        value
    }
    fn peek(t: &[Tok], p: &usize) -> Tok { t.get(*p).cloned().unwrap_or(Tok::Eof) }
    fn eat(t: &[Tok], p: &mut usize, tok: &Tok) { if peek(t, p) == *tok { *p += 1; } }
    fn parse_ternary(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let c = parse_or(t, p, d);
        if peek(t, p) == Tok::Question {
            *p += 1; let y = parse_or(t, p, d); eat(t, p, &Tok::Colon); let n = parse_or(t, p, d);
            if c != 0 { y } else { n }
        } else { c }
    }
    fn parse_or(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_and(t, p, d);
        while peek(t,p)==Tok::PipePipe { *p+=1; let r=parse_and(t,p,d); v=if v!=0||r!=0{1}else{0}; } v
    }
    fn parse_and(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_bitor(t, p, d);
        while peek(t,p)==Tok::AmpAmp { *p+=1; let r=parse_bitor(t,p,d); v=if v!=0&&r!=0{1}else{0}; } v
    }
    fn parse_bitor(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_bitxor(t, p, d);
        while peek(t,p)==Tok::Pipe { *p+=1; v|=parse_bitxor(t,p,d); } v
    }
    fn parse_bitxor(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_bitand(t, p, d);
        while peek(t,p)==Tok::Caret { *p+=1; v^=parse_bitand(t,p,d); } v
    }
    fn parse_bitand(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_eq(t, p, d);
        while peek(t,p)==Tok::Amp { *p+=1; v&=parse_eq(t,p,d); } v
    }
    fn parse_eq(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_rel(t, p, d);
        loop { match peek(t,p) {
            Tok::Eq=>{*p+=1;let r=parse_rel(t,p,d);v=if v==r{1}else{0};}
            Tok::Ne=>{*p+=1;let r=parse_rel(t,p,d);v=if v!=r{1}else{0};}
            _=>break,
        }} v
    }
    fn parse_rel(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_shift(t, p, d);
        loop { match peek(t,p) {
            Tok::Lt=>{*p+=1;let r=parse_shift(t,p,d);v=if v<r{1}else{0};}
            Tok::Gt=>{*p+=1;let r=parse_shift(t,p,d);v=if v>r{1}else{0};}
            Tok::Le=>{*p+=1;let r=parse_shift(t,p,d);v=if v<=r{1}else{0};}
            Tok::Ge=>{*p+=1;let r=parse_shift(t,p,d);v=if v>=r{1}else{0};}
            _=>break,
        }} v
    }
    fn parse_shift(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_add(t, p, d);
        loop { match peek(t,p) {
            Tok::LShift=>{*p+=1;let r=parse_add(t,p,d);v<<=r;}
            Tok::RShift=>{*p+=1;let r=parse_add(t,p,d);v>>=r;}
            _=>break,
        }} v
    }
    fn parse_add(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_mul(t, p, d);
        loop { match peek(t,p) {
            Tok::Plus =>{*p+=1;v+=parse_mul(t,p,d);}
            Tok::Minus=>{*p+=1;v-=parse_mul(t,p,d);}
            _=>break,
        }} v
    }
    fn parse_mul(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        let mut v = parse_unary(t, p, d);
        loop { match peek(t,p) {
            Tok::Star   =>{*p+=1;v*=parse_unary(t,p,d);}
            Tok::Slash  =>{*p+=1;let r=parse_unary(t,p,d);if r!=0{v/=r};}
            Tok::Percent=>{*p+=1;let r=parse_unary(t,p,d);if r!=0{v%=r};}
            _=>break,
        }} v
    }
    fn parse_unary(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        match peek(t,p) {
            Tok::Bang =>{*p+=1;let v=parse_unary(t,p,d);if v==0{1}else{0}}
            Tok::Tilde=>{*p+=1;!parse_unary(t,p,d)}
            Tok::Minus=>{*p+=1;-parse_unary(t,p,d)}
            Tok::Plus =>{*p+=1;parse_unary(t,p,d)}
            _=>parse_primary(t,p,d),
        }
    }
    fn parse_primary(t: &[Tok], p: &mut usize, d: &HashMap<String, MacroDef>) -> i64 {
        match peek(t,p) {
            Tok::LParen=>{*p+=1;let v=parse_ternary(t,p,d);eat(t,p,&Tok::RParen);v}
            Tok::Num(n)=>{let n=n;*p+=1;n}
            Tok::Ident(name)=>{
                let name=name;*p+=1;
                if name == "defined" {
                    let macro_name = if peek(t,p)==Tok::LParen {
                        *p+=1;
                        let n=if let Tok::Ident(n)=peek(t,p){*p+=1;n}else{String::new()};
                        eat(t,p,&Tok::RParen); n
                    } else {
                        if let Tok::Ident(n)=peek(t,p){*p+=1;n}else{String::new()}
                    };
                    if d.contains_key(&macro_name) { 1 } else { 0 }
                } else {
                    0
                }
            }
            _=>{*p+=1;0}
        }
    }
}

/// Macro table owned by a single preprocessing walk; no locking required.
pub type MacroDefines = std::collections::HashMap<String, MacroDef>;

fn parse_define(s: &str, defines: &mut MacroDefines) {
    let s = s.trim();
    let name = first_ident(s);
    if name.is_empty() {
        return;
    }
    let after_name = &s[name.len()..];
    let def = if after_name.starts_with('(') {
        if let Some(close_paren) = after_name.find(')') {
            let param_str = after_name[1..close_paren].trim();
            let params = if param_str.is_empty() {
                Vec::new()
            } else {
                param_str.split(',').map(|p| p.trim().to_string()).collect()
            };
            let body = after_name[close_paren + 1..].trim().to_string();
            MacroDef::Function { params, body }
        } else {
            MacroDef::Object(None)
        }
    } else {
        let v = after_name.trim();
        MacroDef::Object(Some(v.to_string()))
    };
    defines.insert(name.to_string(), def);
}

fn first_ident_bytes(b: &[u8]) -> &[u8] {
    let end = b.iter().position(|&c| !c.is_ascii_alphanumeric() && c != b'_').unwrap_or(b.len());
    &b[..end]
}

fn join_lines(lines: &[std::borrow::Cow<'_, [u8]>]) -> String {
    let capacity = lines.iter().map(|line| line.len() + 1).sum::<usize>().saturating_sub(1);
    let mut out = String::with_capacity(capacity);
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&String::from_utf8_lossy(line));
    }
    out
}

// Includes is a resolved literal include outside a conditional group.
// Define stores a standalone directive or one complete conditional group.
#[derive(Debug, PartialEq, Eq)]
pub enum ExtractIncludeItem {
    Includes(String),
    Define(String),
}

enum SourceItem<'a> {
    RawLine(&'a [u8]),
    IncludeLine(&'a str),
}

pub fn extract_sourcefile_includes<'a, D>(content: &[u8], include_dirs: D) -> Vec<ExtractIncludeItem>
where
    D: Into<IncludeSearchDirs<'a>>,
{
    let include_dirs = include_dirs.into();
    struct ConditionalGroup { start: usize, has_effect: bool }
    enum GuardState<'a> {
        Initial,
        PendingIfndef { line: &'a [u8], ident: &'a [u8] },
        Done,
    }

    let mut items = Vec::new();
    let mut group_lines: Vec<std::borrow::Cow<'_, [u8]>> = Vec::new();
    let mut groups: Vec<ConditionalGroup> = Vec::new();
    let mut guard_state = GuardState::Initial;

    fn trim_left(b: &[u8]) -> &[u8] {
        &b[b.iter().position(|&c| c != b' ' && c != b'\t').unwrap_or(b.len())..]
    }
    fn trim_right(b: &[u8]) -> &[u8] {
        &b[..b.iter().rposition(|&c| c != b' ' && c != b'\t' && c != b'\r').map_or(0, |i| i + 1)]
    }
    let content = normalize_source(content);
    for line in content.split(|&b| b == b'\n') {
        let line = trim_left(line);
        if line.is_empty() || line[0] == b'\r' {
            continue;
        }
        if line[0] != b'#' {
            continue;
        }

        let trimmed = trim_right(line);
        let after_hash = trim_left(&trimmed[1..]);
        let dir_end = after_hash.iter().position(|&c| !c.is_ascii_alphanumeric() && c != b'_').unwrap_or(after_hash.len());
        let dir = &after_hash[..dir_end];

        if !matches!(dir, b"if" | b"ifdef" | b"ifndef" | b"elif" | b"else" | b"endif" | b"include" | b"define" | b"undef") {
            continue;
        }

        match guard_state {
            GuardState::Initial => {
                if dir == b"ifndef" {
                    let ident = first_ident_bytes(trim_left(&after_hash[dir_end..]));
                    if !ident.is_empty() {
                        guard_state = GuardState::PendingIfndef { line: trimmed, ident };
                        continue;
                    }
                }
                guard_state = GuardState::Done;
            }
            GuardState::PendingIfndef { line: ifndef_line, ident: guard_ident } => {
                guard_state = GuardState::Done;
                if dir == b"define" && first_ident_bytes(trim_left(&after_hash[dir_end..])) == guard_ident {
                    continue;
                }
                groups.push(ConditionalGroup { start: group_lines.len(), has_effect: false });
                group_lines.push(std::borrow::Cow::Borrowed(ifndef_line));
            }
            GuardState::Done => {}
        }

        match dir {
            b"if" => {
                groups.push(ConditionalGroup { start: group_lines.len(), has_effect: false });
                group_lines.push(std::borrow::Cow::Borrowed(trimmed));
            }
            b"ifdef" | b"ifndef" => {
                groups.push(ConditionalGroup { start: group_lines.len(), has_effect: false });
                group_lines.push(std::borrow::Cow::Borrowed(trimmed));
            }
            b"elif" => {
                if !groups.is_empty() {
                    group_lines.push(std::borrow::Cow::Borrowed(trimmed));
                }
            }
            b"else" => {
                if !groups.is_empty() {
                    group_lines.push(std::borrow::Cow::Borrowed(trimmed));
                }
            }
            b"endif" => {
                if let Some(group) = groups.pop() {
                    if group.has_effect {
                        group_lines.push(std::borrow::Cow::Borrowed(trimmed));
                        if let Some(parent) = groups.last_mut() {
                            parent.has_effect = true;
                        } else {
                            items.push(ExtractIncludeItem::Define(join_lines(&group_lines)));
                            group_lines.clear();
                        }
                    } else {
                        group_lines.truncate(group.start);
                    }
                }
            }
            b"include" => {
                if let Some(parent) = groups.last_mut() {
                    group_lines.push(std::borrow::Cow::Borrowed(trimmed));
                    parent.has_effect = true;
                } else {
                    let rest = trim_left(&after_hash[dir_end..]);
                    if let Ok(s) = std::str::from_utf8(rest) {
                        if let Some((operand, is_angle)) = literal_include_operand_with_kind(s) {
                            if let Some(path) = check_local_include_dir_and_files_2(include_dirs, operand, is_angle) {
                                items.push(ExtractIncludeItem::Includes(path.to_string_lossy().into_owned()));
                                continue;
                            }
                        }
                    }
                    items.push(ExtractIncludeItem::Define(String::from_utf8_lossy(trimmed).into_owned()));
                }
            }
            b"define" => {
                if let Some(parent) = groups.last_mut() {
                    group_lines.push(std::borrow::Cow::Borrowed(trimmed));
                    parent.has_effect = true;
                } else {
                    items.push(ExtractIncludeItem::Define(String::from_utf8_lossy(trimmed).into_owned()));
                }
            }
            b"undef" => {
                if let Some(parent) = groups.last_mut() {
                    group_lines.push(std::borrow::Cow::Borrowed(trimmed));
                    parent.has_effect = true;
                } else {
                    items.push(ExtractIncludeItem::Define(String::from_utf8_lossy(trimmed).into_owned()));
                }
            }
            _ => {}
        }
    }

    while let Some(group) = groups.pop() {
        if group.has_effect {
            if let Some(parent) = groups.last_mut() {
                parent.has_effect = true;
            } else if !group_lines.is_empty() {
                items.push(ExtractIncludeItem::Define(join_lines(&group_lines)));
                group_lines.clear();
            }
        } else {
            group_lines.truncate(group.start);
        }
    }

    items
}

const SLOT_UNCLAIMED: u8 = 0;
const SLOT_EXTRACTING: u8 = 1;
const SLOT_READY: u8 = 2;
const SLOT_FAILED: u8 = 3;

pub struct HeaderSlot {
    state: std::sync::atomic::AtomicU8,
    items: std::sync::OnceLock<Vec<ExtractIncludeItem>>,
    wait_mu: std::sync::Mutex<()>,
    cv: std::sync::Condvar,
}

impl HeaderSlot {
    #[inline]
    fn new() -> Self {
        Self {
            state: std::sync::atomic::AtomicU8::new(SLOT_UNCLAIMED),
            items: std::sync::OnceLock::new(),
            wait_mu: std::sync::Mutex::new(()),
            cv: std::sync::Condvar::new(),
        }
    }

    #[inline]
    fn is_ready(&self) -> bool {
        self.state.load(std::sync::atomic::Ordering::Acquire) == SLOT_READY
    }

    #[inline]
    fn is_unclaimed(&self) -> bool {
        self.state.load(std::sync::atomic::Ordering::Acquire) == SLOT_UNCLAIMED
    }

    #[inline]
    pub(crate) fn try_claim(&self) -> bool {
        self.state
            .compare_exchange(
                SLOT_UNCLAIMED,
                SLOT_EXTRACTING,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .is_ok()
    }

    #[inline]
    fn items(&self) -> Option<&[ExtractIncludeItem]> {
        self.items.get().map(Vec::as_slice)
    }

    pub(crate) fn finish_ok(&self, extracted: Vec<ExtractIncludeItem>) {
        let _ = self.items.set(extracted);
        let _guard = self.wait_mu.lock().unwrap();
        self.state.store(SLOT_READY, std::sync::atomic::Ordering::Release);
        drop(_guard);
        self.cv.notify_all();
    }

    fn finish_err(&self) {
        let _guard = self.wait_mu.lock().unwrap();
        self.state.store(SLOT_FAILED, std::sync::atomic::Ordering::Release);
        drop(_guard);
        self.cv.notify_all();
    }

    fn wait_ready(&self, mut assist: impl FnMut() -> bool) -> bool {
        loop {
            match self.state.load(std::sync::atomic::Ordering::Acquire) {
                SLOT_READY => return true,
                SLOT_FAILED => return false,
                SLOT_EXTRACTING => {
                    if assist() {
                        continue;
                    }
                    let guard = self.wait_mu.lock().unwrap();
                    match self.state.load(std::sync::atomic::Ordering::Acquire) {
                        SLOT_READY => return true,
                        SLOT_FAILED => return false,
                        _ => {
                            drop(self.cv.wait(guard).unwrap());
                        }
                    }
                }
                _ => std::hint::spin_loop(),
            }
        }
    }
}

pub type ExtractedDependencyCode = std::sync::Arc<dashmap::DashMap<
    String,
    std::sync::Arc<HeaderSlot>,
>>;

pub(crate) fn get_or_insert_header_slot(path: &str, includes: &ExtractedDependencyCode) -> std::sync::Arc<HeaderSlot> {
    if let Some(existing) = includes.get(path) {
        return existing.value().clone();
    }
    includes
        .entry(path.to_string())
        .or_insert_with(|| std::sync::Arc::new(HeaderSlot::new()))
        .value()
        .clone()
}

#[derive(Clone, Copy, Debug)]
pub struct IncludeSearchDirs<'a> {
    parent: Option<&'a std::path::Path>,
    dirs: &'a [std::path::PathBuf],
}

impl<'a> IncludeSearchDirs<'a> {
    #[inline]
    pub fn new(dirs: &'a [std::path::PathBuf]) -> Self {
        Self { parent: None, dirs }
    }

    #[inline]
    pub fn with_parent(path: &'a std::path::Path, dirs: &'a [std::path::PathBuf]) -> Self {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .filter(|p| dirs.first().map_or(true, |first| first.as_path() != *p));
        Self { parent, dirs }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.parent.is_none() && self.dirs.is_empty()
    }

    #[inline]
    pub fn iter_quote(&self) -> impl Iterator<Item = &'a std::path::Path> + '_ {
        let parent = self.parent;
        parent.into_iter().chain(
            self.dirs
                .iter()
                .map(std::path::PathBuf::as_path)
                .filter(move |dir| parent.map_or(true, |p| *dir != p)),
        )
    }

    #[inline]
    pub fn iter_angle(&self) -> impl Iterator<Item = &'a std::path::Path> + '_ {
        self.dirs.iter().map(std::path::PathBuf::as_path)
    }
}

impl<'a> From<&'a [std::path::PathBuf]> for IncludeSearchDirs<'a> {
    #[inline]
    fn from(dirs: &'a [std::path::PathBuf]) -> Self {
        Self::new(dirs)
    }
}

impl<'a> From<&'a Vec<std::path::PathBuf>> for IncludeSearchDirs<'a> {
    #[inline]
    fn from(dirs: &'a Vec<std::path::PathBuf>) -> Self {
        Self::new(dirs.as_slice())
    }
}

#[inline]
pub fn include_dirs_with_parent<'a>(
    path: &'a std::path::Path,
    include_dirs: &'a [std::path::PathBuf],
) -> IncludeSearchDirs<'a> {
    IncludeSearchDirs::with_parent(path, include_dirs)
}


pub fn parser_sourcefile_dependency<'a, D>(
    content: &[u8],
    defines: std::sync::Arc<std::sync::RwLock<std::collections::HashMap<String, MacroDef>>>,
    include_dirs: D,
) -> std::vec::Vec<String>
where
    D: Into<IncludeSearchDirs<'a>>,
{
    let content = normalize_source(content);
    let mut defines = defines.write().unwrap();
    parser_sourcefile_dependency_impl::<true, _, _>(
        content.split(|&b| b == b'\n').take(36000).map(SourceItem::RawLine),
        &mut defines,
        include_dirs.into(),
        |_, _| {},
    )
}

/// Visits includes in source order without retaining a second list of paths.
/// `on_include` receives the macro table so nested includes can update it in place.
pub fn parser_sourcefile_dependency_visit_extracted<'a, D, F>(
    items: &[ExtractIncludeItem],
    defines: &mut MacroDefines,
    include_dirs: D,
    on_include: F,
) where
    D: Into<IncludeSearchDirs<'a>>,
    F: FnMut(&str, &mut MacroDefines),
{
    let _ = parser_sourcefile_dependency_impl::<false, _, _>(items.iter().flat_map(|item| {
        let (raw, fixed) = match item {
            ExtractIncludeItem::Includes(path) => (None, Some(path.as_str())),
            ExtractIncludeItem::Define(text) => (Some(text.as_bytes()), None),
        };
        raw.into_iter()
            .flat_map(|bytes| bytes.split(|&b| b == b'\n'))
            .map(SourceItem::RawLine)
            .chain(fixed.into_iter().map(SourceItem::IncludeLine))
    }), defines, include_dirs.into(), on_include);
}

fn parser_sourcefile_dependency_impl<'a, const COLLECT: bool, F, I>(
    lines: I,
    defines: &mut MacroDefines,
    include_dirs: IncludeSearchDirs<'_>,
    mut on_include: F,
) -> std::vec::Vec<String>
where
    F: FnMut(&str, &mut MacroDefines),
    I: Iterator<Item = SourceItem<'a>>,
{

    struct ConditionFrame { parent_active: bool, branch_taken: bool }
    let mut condition_stack: Vec<ConditionFrame> = Vec::new();
    let mut active = true;

    let mut includes = std::vec::Vec::new();

    for item in lines {
        let line = match item {
            SourceItem::RawLine(line) => line,
            SourceItem::IncludeLine(path) => {
                if active {
                    on_include(path, defines);
                    if COLLECT { includes.push(path.to_string()); }
                }
                continue;
            }
        };

        if line.is_empty() || line[0] == b'\r' { continue; }
        let trimmed = trim(line);
        if trimmed.is_empty() { continue; }
        if trimmed[0] != b'#' { continue; }

        let after = trim(&trimmed[1..]);
        let (dir, rest) = split_directive(after);

        match dir {
            b"ifdef" | b"ifndef" | b"if" => {
                let selected = if !active {
                    false
                } else if dir == b"ifdef" || dir == b"ifndef" {
                    let name = first_ident(std::str::from_utf8(rest).unwrap_or(""));
                    let defined = !name.is_empty() && defines.contains_key(name);
                    if dir == b"ifdef" { defined } else { !defined }
                } else {
                    let expr = std::str::from_utf8(rest).unwrap_or("");
                    let expanded = expand_macros(expr, defines);
                    let expanded = expand_has_include(&expanded, include_dirs, &[]);
                    expr_eval::eval(&expanded, defines) != 0
                };
                condition_stack.push(ConditionFrame { parent_active: active, branch_taken: selected });
                active = selected;
            }
            b"elif" => {
                if let Some(frame) = condition_stack.last_mut() {
                    active = if frame.parent_active && !frame.branch_taken {
                        let expr = std::str::from_utf8(rest).unwrap_or("");
                        let expanded = expand_macros(expr, defines);
                        let expanded = expand_has_include(&expanded, include_dirs, &[]);
                        expr_eval::eval(&expanded, defines) != 0
                    } else {
                        false
                    };
                    frame.branch_taken |= active;
                }
            }
            b"else" => {
                if let Some(frame) = condition_stack.last_mut() {
                    active = frame.parent_active && !frame.branch_taken;
                    frame.branch_taken = true;
                }
            }
            b"endif" => {
                if let Some(frame) = condition_stack.pop() { active = frame.parent_active; }
            }
            b"define" if active => {
                if let Ok(s) = std::str::from_utf8(rest) {
                    parse_define(s, defines);
                }
            }
            b"undef" if active => {
                if let Ok(s) = std::str::from_utf8(rest) {
                    let name = first_ident(s);
                    if !name.is_empty() {
                        defines.remove(name);
                    }
                }
            }
            b"include" if active => {
                if let Ok(s) = std::str::from_utf8(rest) {
                    let resolved = if let Some((operand, is_angle)) = literal_include_operand_with_kind(s) {
                        check_local_include_dir_and_files_2(include_dirs, operand, is_angle)
                    } else if s.starts_with('"') || s.starts_with('<') {
                        None
                    } else {
                        let expanded = expand_macros(s, defines);
                        let expanded = expanded.trim();
                        if !expanded.is_empty() && expanded != s.trim() {
                            let (operand, is_angle) = literal_include_operand_with_kind(expanded)
                                .unwrap_or((expanded, false));
                            check_local_include_dir_and_files_2(include_dirs, operand, is_angle)
                        } else {
                            None
                        }
                    };

                    if let Some(p) = resolved {
                        let include = p.to_string_lossy().to_string();
                        on_include(&include, defines);
                        if COLLECT {
                            includes.push(include);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    includes
}

fn check_local_include_dir_and_files(include_dir_files: &std::vec::Vec::<(String, std::sync::Arc<std::collections::HashSet<String>>)>, dep: &str) -> Option<std::path::PathBuf> {

    for (dir, files) in include_dir_files.iter() {
        if dep.contains("..") {
            let p = tools::utils::normalize_lexical(dir.to_owned() + "\\" + dep).to_string_lossy().to_string();
            for file in files.iter() {
                if dir.to_owned() + "\\" + file == p {
                    return Some(std::path::PathBuf::from(p));
                }
            }
        }
        else if files.contains(&dep.replace("/", "\\")) {
            return Some(std::path::PathBuf::from(dir).join(dep));
        }
        else {
            if std::path::PathBuf::from(dep).extension() == Some(std::ffi::OsStr::new("cpp")) {
                let path = std::path::PathBuf::from(dir).join(dep);
                if std::fs::exists(&path).unwrap() {
                    return Some(path);
                }
            }
        }
    }

    if include_dir_files.is_empty() {
        return Some(std::path::PathBuf::from(dep));
    }
    else {
        return None;
    }
}

fn check_local_include_dir_and_files_2(
    search_dirs: IncludeSearchDirs<'_>,
    dep: &str,
    is_angle: bool,
) -> Option<std::path::PathBuf> {
    if search_dirs.is_empty() {
        return Some(std::path::PathBuf::from(dep));
    }
    let dep = dep.strip_prefix("./").unwrap_or(dep);
    let has_parent_ref = dep.contains("..");
    let normalized_dep: std::borrow::Cow<'_, str> = if !has_parent_ref && dep.contains('/') {
        std::borrow::Cow::Owned(dep.replace('/', std::path::MAIN_SEPARATOR_STR))
    } else {
        std::borrow::Cow::Borrowed(dep)
    };

    let guard = crate::compiler::model::WALK_FS_NODE.read().unwrap();
    let reader = guard.as_ref();

    let check_dir = |dir: &std::path::Path| -> Option<std::path::PathBuf> {
        let p = if has_parent_ref {
            tools::utils::normalize_lexical(dir.join(dep))
        } else {
            dir.join(normalized_dep.as_ref())
        };
        let exists = match reader {
            Some(fs) => fs.exists(&p, crate::compiler::walkdir::NodeKind::File),
            None => p.is_file(),
        };
        exists.then_some(p)
    };

    if is_angle {
        search_dirs.iter_angle().find_map(check_dir)
    } else {
        search_dirs.iter_quote().find_map(check_dir)
    }
}

//.inc;.rc;.resx;.idl;.rc2;.def
//.odl;.asm;.asmx;.xsd;.bin;.rgs;.html;.htm;.manifest
//.cpp;.cxx;.cc;.c;.c++;.cppm;.ixx;.inl;.ipp
//.h;.hh;.hpp;.hxx;.h++;.hm

pub fn query_include_dir(include_dirs: &Vec<std::path::PathBuf>) -> std::vec::Vec::<(String, std::sync::Arc<std::collections::HashSet<String>>)> { 
    include_dirs.par_iter().map(|dir| {
        let mut set = std::collections::HashSet::<String>::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                
                if entry.file_type().unwrap().is_file() {
                    if path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.to_ascii_lowercase()).filter(|ext| ext == "h" || ext == "hpp" 
                        || ext == "hh" || ext == "hxx" || ext == "h++" || ext == "hm" || ext == "inl").is_some() {
                        if let Ok(p) = path.strip_prefix(&dir) {
                            set.insert(p.to_string_lossy().to_string());
                        }
                    }
                }
                else if entry.file_type().unwrap().is_dir() {
                    let name = entry.file_name();
                    if name.to_str().unwrap().starts_with('.') {
                        continue;
                    }
                    query_include_dir_recursive(path, &dir, &mut set);
                }
            }
        }
        (dir.to_string_lossy().to_string(), std::sync::Arc::new(set))
    }).collect()
}

pub fn query_include_dir_ignore(dir: &std::path::PathBuf) {

    let walker =ignore::WalkBuilder::new(dir)
            .hidden(true) 
            .git_ignore(false)
            .build_parallel();

    let (tx, rx) = std::sync::mpsc::channel::<std::path::PathBuf>();
    let dir_ = dir.clone();
    let walk_thread = std::thread::spawn(move || {
        walker.run(|| {

            let tx_ = tx.clone();

            let dir_ = dir_.clone();
            Box::new(move |result| {
                if let Ok(entry) = result {

                    if entry.file_type().map_or(false, |ft| ft.is_file()) {
                        if let Ok(p) = entry.path().strip_prefix(&dir_) {
                            println!("Found file: {} at depth {}", p.display(), entry.depth());
                            let _ = tx_.send(p.to_path_buf());                           
                        }
                    }
                }
                
                ignore::WalkState::Continue
            })
        });
    });


    let mut files: Vec<std::path::PathBuf> = Vec::new();
    
    for path in rx {
        files.push(path);
    }

    walk_thread.join().unwrap();
}

fn query_include_dir_recursive(dir: std::path::PathBuf, start: &std::path::PathBuf, set: &mut std::collections::HashSet<String>) {

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_file() {
                if path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.to_ascii_lowercase()).filter(|ext| ext == "h" || ext == "hpp" 
                    || ext == "hh" || ext == "hxx" || ext == "h++" || ext == "hm" || ext == "inl").is_some() {
                    if let Ok(p) = path.strip_prefix(&start) {
                        set.insert(p.to_string_lossy().to_string());
                    }
                }
            }
            else if entry.file_type().unwrap().is_dir() {
                query_include_dir_recursive(path, &start, set);
            }
        }
    }
}

static DEPENDENCY_PARSE_POOL: std::sync::LazyLock<(rayon::ThreadPool, usize)> =
    std::sync::LazyLock::new(|| {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(8);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|idx| format!("crew-dep-{idx}"))
            .build()
            .expect("failed to build dependency parser thread pool");
        (pool, threads)
    });

#[inline]
fn normalize_win_path(path: &str) -> std::borrow::Cow<'_, str> {
    if path.contains('/') {
        std::borrow::Cow::Owned(path.replace('/', "\\"))
    } else {
        std::borrow::Cow::Borrowed(path)
    }
}

fn make_source_archive(
    path: &str,
    content: bytes::Bytes,
    solution: &str,
    project: &str,
) -> crate::communicate::packager::ArchiveArgs {
    let name = std::path::Path::new(path)
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .map(str::to_owned)
        .unwrap_or_else(|| path.to_string());

    crate::communicate::packager::ArchiveArgs {
        file_type: crate::communicate::packager::FileType::SourceFiles,
        solution: solution.to_owned(),
        project: project.to_owned(),
        name,
        path: path.to_owned(),
        content,
    }
}

struct StreamSender {
    solution: std::sync::Arc<String>,
    project: std::sync::Arc<String>,
    stream: tokio::sync::mpsc::Sender<crate::communicate::packager::ArchiveArgs>,
}

struct ExtractingGuard<'a> {
    path: &'a str,
    slot: &'a HeaderSlot,
    includes: &'a ExtractedDependencyCode,
    succeeded: bool,
}

impl Drop for ExtractingGuard<'_> {
    fn drop(&mut self) {
        if !self.succeeded {
            self.includes.remove(self.path);
            self.slot.finish_err();
        }
    }
}

struct PrefetchSession {
    pending: std::sync::Mutex<std::collections::VecDeque<String>>,
    enqueued: dashmap::DashSet<String>,
    active_workers: std::sync::atomic::AtomicUsize,
    closed: std::sync::atomic::AtomicBool,
    max_helpers: usize,
    include_dirs: std::sync::Arc<Vec<std::path::PathBuf>>,
    includes: ExtractedDependencyCode,
    sent_cache: std::sync::Arc<dashmap::DashSet<String>>,
    sender: Option<StreamSender>,
}

impl PrefetchSession {
    fn new(
        include_dirs: std::sync::Arc<Vec<std::path::PathBuf>>,
        includes: ExtractedDependencyCode,
        sent_cache: std::sync::Arc<dashmap::DashSet<String>>,
        sender: Option<StreamSender>,
        max_helpers: usize,
    ) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            pending: std::sync::Mutex::new(std::collections::VecDeque::new()),
            enqueued: dashmap::DashSet::new(),
            active_workers: std::sync::atomic::AtomicUsize::new(0),
            closed: std::sync::atomic::AtomicBool::new(false),
            max_helpers,
            include_dirs,
            includes,
            sent_cache,
            sender,
        })
    }

    fn close(&self) {
        self.closed.store(true, std::sync::atomic::Ordering::Release);
    }

    fn pop_pending(&self) -> Option<String> {
        self.pending.lock().unwrap().pop_front()
    }

    fn send_file_if_unsent(&self, path: &str, maybe_bytes: Option<bytes::Bytes>) {
        let Some(sender) = &self.sender else {
            return;
        };
        if self.sent_cache.contains(path) || sender.stream.is_closed() {
            return;
        }
        if !self.sent_cache.insert(path.to_owned()) {
            return;
        }

        let content = match maybe_bytes {
            Some(bytes) => bytes,
            None => match std::fs::read(path) {
                Ok(vec) => bytes::Bytes::from(vec),
                Err(error) => {
                    self.sent_cache.remove(path);
                    log::error!("failed to read file {:?}: {:?}", path, error);
                    return;
                }
            },
        };

        let archive = make_source_archive(path, content, &sender.solution, &sender.project);
        if let Err(error) = sender.stream.blocking_send(archive) {
            self.sent_cache.remove(path);
            log::error!("failed to send source file {:?}: {:?}", path, error);
        }
    }

    fn extract_into_slot(&self, path: &str, slot: &HeaderSlot) -> bool {
        let mut guard = ExtractingGuard {
            path,
            slot,
            includes: &self.includes,
            succeeded: false,
        };
        let content = match std::fs::read(path) {
            Ok(vec) => bytes::Bytes::from(vec),
            Err(error) => {
                log::error!("failed to read file {:?}: {:?}", path, error);
                return false;
            }
        };
        let search_dirs = include_dirs_with_parent(std::path::Path::new(path), &self.include_dirs);
        let extracted = extract_sourcefile_includes(&content, search_dirs);
        self.send_file_if_unsent(path, Some(content));
        guard.succeeded = true;
        slot.finish_ok(extracted);
        true
    }

    fn try_extract_unclaimed(&self, path: &str) -> Option<std::sync::Arc<HeaderSlot>> {
        if let Some(existing) = self.includes.get(path) {
            if existing.is_ready() {
                self.send_file_if_unsent(path, None);
                return None;
            }
            if !existing.is_unclaimed() {
                return None;
            }
        }
        let slot = get_or_insert_header_slot(path, &self.includes);
        if slot.try_claim() && self.extract_into_slot(path, &slot) {
            return Some(slot);
        }
        if slot.is_ready() {
            self.send_file_if_unsent(path, None);
        }
        None
    }

    fn enqueue_unconditional(self: &std::sync::Arc<Self>, items: &[ExtractIncludeItem]) {
        if self.max_helpers == 0 || self.closed.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let mut newly_added = 0usize;
        {
            let mut pending = None;
            for item in items {
                let ExtractIncludeItem::Includes(raw_path) = item else { continue };
                let path = normalize_win_path(raw_path);
                if self.includes.get(path.as_ref()).is_some_and(|s| s.is_ready())
                    && self.sent_cache.contains(path.as_ref())
                {
                    continue;
                }
                let owned = path.into_owned();
                if self.enqueued.insert(owned.clone()) {
                    pending
                        .get_or_insert_with(|| self.pending.lock().unwrap())
                        .push_back(owned);
                    newly_added += 1;
                }
            }
        }
        if newly_added == 0 {
            return;
        }
        let (pool, _) = &*DEPENDENCY_PARSE_POOL;
        for _ in 0..newly_added {
            let prev = self.active_workers.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            if prev < self.max_helpers {
                let session = std::sync::Arc::clone(self);
                pool.spawn(move || session.run_helper_loop());
            } else {
                self.active_workers.fetch_sub(1, std::sync::atomic::Ordering::Release);
                break;
            }
        }
    }

    fn run_helper_loop(self: std::sync::Arc<Self>) {
        while !self.closed.load(std::sync::atomic::Ordering::Acquire) {
            let Some(path) = self.pop_pending() else {
                break;
            };
            if let Some(slot) = self.try_extract_unclaimed(&path) {
                if let Some(items) = slot.items() {
                    self.enqueue_unconditional(items);
                }
            }
        }
        self.active_workers.fetch_sub(1, std::sync::atomic::Ordering::Release);
        if !self.closed.load(std::sync::atomic::Ordering::Acquire)
            && !self.pending.lock().unwrap().is_empty()
        {
            if self
                .active_workers
                .compare_exchange(
                    0,
                    1,
                    std::sync::atomic::Ordering::AcqRel,
                    std::sync::atomic::Ordering::Relaxed,
                )
                .is_ok()
            {
                let (pool, _) = &*DEPENDENCY_PARSE_POOL;
                pool.spawn(move || self.run_helper_loop());
            }
        }
    }

    fn assist_one(self: &std::sync::Arc<Self>) -> bool {
        while let Some(path) = self.pop_pending() {
            if let Some(slot) = self.try_extract_unclaimed(&path) {
                if let Some(items) = slot.items() {
                    self.enqueue_unconditional(items);
                }
                return true;
            }
        }
        false
    }

    fn ensure_extracted(self: &std::sync::Arc<Self>, path: &str) -> Option<std::sync::Arc<HeaderSlot>> {
        if let Some(existing) = self.includes.get(path) {
            if existing.is_ready() {
                return Some(existing.value().clone());
            }
        }
        loop {
            let slot = get_or_insert_header_slot(path, &self.includes);
            if slot.is_ready() {
                return Some(slot);
            }
            if slot.try_claim() {
                return self.extract_into_slot(path, &slot).then_some(slot);
            }
            if slot.wait_ready(|| self.assist_one()) {
                return Some(slot);
            }
            // If `slot` was removed due to failure, return None; if replaced, retry once.
            if !self
                .includes
                .get(path)
                .is_some_and(|entry| !std::sync::Arc::ptr_eq(entry.value(), &slot))
            {
                return None;
            }
        }
    }
}

fn dfs_collect_dependencies(
    path: &str,
    defines: &mut MacroDefines,
    session: &std::sync::Arc<PrefetchSession>,
    visited: &mut std::collections::HashSet<String>,
    depth: usize,
    mut recursive_headers: Option<&mut Vec<String>>,
) {
    let path = normalize_win_path(path);
    if visited.contains(path.as_ref()) {
        return;
    }
    let path = path.into_owned();
    visited.insert(path.clone());

    let Some(slot) = session.ensure_extracted(&path) else {
        visited.remove(&path);
        return;
    };
    let Some(items) = slot.items() else {
        visited.remove(&path);
        return;
    };

    session.send_file_if_unsent(&path, None);

    if depth > 0 {
        if let Some(headers) = recursive_headers.as_deref_mut() {
            headers.push(format!("{:indent$}{}", "", path, indent = (depth - 1) * 2));
        }
    }

    session.enqueue_unconditional(items);

    let search_dirs = include_dirs_with_parent(std::path::Path::new(&path), &session.include_dirs);
    parser_sourcefile_dependency_visit_extracted(items, defines, search_dirs, |dependency, defines| {
        dfs_collect_dependencies(
            dependency,
            defines,
            session,
            visited,
            depth + 1,
            recursive_headers.as_deref_mut(),
        );
    });
}

pub async fn parse_and_sync_sourcefile_dependency(
    path: String,
    defines: std::sync::Arc<std::sync::RwLock<std::collections::HashMap<String, MacroDef>>>,
    include_dirs: std::sync::Arc<Vec<std::path::PathBuf>>,
    solution: std::sync::Arc<String>,
    project: std::sync::Arc<String>,
    cache: std::sync::Arc<dashmap::DashSet<String>>,
    resolve_dependency_includes: ExtractedDependencyCode,
    stream: tokio::sync::mpsc::Sender<crate::communicate::packager::ArchiveArgs>,
) {
    let (pool, total_threads) = &*DEPENDENCY_PARSE_POOL;
    let max_helpers = total_threads.saturating_sub(1);
    let session = PrefetchSession::new(
        include_dirs,
        resolve_dependency_includes,
        cache,
        Some(StreamSender {
            solution,
            project,
            stream,
        }),
        max_helpers,
    );

    let (done_tx, done_rx) = tokio::sync::oneshot::channel();
    let session_for_dfs = std::sync::Arc::clone(&session);
    pool.spawn_fifo(move || {
        let mut current_defines: MacroDefines = defines.read().unwrap().clone();
        let mut visited = std::collections::HashSet::new();

        if log::log_enabled!(log::Level::Trace) {
            let mut headers = Vec::new();
            dfs_collect_dependencies(
                &path,
                &mut current_defines,
                &session_for_dfs,
                &mut visited,
                0,
                Some(&mut headers),
            );
            session_for_dfs.close();
            log::trace!(
                "Recursive parsed sourcefile {} len: {} headers:\n{}",
                path,
                headers.len(),
                headers.join("\n")
            );
        } else {
            dfs_collect_dependencies(
                &path,
                &mut current_defines,
                &session_for_dfs,
                &mut visited,
                0,
                None,
            );
            session_for_dfs.close();
            log::debug!(
                "Recursive parsed sourcefile {} headers count: {}",
                path,
                visited.len().saturating_sub(1)
            );
        }
        let _ = done_tx.send(());
    });

    if done_rx.await.is_err() {
        session.close();
        log::error!("dependency parser task cancelled unexpectedly");
    }
}

pub fn parser_sourcefile_with_macro_definition(
    path: &str,
    defines: &mut MacroDefines,
    include_dirs: &[std::path::PathBuf],
    solution: &std::sync::Arc<String>,
    project: &std::sync::Arc<String>,
    cache: &std::sync::Arc<dashmap::DashSet<String>>,
    resolve_dependency_includes: &ExtractedDependencyCode,
    stream: &tokio::sync::mpsc::Sender<crate::communicate::packager::ArchiveArgs>,
    visited: &mut std::collections::HashSet<String>,
) {
    let (_, total_threads) = &*DEPENDENCY_PARSE_POOL;
    let session = PrefetchSession::new(
        std::sync::Arc::new(include_dirs.to_vec()),
        resolve_dependency_includes.clone(),
        cache.clone(),
        Some(StreamSender {
            solution: std::sync::Arc::clone(solution),
            project: std::sync::Arc::clone(project),
            stream: stream.clone(),
        }),
        total_threads.saturating_sub(1),
    );
    dfs_collect_dependencies(path, defines, &session, visited, 0, None);
    session.close();
}

#[cfg(test)]
mod tests {

use super::*;
    fn parse_both(content: &[u8], dirs: &Vec<std::path::PathBuf>) -> (Vec<String>, Vec<String>) {
        let direct_defines = std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()));
        let direct = parser_sourcefile_dependency(content, direct_defines, dirs);
        let mut extracted_defines: MacroDefines = std::collections::HashMap::new();
        let items = extract_sourcefile_includes(content, dirs);
        let mut extracted = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut extracted_defines, dirs, |path, _| extracted.push(path.to_string()));
        (direct, extracted)
    }

    #[test]
    fn test_logical_lines_and_comments_on_both_paths() {
        let content = b"// ignored \\\r\n#include \"bad_comment.h\"\n\
        /* multi\n#include \"bad_block.h\"\n*/ #include \"after_block.h\"\n\
        #define VALUE(x) x /* keep the rest */ + 1\n\
        #if 1 \\\n && 0\n#include \"bad_branch.h\"\n#else\n\
        #inc\\\nlude \\\r\n \"continued.h\"\n#endif\n\
        #if VALUE(0) == 1\n#include \"macro.h\"\n#endif\n";
        let expected = vec!["after_block.h", "continued.h", "macro.h"];
        let (direct, extracted) = parse_both(content, &Vec::new());
        assert_eq!(direct, expected);
        assert_eq!(extracted, expected);
    }

    #[test]
    fn test_raw_literals_and_header_names_are_not_comments() {
        let content = br##"
        const char *text = R"tag(
        #include "bad.h"
        // not a comment inside the string
        )tag";
        #include <dir//file.h>
        #if 1 /* comment */ && 1
        #include "good.h"
        #endif
        "##;
        let (direct, extracted) = parse_both(content, &Vec::new());
        assert_eq!(direct, ["dir//file.h", "good.h"]);
        assert_eq!(extracted, direct);
    }

    #[test]
    fn test_macro_rescan_arguments_and_recursion_on_both_paths() {
        let content = br#"
        #define F(x) x
        #define ALIAS F
        #define WRAP(x) x
        #define CAT(a,b) a ## b
        #define OBJECT_CAT NUM ## BER
        #define NUMBER 42
        #define RECURSIVE RECURSIVE
        #define EMPTY
        #define SECOND(a,b) b
        #if ALIAS(1) && WRAP(CAT(NUM,BER)) == 42 && CAT(NUMBER,) == 42 && OBJECT_CAT == 42 \
            && SECOND(',',1) && SECOND(0 /*,*/,1) && !RECURSIVE && EMPTY + 1 == 1 \
            && ',' == 44 && '\n' == 10 && '\x41' == '\101'
        #include "good.h"
        #else
        #include "bad.h"
        #endif
        "#;
        let (direct, extracted) = parse_both(content, &Vec::new());
        assert_eq!(direct, ["good.h"]);
        assert_eq!(extracted, direct);
    }

    #[test]
    fn test_stringify_and_variadic_macros_on_both_paths() {
        let content = br#"
        #define STR(x) #x
        #define XSTR(x) STR(x)
        #define PATH good.h
        #define PICK(first,...) __VA_ARGS__
        #define ONE(first,...) first
        #define OPTIONAL(...) (1 __VA_OPT__(+ __VA_ARGS__))
        #define EMPTY
        #include STR(PATH)
        #include XSTR(PATH)
        #if PICK(0,1) && ONE(1) && ONE(1,2,3) && OPTIONAL() == 1 && OPTIONAL(EMPTY) == 1 && OPTIONAL(2) == 3
        #include "variadic.h"
        #else
        #include "bad.h"
        #endif
        "#;
        let (direct, extracted) = parse_both(content, &Vec::new());
        assert_eq!(direct, ["PATH", "good.h", "variadic.h"]);
        assert_eq!(extracted, direct);
    }

    #[test]
    fn test_stringification_preserves_raw_arguments_and_escapes() {
        let defines = std::collections::HashMap::from([
            ("STR".to_string(), MacroDef::Function { params: vec!["x".into()], body: "#x".into() }),
            ("VALUE".to_string(), MacroDef::Object(Some("42".into()))),
            ("VSTR".to_string(), MacroDef::Function { params: vec!["...".into()], body: "#__VA_ARGS__".into() }),
        ]);
        assert_eq!(expand_macros("STR(VALUE)", &defines), "\"VALUE\"");
        assert_eq!(expand_macros(r#"STR("a\"b"  +  VALUE)"#, &defines), r#""\"a\\\"b\" + VALUE""#);
        assert_eq!(expand_macros("VSTR(a, b, c)", &defines), "\"a, b, c\"");
    }

    #[test]
    fn test_macro_rescan_hides_only_active_expansions() {
        let defines = std::collections::HashMap::from([
            ("A".into(), MacroDef::Object(Some("B".into()))),
            ("B".into(), MacroDef::Function { params: vec!["x".into()], body: "A".into() }),
            ("SELF".into(), MacroDef::Object(Some("SELF".into()))),
        ]);
        assert_eq!(expand_macros("A(0)", &defines), "B");
        assert_eq!(expand_macros("SELF", &defines), "SELF");
    }

    #[test]
    fn test_macro_tokens_do_not_merge_without_pasting() {
        let defines = std::collections::HashMap::from([
            ("PLUS".into(), MacroDef::Object(Some("+".into()))),
            ("SLASH".into(), MacroDef::Object(Some("/".into()))),
            ("R".into(), MacroDef::Object(Some("wrong".into()))),
        ]);
        assert_eq!(expand_macros("PLUS+1", &defines), "+ +1");
        assert_eq!(expand_macros("SLASH*", &defines), "/ *");
        assert_eq!(expand_macros("R\"tag(a \" b)tag\"", &defines), "R\"tag(a \" b)tag\"");
    }

    #[test]
    fn test_has_include_after_macro_expansion_on_both_paths() {
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("crew-has-include-{}-{unique}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for name in ["target.h", "first.h", "second.h", "third.h", "missing.h"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let content = br#"
        #define HEADER "target.h"
        #define HAS(h) __has_include(h)
        #define target absent
        #if __has_include(HEADER)
        #include "first.h"
        #endif
        #if HAS(HEADER)
        #include "second.h"
        #endif
        #if __has_include(<target.h>)
        #include "third.h"
        #endif
        #if HAS("absent.h")
        #include "bad.h"
        #else
        #include "missing.h"
        #endif
        "#;
        let dirs = vec![dir.clone()];
        let expected: Vec<_> = ["first.h", "second.h", "third.h", "missing.h"].iter()
            .map(|name| dir.join(name).to_string_lossy().to_string()).collect();
        let (direct, extracted) = parse_both(content, &dirs);
        assert_eq!(direct, expected);
        assert_eq!(extracted, expected);
        for name in ["target.h", "first.h", "second.h", "third.h", "missing.h"] {
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn test_macro_definitions_from_included_header_are_reused() {
        let files = std::collections::HashMap::from([
            ("main.cpp", extract_sourcefile_includes(br#"
            #include "definitions.h"
            #if ENABLED(FLAG)
            #include HEADER(TARGET)
            #endif
            "#, &Vec::new())),
                        ("definitions.h", extract_sourcefile_includes(br#"
            #define ENABLED(x) x
            #define FLAG 1
            #define STRINGIFY(x) #x
            #define HEADER(x) STRINGIFY(x)
            #define TARGET target.h
            "#, &Vec::new())),
            ("target.h", Vec::new()),
        ]);
        let mut defines = MacroDefines::new();
        fn visit(
            name: &str,
            files: &std::collections::HashMap<&str, Vec<ExtractIncludeItem>>,
            defines: &mut MacroDefines,
            paths: &mut Vec<String>,
        ) {
            parser_sourcefile_dependency_visit_extracted(&files[name], defines, &Vec::new(), |path, defines| {
                paths.push(path.to_string());
                visit(path, files, defines, paths);
            });
        }
        let mut paths = Vec::new();
        visit("main.cpp", &files, &mut defines, &mut paths);
        assert_eq!(paths, ["definitions.h", "target.h"]);
    }

    #[test]
    fn test_nested_includes_update_macros_before_later_lines() {
        let files = std::collections::HashMap::from([
            ("a.h", extract_sourcefile_includes(b"#define FROM_A\n#include \"c.h\"\n", &Vec::new())),
            ("c.h", extract_sourcefile_includes(b"#define FROM_C\n", &Vec::new())),
            ("b.h", extract_sourcefile_includes(b"#ifdef FROM_A\n#include \"nested.h\"\n#endif\n", &Vec::new())),
        ]);
        let mut defines = MacroDefines::new();
        let mut visited = Vec::new();

        fn scan(
            source: &[ExtractIncludeItem],
            files: &std::collections::HashMap<&str, Vec<ExtractIncludeItem>>,
            defines: &mut MacroDefines,
            visited: &mut Vec<String>,
        ) {
            parser_sourcefile_dependency_visit_extracted(source, defines, &Vec::new(), |path, defines| {
                visited.push(path.to_string());
                if let Some(header) = files.get(path) {
                    scan(header, files, defines, visited);
                }
            });
        }

        let source = extract_sourcefile_includes(
            b"#include \"a.h\"\n#ifdef FROM_C\n#include \"after.h\"\n#endif\n#include \"b.h\"\n",
            &Vec::new(),
        );
        scan(
            &source, &files, &mut defines, &mut visited,
        );
        assert_eq!(visited, ["a.h", "c.h", "after.h", "b.h", "nested.h"]);
    }

    #[test]
    fn test_extracted_source_keeps_macro_context_separate() {
        let content = b"/*\n#include \"ignored.h\"\n*/\n#ifdef FEATURE\n#include \"enabled.h\"\n#else\n#include \"disabled.h\"\n#endif\n";
        let include_dirs = Vec::new();
        let source = extract_sourcefile_includes(content, &include_dirs);
        let mut off: MacroDefines = std::collections::HashMap::new();
        let mut on: MacroDefines = std::collections::HashMap::from([
            ("FEATURE".to_string(), MacroDef::Object(None)),
        ]);
        let mut off_includes = Vec::new();
        let mut on_includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&source, &mut off, &include_dirs, |path, _| off_includes.push(path.to_string()));
        parser_sourcefile_dependency_visit_extracted(&source, &mut on, &include_dirs, |path, _| on_includes.push(path.to_string()));
        assert_eq!(off_includes, ["disabled.h"]);
        assert_eq!(on_includes, ["enabled.h"]);
        let raw_off = parser_sourcefile_dependency(
            content,
            std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
            &include_dirs,
        );
        assert_eq!(off_includes, raw_off);
    }

    #[test]
    fn test_extracted_source_replays_macro_include_and_undef_in_order() {
        let content = b"#define HEADER first.h\n#include HEADER\n#undef HEADER\n#ifdef HEADER\n#include \"wrong.h\"\n#else\n#include \"second.h\"\n#endif\n";
        let include_dirs = Vec::new();
        let source = extract_sourcefile_includes(content, &include_dirs);
        let mut defines: MacroDefines = std::collections::HashMap::new();
        let mut includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&source, &mut defines, &include_dirs, |path, _| includes.push(path.to_string()));
        assert_eq!(includes, ["first.h", "second.h"]);
        assert!(!defines.contains_key("HEADER"));

        let raw = parser_sourcefile_dependency(
            content,
            std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
            &include_dirs,
        );
        assert_eq!(includes, raw);
    }

    #[test]
    fn test_extracted_source_fixed_includes_keep_order() {
        let source = extract_sourcefile_includes(
            b"#include \"first.h\"\n#include \"second.h\"\n",
            &Vec::new(),
        );
        assert!(source.iter().all(|item| matches!(item, ExtractIncludeItem::Includes(_))));
        let mut defines: MacroDefines = std::collections::HashMap::new();
        let mut includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&source, &mut defines, &Vec::new(), |path, _| includes.push(path.to_string()));
        assert_eq!(includes, ["first.h", "second.h"]);
    }

    #[test]
    fn test_strip_discards_condition_groups_without_dependency_effects() {
        let content = b"#if UNUSED\n#pragma message(ignored)\n#if NESTED\n#pragma warning(disable: 1)\n#endif\n#else\n#pragma message(also_ignored)\n#endif\n#include \"needed.h\"\n";
        let items = extract_sourcefile_includes(content, &Vec::new());
        assert_eq!(items, [ExtractIncludeItem::Includes("needed.h".to_string())]);
    }

    #[test]
    fn test_extract_keeps_nested_conditions_around_includes() {
        let content = b"#if OUTER\n#if UNUSED\n#pragma message(ignored)\n#endif\n#if INNER\n#include \"nested.h\"\n#endif\n#else\n#include \"other.h\"\n#endif\n";
        let items = extract_sourcefile_includes(content, &Vec::new());
        assert!(!items.iter().any(|item| matches!(item, ExtractIncludeItem::Define(line) if line.contains("UNUSED"))));
        let mut off: MacroDefines = std::collections::HashMap::new();
        let mut on: MacroDefines = std::collections::HashMap::from([
            ("OUTER".to_string(), MacroDef::Object(Some("1".to_string()))),
            ("INNER".to_string(), MacroDef::Object(Some("1".to_string()))),
        ]);
        let mut off_includes = Vec::new();
        let mut on_includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut off, &Vec::new(), |path, _| off_includes.push(path.to_string()));
        parser_sourcefile_dependency_visit_extracted(&items, &mut on, &Vec::new(), |path, _| on_includes.push(path.to_string()));
        assert_eq!(off_includes, ["other.h"]);
        assert_eq!(on_includes, ["nested.h"]);
    }

    #[test]
    fn test_extract_stores_each_conditional_group_as_one_item() {
        let content = b"#define FEATURE 1\n#if FEATURE\n#include \"set.h\"\n#if FROM_SET\n#include \"next.h\"\n#endif\n#else\n#include \"other.h\"\n#endif\n#include \"tail.h\"\n";
        let items = extract_sourcefile_includes(content, &Vec::new());
        assert_eq!(items.len(), 3);
        assert_eq!(items[0], ExtractIncludeItem::Define("#define FEATURE 1".to_string()));
        assert!(matches!(&items[1], ExtractIncludeItem::Define(group)
            if group.starts_with("#if FEATURE\n") && group.ends_with("#endif") && group.contains("#if FROM_SET\n")));
        assert_eq!(items[2], ExtractIncludeItem::Includes("tail.h".to_string()));

        let mut defines: MacroDefines = std::collections::HashMap::new();
        let mut included = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut defines, &Vec::new(), |path, defines| {
            included.push(path.to_string());
            if path == "set.h" {
                defines.insert("FROM_SET".to_string(), MacroDef::Object(Some("1".to_string())));
            }
        });
        assert_eq!(included, ["set.h", "next.h", "tail.h"]);
    }

    #[test]
    fn test_extract_conditions_select_one_branch_for_each_macro_state() {
        let items = extract_sourcefile_includes(
            b"#if A && !B || C\n#include \"first.h\"\n#elif D\n#include \"second.h\"\n#else\n#include \"fallback.h\"\n#endif\n#include \"after.h\"\n",
            &Vec::new(),
        );
        for (macros, expected) in [
            ([("A", "1"), ("D", "1")].as_slice(), ["first.h", "after.h"]),
            ([("A", "1"), ("B", "1"), ("D", "1")].as_slice(), ["second.h", "after.h"]),
            ([].as_slice(), ["fallback.h", "after.h"]),
        ] {
            let mut defines: MacroDefines = macros.iter().map(|(name, value)| {
                (name.to_string(), MacroDef::Object(Some(value.to_string())))
            }).collect();
            let mut includes = Vec::new();
            parser_sourcefile_dependency_visit_extracted(&items, &mut defines, &Vec::new(), |path, _| includes.push(path.to_string()));
            assert_eq!(includes, expected);
        }
    }

    #[test]
    fn test_extract_keeps_macro_changes_for_later_files() {
        let content = b"#if FLAG\n#define SHARED 1\n#else\n#undef SHARED\n#endif\n";
        let items = extract_sourcefile_includes(content, &Vec::new());
        let mut defines: MacroDefines = std::collections::HashMap::from([
            ("FLAG".to_string(), MacroDef::Object(Some("1".to_string()))),
        ]);
        parser_sourcefile_dependency_visit_extracted(&items, &mut defines, &Vec::new(), |_, _| {});
        assert_eq!(defines.get("SHARED"), Some(&MacroDef::Object(Some("1".to_string()))));
    }

    #[test]
    fn test_extract_source_ignores_incomplete_include_in_inactive_branch() {
        let content = b"#if 0\n#include \"\n#endif\n#include \"valid.h\"\n";
        let include_dirs = Vec::new();
        let items = extract_sourcefile_includes(content, &include_dirs);
        let mut defines: MacroDefines = std::collections::HashMap::new();
        let mut includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut defines, &include_dirs, |path, _| includes.push(path.to_string()));
        assert_eq!(includes, ["valid.h"]);
    }

    #[test]
    fn test_extract_source_ignores_quotes_in_include_comments() {
        let content = b"#include \"valid.h\" // \"comment\"\n#include <system.h> // >\n";
        let include_dirs = Vec::new();
        let items = extract_sourcefile_includes(content, &include_dirs);
        let mut defines: MacroDefines = std::collections::HashMap::new();
        let mut includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut defines, &include_dirs, |path, _| includes.push(path.to_string()));
        assert_eq!(includes, ["valid.h", "system.h"]);
    }

    #[test]
    fn test_extract_top_level_include_guard_exposes_unconditional_includes() {
        let content = b"#ifndef MY_GUARD_H\n#define MY_GUARD_H\n#include \"a.h\"\n#ifdef FLAG\n#include \"b.h\"\n#endif\n#include \"c.h\"\n#endif // MY_GUARD_H\n";
        let include_dirs = Vec::new();
        let items = extract_sourcefile_includes(content, &include_dirs);
        assert_eq!(items, vec![
            ExtractIncludeItem::Includes("a.h".to_string()),
            ExtractIncludeItem::Define("#ifdef FLAG\n#include \"b.h\"\n#endif".to_string()),
            ExtractIncludeItem::Includes("c.h".to_string()),
        ]);

        let mut defines: MacroDefines = std::collections::HashMap::new();
        let mut visited = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut defines, &include_dirs, |p, _| visited.push(p.to_string()));
        assert_eq!(visited, ["a.h", "c.h"]);
        assert!(!defines.contains_key("MY_GUARD_H"));
    }

    #[test]
    fn test_utf8_bom_on_first_line_is_parsed() {
        let content = b"\xEF\xBB\xBF#include \"bom_header.h\"\n#include \"second.h\"\n";
        let include_dirs = Vec::new();
        let items = extract_sourcefile_includes(content, &include_dirs);
        assert_eq!(items, vec![
            ExtractIncludeItem::Includes("bom_header.h".to_string()),
            ExtractIncludeItem::Includes("second.h".to_string()),
        ]);
        let raw = parser_sourcefile_dependency(
            content,
            std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())),
            &include_dirs,
        );
        assert_eq!(raw, ["bom_header.h", "second.h"]);
    }

    #[test]
    fn test_parser_sourcefile_dependency() {
        let content = b"// This is a comment\n#include <stdio.h>\n#include \"myheader.h\"\nint main() { return 0; }";
        let dependencies = parser_sourcefile_dependency(content, std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.contains(&"stdio.h".to_string()), true);
        assert_eq!(dependencies.contains(&"myheader.h".to_string()), true);
    }

    #[test]
    fn test_parser_sourcefile_dependency_with_condition() {
        let content = r#"
        // This is a comment
        #include <stdio.h>
        #include "myheader.h"
        #ifdef YES
        #include "conditional.h"
        #endif
        int main() { 
            return 0; 
        }"#;
        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 2);
        assert_eq!(dependencies.contains(&"stdio.h".to_string()), true);
        assert_eq!(dependencies.contains(&"myheader.h".to_string()), true);

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("YES".to_string(), MacroDef::Object(Some("1".to_string())))]))), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 3);
        assert_eq!(dependencies.contains(&"stdio.h".to_string()), true);
        assert_eq!(dependencies.contains(&"myheader.h".to_string()), true);
        assert_eq!(dependencies.contains(&"conditional.h".to_string()), true);

        let content = r#"
        #include <stdio.h>
        #include "myheader.h"
        \n
        #define YES
        #ifdef YES
        #include "conditional.h"
        #endif
        \n
        #undef YES
        \n
        #ifdef YES
        #include "conditional_second.h"
        #endif
        \n
        int main() {
            return 0;
        }"#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 3);
        assert_eq!(dependencies.contains(&"stdio.h".to_string()), true);
        assert_eq!(dependencies.contains(&"myheader.h".to_string()), true);
        assert_eq!(dependencies.contains(&"conditional.h".to_string()), true);
    }

    #[test]
    fn test_parser_sourcefile_dependency_with_ifelse() {

        let content = r#"
        #if defined(Win) && !defined(Linux)
        #  include "tps/dirent.h"
        #  include "tps/dirent.c"
        #else
        #  include <sys/types.h>
        #  include <dirent.h>
        #  include <unistd.h>
        #endif"#;        

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 3);
        assert_eq!(dependencies.contains(&"sys/types.h".to_string()), true);
        assert_eq!(dependencies.contains(&"dirent.h".to_string()), true);
        assert_eq!(dependencies.contains(&"unistd.h".to_string()), true);

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("Win".to_string(), MacroDef::Object(None))]))), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 2);
        assert_eq!(dependencies.contains(&"tps/dirent.h".to_string()), true);
        assert_eq!(dependencies.contains(&"tps/dirent.c".to_string()), true);
    }

    #[test]
    fn test_parser_sourcefile_dependency_with_elif() {
        let content = r#"
        #if defined(HAVE_STDINT_H)
        #  include <stdint.h>
        #elif defined(HAVE_INTTYPES_H)
        #  include <inttypes.h>
        #elif defined(HAVE_SYS_TYPES_H)
        #  include <sys/types.h>
        #endif"#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 0);

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("HAVE_STDINT_H".to_string(), MacroDef::Object(None))]))), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);
        assert_eq!(dependencies.contains(&"stdint.h".to_string()), true);

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("HAVE_INTTYPES_H".to_string(), MacroDef::Object(None))]))), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);
        assert_eq!(dependencies.contains(&"inttypes.h".to_string()), true);

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("HAVE_SYS_TYPES_H".to_string(), MacroDef::Object(None))]))), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);
        assert_eq!(dependencies.contains(&"sys/types.h".to_string()), true);
    }
    #[test]
    fn test_parser_sourcefile_dependency_with_multi_level_nesting() {

        let content = r#"
        #if defined(LINUX) || defined(ANDROID)
        # if defined(__LP64__)
        #  include <time.h>
        # else
        #  include <time64.h>
        # endif
        #endif"#;        

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new()); 
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 0);

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("LINUX".to_string(), MacroDef::Object(None))]))), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);
        assert_eq!(dependencies.contains(&"time64.h".to_string()), true);

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("LINUX".to_string(), MacroDef::Object(None)), ("__LP64__".to_string(), MacroDef::Object(None))]))), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);
        assert_eq!(dependencies.contains(&"time.h".to_string()), true);
    }

    #[test]
    fn test_parser_sourcefile_dependency_with_comment() {

        let content = r#"
        #include <stdio.h> /*comment*/
        #include "myheader.h" /*comment*/"#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 2);
        assert_eq!(dependencies.contains(&"stdio.h".to_string()), true);

        let content = r#"
        #include <stdio.h> //comment
        #include "myheader.h" //comment"#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 2);
        assert_eq!(dependencies.contains(&"stdio.h".to_string()), true);

        let content = r#"
        //#include <stdio.h>
        #include "myheader.h""#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);

        let content = r#"
        /*
        #include <stdio.h>
        */
        #include "myheader.h""#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);

        let content = r#"
        /*#include <stdio.h>*/
        #include "myheader.h""#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);

        let content = r#"
        /*
        //#include <stdio.h>
        */
        #include "myheader.h""#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);

        let content = r#"
        /*
            /*
        #include <stdio.h>
            */
        */
        #include "myheader.h""#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);
    }

    #[test]
    fn test_parser_sourcefile_dependency_with_relative_path() {
        
        let content = r#"
        #include "./types.h"
        #include "myheader.h""#;

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 2);
    }

    #[test]
    fn test_parser_sourcefile_dependency_with_define_value() {
        let content = r#"
        #include <stdio.h>
        #include "myheader.h"
        #define YES OKK
        #if YES == OK
            #include "conditional.h"
        #elif YES == OKK
            #include "conditional_second.h"
        #else
        \n
        #endif

        #endif
        int main() {
            return 0; 
        }"#;
        let dependencies = parser_sourcefile_dependency(content.as_bytes(), std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new())), &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 3);

        let content = r#"
            #ifdef __STDC_VERSION__
            #  ifndef STDC
            #    define STDC
            #  endif
            #  if __STDC_VERSION__ >= 199901L
            #    ifndef STDC99
            #      define STDC99
            #    endif
            #  endif
            #endif

            #if defined(GEN) || !defined(STDC)
            #else
            #  include "trees.h"
            #endif
        "#;

        let compiler_predefined: &[(&str, Option<&str>)] = &[
            ("_WIN32", None), ("_WIN64", None),
            ("_M_X64", Some("100")), ("_M_AMD64", Some("100")),
            ("_MSC_VER", Some("1944")), ("_MSC_FULL_VER", Some("194435219")),
            ("_MSC_BUILD", None), ("_MSVC_LANG", Some("201402L")),
            ("__cplusplus", Some("201402L")), ("_MT", None), ("_DEBUG", None),
            ("_INTEGRAL_MAX_BITS", Some("64")),
            ("__STDC_HOSTED__", None), ("__STDC_VERSION__", Some("201710L")),
            ("_WCHAR_T_DEFINED", None), ("_NATIVE_WCHAR_T_DEFINED", None),
        ];
        let defines = std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()));

        for &(k, v) in compiler_predefined {
            defines.write().unwrap().insert(k.to_string(), MacroDef::Object(v.map(|s| s.to_string())));
        }
        let dependencies = parser_sourcefile_dependency(content.as_bytes(), defines, &std::vec::Vec::new());
        println!("{:?}", &dependencies);
        assert_eq!(dependencies.len(), 1);
    }

    #[test]
    fn test_parser_sourcefile_dependency_with_include_define() {
        let content = r#"
            #include SOME_HEADER_FILE
        "#;

        let defines = std::sync::Arc::new(std::sync::RwLock::new(std::collections::HashMap::from([("SOME_HEADER_FILE".to_string(), MacroDef::Object(Some("myheader.h".to_string())))])));

        let include_dirs = &std::vec::Vec::new();

        let dependencies = parser_sourcefile_dependency(content.as_bytes(), defines, include_dirs);
        println!("{:?}", &dependencies);
    }
    //TODO: 
    //#if __has_include(<version>)
    //#  include <version>
    //#endif

    #[test]
    fn query_include_dir_test() {
        let now = std::time::Instant::now();
        let _ = query_include_dir(&vec![std::path::PathBuf::from("D:\\Webex")]);
        println!("query_include_dir_test: {:?}", now.elapsed());
    }

    #[test]
    fn query_include_dir_ignore_test() {
        let now = std::time::Instant::now();
        query_include_dir_ignore(&std::path::PathBuf::from("D:\\WorkSpace\\OpenSource\\ZLMediaKit"));
        println!("query_include_dir_ignore_test: {:?}", now.elapsed());
    }
    /*
    #ifndef KDEITEMMODELS_EXPORT_H
    #define KDEITEMMODELS_EXPORT_H

    #include <QtCore/qglobal.h>

    #ifdef KITEMMODELS_STATICLIB
    #  undef KITEMMMODELS_SHAREDLIB
    #  define KITEMMODELS_EXPORT
    #else
    #  ifdef MAKE_KITEMMODELS_LIB
    #    define KITEMMODELS_EXPORT Q_DECL_EXPORT
    #  else
    #    define KITEMMODELS_EXPORT Q_DECL_IMPORT
    #  endif
    #endif

    #endif
    */

    #[test]
    fn test_prefetch_only_unconditional_includes_without_prelocking_cache() {
        let includes: ExtractedDependencyCode = std::sync::Arc::new(dashmap::DashMap::new());
        let items = vec![
            ExtractIncludeItem::Includes("dir/first.h".to_string()),
            ExtractIncludeItem::Define("#if FEATURE\n#include \"conditional.h\"\n#endif".to_string()),
            ExtractIncludeItem::Includes("second.h".to_string()),
        ];
        // Set active_workers == max_helpers so no background worker steals items before assertions.
        let session = PrefetchSession::new(
            std::sync::Arc::new(Vec::new()),
            includes.clone(),
            std::sync::Arc::new(dashmap::DashSet::new()),
            None,
            1,
        );
        session.active_workers.store(1, std::sync::atomic::Ordering::Release);
        session.enqueue_unconditional(&items);

        assert_eq!(session.pop_pending().as_deref(), Some("dir\\first.h"));
        assert_eq!(session.pop_pending().as_deref(), Some("second.h"));
        assert!(session.pop_pending().is_none());
        // Lazy CAS invariant: enqueueing does NOT pre-populate or lock `includes`!
        assert!(includes.is_empty());
    }

    #[test]
    fn test_include_dirs_with_parent_prefers_current_header_directory() {
        let parent = std::path::PathBuf::from("project").join("sub");
        let path = parent.join("header.h");
        let fixed = vec![std::path::PathBuf::from("project"), parent.clone(), std::path::PathBuf::from("sdk")];
        let search = include_dirs_with_parent(&path, &fixed);
        assert_eq!(
            search.iter_quote().collect::<Vec<_>>(),
            vec![parent.as_path(), std::path::Path::new("project"), std::path::Path::new("sdk")],
        );
        assert_eq!(
            search.iter_angle().collect::<Vec<_>>(),
            vec![std::path::Path::new("project"), parent.as_path(), std::path::Path::new("sdk")],
        );

        let already_first = vec![parent.clone(), std::path::PathBuf::from("sdk")];
        let search_first = include_dirs_with_parent(&path, &already_first);
        assert!(search_first.parent.is_none());
        assert_eq!(
            search_first.iter_quote().collect::<Vec<_>>(),
            vec![parent.as_path(), std::path::Path::new("sdk")],
        );
    }

    #[test]
    fn test_strip_include_cache_waits_for_one_initializer() {
        let cache: ExtractedDependencyCode = std::sync::Arc::new(dashmap::DashMap::new());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let initializations = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut threads = Vec::new();
        for _ in 0..8 {
            let cache = cache.clone();
            let barrier = barrier.clone();
            let initializations = initializations.clone();
            threads.push(std::thread::spawn(move || {
                barrier.wait();
                let slot = get_or_insert_header_slot("shared.h", &cache);
                if slot.try_claim() {
                    initializations.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    slot.finish_ok(extract_sourcefile_includes(b"#define SHARED\n", &Vec::new()));
                } else {
                    assert!(slot.wait_ready(|| false));
                }
                assert_eq!(slot.items(), Some([ExtractIncludeItem::Define("#define SHARED".to_string())].as_slice()));
            }));
        }
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(initializations.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn test_waiter_rejects_removed_cache_entry_after_read_failure() {
        let dependency: ExtractedDependencyCode = std::sync::Arc::new(dashmap::DashMap::new());
        let slot = get_or_insert_header_slot("missing.h", &dependency);
        assert!(slot.try_claim());
        let (ready, received) = std::sync::mpsc::channel();
        let cache_for_reader = dependency.clone();
        let reader = std::thread::spawn(move || {
            let waiter_slot = get_or_insert_header_slot("missing.h", &cache_for_reader);
            assert!(!waiter_slot.try_claim());
            ready.send(()).unwrap();
            waiter_slot.wait_ready(|| false)
        });
        received.recv().unwrap();
        dependency.remove("missing.h");
        slot.finish_err();
        assert!(!reader.join().unwrap());
        assert!(!dependency.contains_key("missing.h"));
    }

    #[test]
    fn test_failed_source_send_does_not_mark_file_as_sent() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let source = std::env::temp_dir().join(format!("crew-send-{}-{unique}.cpp", std::process::id()));
        std::fs::write(&source, b"#define PRESENT\n").unwrap();
        let mut defines: MacroDefines = std::collections::HashMap::new();
        let sent = std::sync::Arc::new(dashmap::DashSet::new());
        let dependency: ExtractedDependencyCode = std::sync::Arc::new(dashmap::DashMap::new());
        let (stream, receiver) = tokio::sync::mpsc::channel(1);
        drop(receiver);
        parser_sourcefile_with_macro_definition(
            source.to_str().unwrap(), &mut defines, &Vec::new(),
            &std::sync::Arc::new(String::new()), &std::sync::Arc::new(String::new()),
            &sent, &dependency, &stream,
            &mut std::collections::HashSet::new(),
        );
        assert!(sent.is_empty());
        assert!(defines.contains_key("PRESENT"));
        std::fs::remove_file(source).unwrap();
    }

    #[test]
    fn test_pragma_once_skips_repeated_header_after_macro_changes() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("crew-pragma-once-{}-{unique}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let source = dir.join("source.cpp");
        let header = dir.join("once.h");
        let unexpected = dir.join("unexpected.h");
        std::fs::write(&unexpected, b"").unwrap();
        std::fs::write(&header, format!(
            "#pragma once\n#ifdef INCLUDED\n#include \"{}\"\n#endif\n#define INCLUDED\n",
            unexpected.display(),
        )).unwrap();
        std::fs::write(&source, format!(
            "#include \"{}\"\n#include \"{}\"\n",
            header.display(), header.display(),
        )).unwrap();

        let mut defines: MacroDefines = std::collections::HashMap::new();
        let sent = std::sync::Arc::new(dashmap::DashSet::new());
        let dependency: ExtractedDependencyCode = std::sync::Arc::new(dashmap::DashMap::new());
        let (stream, mut receiver) = tokio::sync::mpsc::channel(8);
        parser_sourcefile_with_macro_definition(
            source.to_str().unwrap(), &mut defines, &Vec::new(),
            &std::sync::Arc::new(String::new()), &std::sync::Arc::new(String::new()),
            &sent, &dependency, &stream,
            &mut std::collections::HashSet::new(),
        );
        drop(stream);
        let mut paths = Vec::new();
        while let Ok(archive) = receiver.try_recv() { paths.push(archive.path); }
        assert_eq!(paths.len(), 2);
        assert!(!paths.contains(&unexpected.to_string_lossy().replace('/', "\\")));
        assert!(defines.contains_key("INCLUDED"));

        std::fs::remove_file(source).unwrap();
        std::fs::remove_file(header).unwrap();
        std::fs::remove_file(unexpected).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn test_backslash_line_continuation_in_extract_and_parse() {
        let content = b"#define MULTI_VAL \\\r\n    1 + \\\n    2\n#if defined(ENABLE_A) \\\n    && (MULTI_VAL == 3)\n#include \"continued_yes.h\"\n#else\n#include \"continued_no.h\"\n#endif\n";
        let include_dirs = Vec::new();
        let items = extract_sourcefile_includes(content, &include_dirs);

        let mut off: MacroDefines = std::collections::HashMap::new();
        let mut off_includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut off, &include_dirs, |p, _| off_includes.push(p.to_string()));
        assert_eq!(off_includes, ["continued_no.h"]);

        let mut on: MacroDefines = std::collections::HashMap::from([
            ("ENABLE_A".to_string(), MacroDef::Object(Some("1".to_string()))),
        ]);
        let mut on_includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut on, &include_dirs, |p, _| on_includes.push(p.to_string()));
        assert_eq!(on_includes, ["continued_yes.h"]);
        assert_eq!(on.get("MULTI_VAL"), Some(&MacroDef::Object(Some("1 +     2".to_string()))));
    }

    #[test]
    fn test_function_like_macros_boost_workaround() {
        let content = br#"
        #ifndef __BORLANDC__
        #define __BORLANDC___WORKAROUND_GUARD 1
        #else
        #define __BORLANDC___WORKAROUND_GUARD 0
        #endif
        #ifndef __SUNPRO_CC
        #define __SUNPRO_CC_WORKAROUND_GUARD 1
        #else
        #define __SUNPRO_CC_WORKAROUND_GUARD 0
        #endif
        #define BOOST_WORKAROUND(symbol, test)                \
            ((symbol ## _WORKAROUND_GUARD + 0 == 0) &&     \
            (symbol != 0) && (1 % (( (symbol test) ) + 1)))
        #define BOOST_TESTED_AT(value) != ((value)-(value))

        #if BOOST_WORKAROUND(__BORLANDC__, BOOST_TESTED_AT(0x582)) \
            || BOOST_WORKAROUND(__SUNPRO_CC, BOOST_TESTED_AT(0x590))
        # define BOOST_ASIO_ENABLE_ARRAY_BUFFER_WORKAROUND
        #endif

        #if defined(BOOST_ASIO_ENABLE_ARRAY_BUFFER_WORKAROUND)
        # include <boost/asio/detail/type_traits.hpp>
        #endif
        "#;
        let include_dirs = Vec::new();
        let items = extract_sourcefile_includes(content, &include_dirs);

        // On MSVC (neither __BORLANDC__ nor __SUNPRO_CC is defined), type_traits.hpp must NOT be included.
        let mut msvc_defines: MacroDefines = std::collections::HashMap::from([
            ("_MSC_VER".to_string(), MacroDef::Object(Some("1944".to_string()))),
        ]);
        let mut msvc_includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut msvc_defines, &include_dirs, |p, _| msvc_includes.push(p.to_string()));
        assert!(msvc_includes.is_empty(), "expected no includes on MSVC, got {:?}", msvc_includes);

        // When __BORLANDC__ is defined as 0x580, BOOST_WORKAROUND(__BORLANDC__, BOOST_TESTED_AT(0x582)) is true.
        let mut borland_defines: MacroDefines = std::collections::HashMap::from([
            ("__BORLANDC__".to_string(), MacroDef::Object(Some("0x580".to_string()))),
        ]);
        let mut borland_includes = Vec::new();
        parser_sourcefile_dependency_visit_extracted(&items, &mut borland_defines, &include_dirs, |p, _| borland_includes.push(p.to_string()));
        assert_eq!(borland_includes, ["boost/asio/detail/type_traits.hpp"]);
    }

    #[test]
    fn test_derive_msc_ver_from_toolset_version() {
        assert_eq!(
            ProcessorDefines::derive_msc_ver("14.44.35207"),
            Some(("1944".to_string(), "194435207".to_string()))
        );
        assert_eq!(
            ProcessorDefines::derive_msc_ver("14.37.32822"),
            Some(("1937".to_string(), "193732822".to_string()))
        );
        assert_eq!(
            ProcessorDefines::derive_msc_ver("14.0.24215"),
            Some(("1900".to_string(), "190024215".to_string()))
        );
        assert_eq!(
            ProcessorDefines::derive_msc_ver("14.44"),
            Some(("1944".to_string(), "194400000".to_string()))
        );
        assert_eq!(
            ProcessorDefines::derive_msc_ver("19.44.35219"),
            Some(("1944".to_string(), "194435219".to_string()))
        );
        assert_eq!(ProcessorDefines::derive_msc_ver("invalid"), None);

        let defs = ProcessorDefines::msvc_version("14.44.35207");
        let map = &defs.macros;
        assert_eq!(map.get("_MSC_VER"), Some(&MacroDef::Object(Some("1944".to_string()))));
        assert_eq!(map.get("_MSC_FULL_VER"), Some(&MacroDef::Object(Some("194435207".to_string()))));
    }

    #[test]
    fn test_processor_defines_std() {
        for (input, key, expected) in [
            ("/std:c++14", "_MSVC_LANG", "201402L"),
            ("/std:c++17", "_MSVC_LANG", "201703L"),
            ("/std:C++20", "_MSVC_LANG", "202002L"),
            ("/std:c++latest", "_MSVC_LANG", "202400L"),
            ("c++17", "_MSVC_LANG", "201703L"),
            ("-std:c11", "__STDC_VERSION__", "201112L"),
            ("/std:c17", "__STDC_VERSION__", "201710L"),
            ("/std:clatest", "__STDC_VERSION__", "202312L"),
        ] {
            let defs = ProcessorDefines::std(input);
            let map = &defs.macros;
            assert_eq!(map.len(), 1, "input: {input}");
            assert_eq!(
                map.get(key),
                Some(&MacroDef::Object(Some(expected.to_string()))),
                "input: {input}"
            );
        }

        assert!(ProcessorDefines::std("").macros.is_empty());
        assert!(ProcessorDefines::std("/std:unknown").macros.is_empty());
    }

}
