use std::collections::HashMap;

use crate::compiler::dependency::MacroDef;

#[derive(Clone, Debug)]
struct Token {
    text: String,
    space: bool,
    hidden: Option<Box<Vec<String>>>,
}

impl Token {
    fn new(text: &str, space: bool) -> Self {
        Self {
            text: text.to_string(),
            space,
            hidden: None,
        }
    }

    fn is_ident(&self) -> bool {
        let b = self.text.as_bytes();
        !b.is_empty()
            && (b[0].is_ascii_alphabetic() || b[0] == b'_')
            && b[1..].iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_')
    }

    fn is_hidden(&self, name: &str) -> bool {
        self.hidden
            .as_deref()
            .is_some_and(|list| list.iter().any(|h| h == name))
    }

    fn add_hidden(&mut self, name: &str) {
        let list = self.hidden.get_or_insert_with(|| Box::new(Vec::with_capacity(2)));
        if !list.iter().any(|h| h == name) {
            list.push(name.to_string());
        }
    }

    fn extend_hidden(&mut self, names: &[String]) {
        if names.is_empty() {
            return;
        }
        let list = self
            .hidden
            .get_or_insert_with(|| Box::new(Vec::with_capacity(names.len() + 1)));
        for name in names {
            if !list.iter().any(|h| h == name) {
                list.push(name.clone());
            }
        }
    }
}

fn intersect_hidden(a: &Option<Box<Vec<String>>>, b: &Option<Box<Vec<String>>>) -> Vec<String> {
    let (Some(a), Some(b)) = (a.as_deref(), b.as_deref()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in a {
        if b.iter().any(|x| x == item) {
            out.push(item.clone());
        }
    }
    out
}

fn literal_end(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let b0 = bytes[start];
    if !matches!(b0, b'"' | b'\'' | b'R' | b'L' | b'u' | b'U') {
        return None;
    }
    let rest = &s[start..];
    if b0 != b'"' && b0 != b'\'' {
        for prefix in ["u8R\"", "uR\"", "UR\"", "LR\"", "R\""] {
            if rest.starts_with(prefix) {
                let delimiter_start = start + prefix.len();
                let open = s[delimiter_start..].find('(')? + delimiter_start;
                let delimiter = &s[delimiter_start..open];
                if delimiter.len() > 16
                    || delimiter
                        .bytes()
                        .any(|b| b.is_ascii_whitespace() || matches!(b, b')' | b'\\'))
                {
                    return None;
                }
                let closing = format!("){}\"", delimiter);
                return s[open + 1..]
                    .find(&closing)
                    .map(|p| open + 1 + p + closing.len());
            }
        }
    }
    let prefix_len = if b0 == b'"' || b0 == b'\'' {
        1
    } else if rest.starts_with("u8\"") || rest.starts_with("u8'") {
        3
    } else if bytes.len() > start + 1
        && matches!(b0, b'u' | b'U' | b'L')
        && matches!(bytes[start + 1], b'"' | b'\'')
    {
        2
    } else {
        return None;
    };
    let quote = bytes[start + prefix_len - 1];
    let mut end = start + prefix_len;
    while end < bytes.len() {
        if bytes[end] == b'\\' && end + 1 < bytes.len() {
            end += 2;
        } else if bytes[end] == quote {
            return Some(end + 1);
        } else {
            end += 1;
        }
    }
    Some(end)
}

fn punct_len(b: &[u8], i: usize) -> Option<usize> {
    let len = b.len();
    let c0 = b[i];
    if i + 1 >= len {
        return None;
    }
    let c1 = b[i + 1];
    match (c0, c1) {
        (b'.', b'.') if i + 2 < len && b[i + 2] == b'.' => Some(3),
        (b'<', b'<') | (b'>', b'>') if i + 2 < len && b[i + 2] == b'=' => Some(3),
        (b'-', b'>') if i + 2 < len && b[i + 2] == b'*' => Some(3),
        (b'#', b'#')
        | (b'&', b'&')
        | (b'|', b'|')
        | (b'=', b'=')
        | (b'!', b'=')
        | (b'<', b'=')
        | (b'>', b'=')
        | (b'<', b'<')
        | (b'>', b'>')
        | (b'+', b'+')
        | (b'-', b'-')
        | (b'-', b'>')
        | (b'+', b'=')
        | (b'-', b'=')
        | (b'*', b'=')
        | (b'/', b'=')
        | (b'%', b'=')
        | (b'&', b'=')
        | (b'|', b'=')
        | (b'^', b'=')
        | (b':', b':')
        | (b'.', b'*') => Some(2),
        _ => None,
    }
}

fn tokenize(s: &str) -> Vec<Token> {
    let b = s.as_bytes();
    let len = b.len();
    let mut tokens: Vec<Token> = Vec::with_capacity((len / 4).max(4));
    let mut i = 0;
    let mut space = false;
    while i < len {
        if b[i].is_ascii_whitespace() {
            space = true;
            i += 1;
            continue;
        }
        let start = i;
        if b[i] == b'<'
            && tokens.len() >= 2
            && tokens[tokens.len() - 2].text == "__has_include"
            && tokens[tokens.len() - 1].text == "("
        {
            i += 1;
            while i < len && b[i] != b'>' {
                i += 1;
            }
            if i < len {
                i += 1;
            }
        } else if let Some(end) = literal_end(s, i) {
            i = end;
        } else if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            i += 1;
            while i < len && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
        } else if b[i].is_ascii_digit() || (b[i] == b'.' && i + 1 < len && b[i + 1].is_ascii_digit())
        {
            i += 1;
            while i < len {
                if b[i].is_ascii_alphanumeric()
                    || matches!(b[i], b'_' | b'.')
                    || (matches!(b[i], b'+' | b'-')
                        && matches!(b[i - 1], b'e' | b'E' | b'p' | b'P'))
                {
                    i += 1;
                } else {
                    break;
                }
            }
        } else if let Some(plen) = punct_len(b, i) {
            i += plen;
        } else if b[i].is_ascii() {
            i += 1;
        } else {
            i += s[i..].chars().next().unwrap().len_utf8();
        }
        tokens.push(Token::new(&s[start..i], space));
        space = false;
    }
    tokens
}

fn is_ident_or_num_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn needs_space_between(prev: &str, next: &str) -> bool {
    let pb = prev.as_bytes();
    let nb = next.as_bytes();
    if pb.is_empty() || nb.is_empty() {
        return false;
    }
    let p_last = pb[pb.len() - 1];
    let n_first = nb[0];

    // Prevent identifier/number concatenation (e.g. `foo` + `bar`, `1` + `2`, `.1` + `2`).
    if is_ident_or_num_char(p_last) && is_ident_or_num_char(n_first) {
        return true;
    }
    // Prevent pp-number absorption with `.` or exponent `+`/`-`.
    if (pb[0].is_ascii_digit() || (pb[0] == b'.' && pb.len() > 1 && pb[1].is_ascii_digit()))
        && (n_first == b'.'
            || (matches!(n_first, b'+' | b'-') && matches!(p_last, b'e' | b'E' | b'p' | b'P')))
    {
        return true;
    }
    if prev == "." && n_first.is_ascii_digit() {
        return true;
    }
    // Prevent string/char literal prefix merging (e.g. `L` + `"x"`, `R` + `"..."`, `u8` + `R"..."`).
    if matches!(prev, "L" | "u" | "U" | "u8" | "R" | "LR" | "uR" | "UR" | "u8R")
        && (matches!(n_first, b'"' | b'\'') || next.starts_with("R\""))
    {
        return true;
    }
    // Prevent accidental comments `//` or `/*`.
    if prev == "/" && matches!(n_first, b'/' | b'*') {
        return true;
    }
    // Prevent punctuator merging into multi-character punctuators.
    match (prev, n_first) {
        ("#", b'#')
        | ("&", b'&' | b'=')
        | ("|", b'|' | b'=')
        | ("=", b'=')
        | ("!", b'=')
        | ("<", b'<' | b'=')
        | (">", b'>' | b'=')
        | ("+", b'+' | b'=')
        | ("-", b'-' | b'>' | b'=')
        | ("*", b'=')
        | ("/", b'=')
        | ("%", b'=')
        | ("^", b'=')
        | (":", b':')
        | (".", b'*')
        | ("<<", b'=')
        | (">>", b'=')
        | ("->", b'*') => true,
        (".", b'.') if next.starts_with("..") => true,
        _ => false,
    }
}

fn render(tokens: &[Token]) -> String {
    let cap: usize = tokens.iter().map(|t| t.text.len() + 1).sum();
    let mut out = String::with_capacity(cap);
    let mut previous: Option<&str> = None;
    for token in tokens {
        if token.text.is_empty() {
            continue;
        }
        if let Some(prev) = previous {
            if token.space || needs_space_between(prev, &token.text) {
                out.push(' ');
            }
        }
        out.push_str(&token.text);
        previous = Some(token.text.as_str());
    }
    out
}

fn arguments(tokens: &[Token], open: usize) -> Option<(Vec<Vec<Token>>, usize)> {
    let mut args = vec![Vec::new()];
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(open + 1) {
        match token.text.as_str() {
            "(" => depth += 1,
            ")" if depth == 0 => return Some((args, i)),
            ")" => depth -= 1,
            "," if depth == 0 => {
                args.push(Vec::new());
                continue;
            }
            _ => {}
        }
        args.last_mut().unwrap().push(token.clone());
    }
    None
}

fn stringify(tokens: &[Token]) -> String {
    let mut value = String::new();
    for (i, token) in tokens.iter().enumerate() {
        if i > 0 && token.space {
            value.push(' ');
        }
        for ch in token.text.chars() {
            if ch == '"' || ch == '\\' {
                value.push('\\');
            }
            value.push(ch);
        }
    }
    format!("\"{}\"", value)
}

fn parameter_index(params: &[String], name: &str) -> Option<usize> {
    params.iter().position(|p| {
        p == name
            || (p == "..." && name == "__VA_ARGS__")
            || (p.ends_with("...") && p.trim_end_matches("...").trim() == name)
    })
}

fn va_opt(body: Vec<Token>, has_arguments: bool) -> Vec<Token> {
    let mut result = Vec::with_capacity(body.len());
    let mut i = 0;
    while i < body.len() {
        if body[i].text == "__VA_OPT__" && i + 1 < body.len() && body[i + 1].text == "(" {
            if let Some((_, end)) = arguments(&body, i + 1) {
                if has_arguments {
                    let mut contents = va_opt(body[i + 2..end].to_vec(), has_arguments);
                    if let Some(first) = contents.first_mut() {
                        first.space |= body[i].space;
                    }
                    result.extend(contents);
                } else if (i > 0 && body[i - 1].text == "##")
                    || (end + 1 < body.len() && body[end + 1].text == "##")
                {
                    result.push(Token::new("", body[i].space));
                }
                i = end + 1;
                continue;
            }
            log::warn!("unterminated __VA_OPT__ in macro body");
        }
        result.push(body[i].clone());
        i += 1;
    }
    result
}

fn apply_token_paste(mut result: Vec<Token>, original_body: &str) -> Vec<Token> {
    let mut i = 0;
    while i < result.len() {
        if result[i].text != "##" {
            i += 1;
            continue;
        }
        if i == 0 || i + 1 >= result.len() {
            log::warn!("invalid token paste in macro body: {}", original_body);
            result.remove(i);
            continue;
        }
        let left = result[i - 1].clone();
        let right = result[i + 1].clone();
        let joined = format!("{}{}", left.text, right.text);
        let pasted = tokenize(&joined);
        if !joined.is_empty() && (pasted.len() != 1 || pasted[0].text != joined) {
            log::warn!("invalid macro token paste: {} ## {}", left.text, right.text);
        }
        let mut token = Token::new(&joined, left.space);
        let common = intersect_hidden(&left.hidden, &right.hidden);
        token.extend_hidden(&common);
        result.splice(i - 1..=i + 1, [token]);
        i = i.saturating_sub(1);
    }
    result.retain(|t| !t.text.is_empty());
    result
}

fn substitute_object(body: &str) -> Vec<Token> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    // Fast path: single simple identifier or integer token (e.g. `1`, `1944`, `0x580`, `FOO`).
    if trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return vec![Token::new(trimmed, false)];
    }
    let tokens = tokenize(trimmed);
    if trimmed.contains("##") {
        apply_token_paste(tokens, trimmed)
    } else {
        tokens
    }
}

fn substitute(
    body: &str,
    params: &[String],
    raw: &[Vec<Token>],
    expanded: &[Vec<Token>],
) -> Vec<Token> {
    let variadic = params.last().is_some_and(|p| p.ends_with("..."));
    let mut body_tokens = tokenize(body);
    if body.contains("__VA_OPT__") {
        body_tokens = va_opt(
            body_tokens,
            variadic && expanded.last().is_some_and(|tokens| !tokens.is_empty()),
        );
    }
    let has_paste = body.contains("##");
    let mut result = Vec::with_capacity(body_tokens.len());
    let mut i = 0;
    while i < body_tokens.len() {
        let token = &body_tokens[i];
        if token.text == "#" && i + 1 < body_tokens.len() {
            if let Some(index) = parameter_index(params, &body_tokens[i + 1].text) {
                result.push(Token::new(&stringify(&raw[index]), token.space));
                i += 2;
                continue;
            }
        }
        if let Some(index) = parameter_index(params, &token.text) {
            let paste = has_paste
                && ((i > 0 && body_tokens[i - 1].text == "##")
                    || (i + 1 < body_tokens.len() && body_tokens[i + 1].text == "##"));
            let mut value = if paste {
                raw[index].clone()
            } else {
                expanded[index].clone()
            };
            if value.is_empty() && paste {
                value.push(Token::new("", token.space));
            }
            if let Some(first) = value.first_mut() {
                first.space = token.space;
            }
            result.extend(value);
        } else {
            result.push(token.clone());
        }
        i += 1;
    }

    if has_paste {
        apply_token_paste(result, body)
    } else {
        result.retain(|t| !t.text.is_empty());
        result
    }
}

fn expand_tokens(
    mut tokens: Vec<Token>,
    defines: &HashMap<String, MacroDef>,
    depth: usize,
    expansions: &mut usize,
) -> Vec<Token> {
    if depth >= 256 {
        log::warn!("macro expansion nesting limit reached");
        return tokens;
    }
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].text == "defined" {
            i += 1;
            if i < tokens.len() && tokens[i].text == "(" {
                i += 1;
                if i < tokens.len() {
                    i += 1;
                }
                if i < tokens.len() && tokens[i].text == ")" {
                    i += 1;
                }
            } else if i < tokens.len() {
                i += 1;
            }
            continue;
        }
        if !tokens[i].is_ident() {
            i += 1;
            continue;
        }
        if tokens[i].is_hidden(&tokens[i].text) {
            i += 1;
            continue;
        }
        let Some(def) = defines.get(&tokens[i].text) else {
            i += 1;
            continue;
        };
        let name = tokens[i].text.clone();
        let (mut replacement, end) = match def {
            MacroDef::Object(value) => (substitute_object(value.as_deref().unwrap_or("1")), i),
            MacroDef::Function { params, body } => {
                if i + 1 >= tokens.len() || tokens[i + 1].text != "(" {
                    i += 1;
                    continue;
                }
                let Some((mut raw, end)) = arguments(&tokens, i + 1) else {
                    log::warn!("unterminated invocation of macro {}", name);
                    i += 1;
                    continue;
                };
                let variadic = params.last().is_some_and(|p| p.ends_with("..."));
                let fixed = params.len() - usize::from(variadic);
                if raw.len() == 1 && raw[0].is_empty() && fixed == 0 {
                    raw.clear();
                }
                if (!variadic && raw.len() != params.len()) || (variadic && raw.len() < fixed) {
                    log::warn!("wrong number of arguments for macro {}", name);
                    i = end + 1;
                    continue;
                }
                if variadic {
                    let tail = raw.split_off(fixed);
                    let mut joined = Vec::new();
                    for (n, arg) in tail.into_iter().enumerate() {
                        if n > 0 {
                            joined.push(Token::new(",", false));
                        }
                        joined.extend(arg);
                    }
                    raw.push(joined);
                }
                let expanded: Vec<_> = raw
                    .iter()
                    .map(|arg| expand_tokens(arg.clone(), defines, depth + 1, expansions))
                    .collect();
                (substitute(body, params, &raw, &expanded), end)
            }
        };
        *expansions += 1;
        if *expansions > 100_000 {
            log::warn!("macro expansion limit reached at {}", name);
            break;
        }
        let inherited: Vec<String> = if matches!(def, MacroDef::Function { .. }) {
            intersect_hidden(&tokens[i].hidden, &tokens[end].hidden)
        } else {
            tokens[i].hidden.as_deref().cloned().unwrap_or_default()
        };
        for token in &mut replacement {
            token.extend_hidden(&inherited);
            token.add_hidden(&name);
        }
        if let Some(first) = replacement.first_mut() {
            first.space |= tokens[i].space;
        }
        tokens.splice(i..=end, replacement);
    }
    tokens
}

fn has_expandable_macro(expr: &str, defines: &HashMap<String, MacroDef>) -> bool {
    if defines.is_empty() {
        return false;
    }
    let b = expr.as_bytes();
    let len = b.len();
    let mut i = 0;
    while i < len {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if matches!(c, b'"' | b'\'' | b'R' | b'L' | b'u' | b'U') {
            if let Some(end) = literal_end(expr, i) {
                i = end;
                continue;
            }
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            i += 1;
            while i < len && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if ident == "defined" {
                while i < len && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                let has_paren = i < len && b[i] == b'(';
                if has_paren {
                    i += 1;
                    while i < len && b[i].is_ascii_whitespace() {
                        i += 1;
                    }
                }
                if i < len && (b[i].is_ascii_alphabetic() || b[i] == b'_') {
                    i += 1;
                    while i < len && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                        i += 1;
                    }
                }
                if has_paren {
                    while i < len && b[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if i < len && b[i] == b')' {
                        i += 1;
                    }
                }
                continue;
            }
            if ident == "__has_include" {
                let mut j = i;
                while j < len && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && b[j] == b'(' {
                    j += 1;
                    while j < len && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < len && b[j] == b'<' {
                        j += 1;
                        while j < len && b[j] != b'>' {
                            j += 1;
                        }
                        if j < len {
                            j += 1;
                        }
                        i = j;
                        continue;
                    }
                }
                continue;
            }
            if defines.contains_key(ident) {
                return true;
            }
        } else if c.is_ascii_digit() {
            i += 1;
            while i < len && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    false
}

pub(super) fn expand(expr: &str, defines: &HashMap<String, MacroDef>) -> String {
    if !has_expandable_macro(expr, defines) {
        return expr.to_string();
    }
    render(&expand_tokens(tokenize(expr), defines, 0, &mut 0))
}
