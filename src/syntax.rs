use std::collections::HashSet;

use crate::diag::ErrorCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedDiagram {
    pub engine_source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub code: ErrorCode,
    pub line: usize,
    pub message: String,
}

fn error(code: ErrorCode, line: usize, message: impl Into<String>) -> SyntaxError {
    SyntaxError {
        code,
        line,
        message: message.into(),
    }
}

fn syntax(line: usize, message: impl Into<String>) -> SyntaxError {
    error(ErrorCode::Syntax, line, message)
}

fn unsupported(line: usize, kind: &str) -> SyntaxError {
    error(
        ErrorCode::Type,
        line,
        format!("unsupported diagram type: {kind}"),
    )
}

enum State {
    Flow(FlowState),
    Sequence(SequenceState),
    Class(ClassState),
}

#[derive(Default)]
struct FlowState {
    explicit: HashSet<String>,
    has_node: bool,
}

#[derive(Default)]
struct SequenceState {
    declared: HashSet<String>,
    declarations: usize,
    messages: usize,
    body_started: bool,
    blocks: Vec<(&'static str, usize)>,
}

#[derive(Default)]
struct ClassState {
    explicit: HashSet<String>,
    has_any: bool,
    body_line: Option<usize>,
}

pub fn validate_source(source: &str) -> Result<ValidatedDiagram, SyntaxError> {
    let mut state: Option<State> = None;
    let mut header_line = 0usize;
    for (index, line) in source.split('\n').enumerate() {
        let line_number = index + 1;
        let trimmed = trim_ws(line);
        if trimmed.starts_with("%%{") {
            return Err(syntax(
                line_number,
                "configuration directives are not supported",
            ));
        }
        if trimmed.is_empty() || trimmed.starts_with("%%") {
            continue;
        }
        if state.is_none() {
            header_line = line_number;
            state = Some(parse_header(trimmed, line_number)?);
        } else if let Some(current) = state.as_mut() {
            parse_body(current, trimmed, line_number)?;
        }
    }
    let Some(current) = state else {
        return Err(syntax(0, "empty diagram"));
    };
    finish_state(current, header_line)?;
    Ok(ValidatedDiagram {
        engine_source: normalized_engine_source(source),
    })
}

fn normalized_engine_source(source: &str) -> String {
    source
        .split('\n')
        .map(|line| {
            if trim_ws(line).starts_with("%%") {
                String::new()
            } else {
                line.replace('\t', " ")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_header(line: &str, line_number: usize) -> Result<State, SyntaxError> {
    let (keyword, rest) = split_word(line);
    match keyword {
        "flowchart" | "graph" => {
            if !matches!(rest, "TD" | "TB" | "BT" | "LR" | "RL") {
                return Err(syntax(
                    line_number,
                    "flowchart requires a direction: TD, TB, BT, LR, or RL",
                ));
            }
            Ok(State::Flow(FlowState::default()))
        }
        "sequenceDiagram" => {
            if !rest.is_empty() {
                return Err(syntax(
                    line_number,
                    "unexpected content after sequenceDiagram",
                ));
            }
            Ok(State::Sequence(SequenceState::default()))
        }
        "classDiagram" => {
            if !rest.is_empty() {
                return Err(syntax(line_number, "unexpected content after classDiagram"));
            }
            Ok(State::Class(ClassState::default()))
        }
        _ => Err(unsupported(line_number, keyword)),
    }
}

fn finish_state(state: State, header_line: usize) -> Result<(), SyntaxError> {
    match state {
        State::Flow(flow) => {
            if flow.has_node {
                Ok(())
            } else {
                Err(syntax(
                    header_line,
                    "flowchart requires at least one node",
                ))
            }
        }
        State::Sequence(sequence) => {
            if let Some(&(kind, line)) = sequence.blocks.last() {
                return Err(syntax(line, format!("unterminated {kind} block")));
            }
            if sequence.messages == 0 {
                return Err(syntax(
                    header_line,
                    "sequence diagram requires at least one message",
                ));
            }
            Ok(())
        }
        State::Class(class) => {
            if let Some(line) = class.body_line {
                return Err(syntax(line, "unterminated class body"));
            }
            if !class.has_any {
                return Err(syntax(
                    header_line,
                    "class diagram requires at least one class or relation",
                ));
            }
            Ok(())
        }
    }
}

fn parse_body(state: &mut State, line: &str, line_number: usize) -> Result<(), SyntaxError> {
    match state {
        State::Flow(flow) => parse_flow_line(flow, line, line_number),
        State::Sequence(sequence) => parse_sequence_line(sequence, line, line_number),
        State::Class(class) => parse_class_line(class, line, line_number),
    }
}

fn trim_ws(text: &str) -> &str {
    text.trim_matches([' ', '\t'])
}

fn split_word(text: &str) -> (&str, &str) {
    let position = text.find([' ', '\t']).unwrap_or(text.len());
    (&text[..position], trim_ws(&text[position..]))
}

const RESERVED_IDS: [&str; 7] = [
    "end",
    "subgraph",
    "class",
    "participant",
    "click",
    "style",
    "classDef",
];

fn parse_id(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let first = *bytes.first()?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let length = bytes
        .iter()
        .take_while(|&&byte| byte.is_ascii_alphanumeric() || byte == b'_')
        .count();
    let id = &text[..length];
    if RESERVED_IDS.contains(&id) {
        return None;
    }
    Some((id, &text[length..]))
}

fn valid_text(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|character| {
            character.is_alphanumeric()
                || matches!(
                    character,
                    ' ' | '_'
                        | '.'
                        | ','
                        | ':'
                        | '!'
                        | '?'
                        | '/'
                        | '+'
                        | '-'
                        | '，'
                        | '。'
                        | '：'
                        | '？'
                        | '！'
                )
        })
}

struct ParsedNode<'a> {
    id: &'a str,
    rest: &'a str,
    shaped: bool,
}

fn parse_node<'a>(text: &'a str, line: usize) -> Result<ParsedNode<'a>, SyntaxError> {
    let Some((id, after)) = parse_id(text) else {
        return Err(syntax(line, "invalid node ID"));
    };
    let Some(&first) = after.as_bytes().first() else {
        return Ok(ParsedNode {
            id,
            rest: after,
            shaped: false,
        });
    };
    let (inner, rest) = match first {
        b'[' if after.starts_with("[(") => {
            let body = &after[2..];
            let Some(end) = body.find(")]") else {
                return Err(syntax(line, "unterminated node shape"));
            };
            (&body[..end], &body[end + 2..])
        }
        b'[' => {
            let body = &after[1..];
            let Some(end) = body.find(']') else {
                return Err(syntax(line, "unterminated node shape"));
            };
            (&body[..end], &body[end + 1..])
        }
        b'(' => {
            let body = &after[1..];
            let Some(end) = body.find(')') else {
                return Err(syntax(line, "unterminated node shape"));
            };
            (&body[..end], &body[end + 1..])
        }
        b'{' => {
            let body = &after[1..];
            let Some(end) = body.find('}') else {
                return Err(syntax(line, "unterminated node shape"));
            };
            (&body[..end], &body[end + 1..])
        }
        _ => {
            return Ok(ParsedNode {
                id,
                rest: after,
                shaped: false,
            });
        }
    };
    if !valid_text(trim_ws(inner)) {
        return Err(syntax(line, "invalid node text"));
    }
    Ok(ParsedNode {
        id,
        rest,
        shaped: true,
    })
}

fn register_node(
    flow: &mut FlowState,
    id: &str,
    shaped: bool,
    line: usize,
) -> Result<(), SyntaxError> {
    flow.has_node = true;
    if shaped && !flow.explicit.insert(id.to_owned()) {
        return Err(syntax(line, format!("duplicate declaration for node {id}")));
    }
    Ok(())
}

fn edge_operator(text: &str) -> Option<(&'static str, &str)> {
    for operator in ["-->", "-.->", "---"] {
        if let Some(rest) = text.strip_prefix(operator) {
            return Some((operator, rest));
        }
    }
    None
}

fn parse_flow_line(
    flow: &mut FlowState,
    line_text: &str,
    line_number: usize,
) -> Result<(), SyntaxError> {
    let first = parse_node(line_text, line_number)?;
    let after = trim_ws(first.rest);
    if after.is_empty() {
        return register_node(flow, first.id, first.shaped, line_number);
    }
    let Some((operator, mut rest)) = edge_operator(after) else {
        return Err(syntax(line_number, "expected edge operator after node"));
    };
    if operator == "-->" {
        let candidate = trim_ws(rest);
        if let Some(inner) = candidate.strip_prefix('|') {
            let Some(end) = inner.find('|') else {
                return Err(syntax(line_number, "unterminated edge label"));
            };
            if !valid_text(trim_ws(&inner[..end])) {
                return Err(syntax(line_number, "invalid edge label"));
            }
            rest = &inner[end + 1..];
        }
    } else if trim_ws(rest).starts_with('|') {
        return Err(syntax(
            line_number,
            "edge labels are only allowed on --> edges",
        ));
    }
    let target_text = trim_ws(rest);
    if target_text.is_empty() {
        return Err(syntax(
            line_number,
            format!("missing target after {operator}"),
        ));
    }
    let second = parse_node(target_text, line_number)?;
    let tail = trim_ws(second.rest);
    if !tail.is_empty() {
        if edge_operator(tail).is_some() {
            return Err(syntax(line_number, "chained edges are not supported"));
        }
        return Err(syntax(
            line_number,
            "unexpected content after edge target",
        ));
    }
    register_node(flow, first.id, first.shaped, line_number)?;
    register_node(flow, second.id, second.shaped, line_number)
}

fn parse_sequence_line(
    sequence: &mut SequenceState,
    text: &str,
    line_number: usize,
) -> Result<(), SyntaxError> {
    let (word, rest) = split_word(text);
    if matches!(word, "participant" | "actor") {
        if sequence.body_started {
            return Err(syntax(
                line_number,
                "participant declarations must precede messages",
            ));
        }
        let Some((id, after)) = parse_id(rest) else {
            return Err(syntax(line_number, "invalid participant ID"));
        };
        let after = trim_ws(after);
        if !after.is_empty() {
            let (keyword, value) = split_word(after);
            if keyword != "as" || !valid_text(value) {
                return Err(syntax(line_number, "invalid participant alias"));
            }
        }
        if !sequence.declared.insert(id.to_owned()) {
            return Err(syntax(
                line_number,
                format!("duplicate participant declaration: {id}"),
            ));
        }
        sequence.declarations += 1;
        return Ok(());
    }
    sequence.body_started = true;
    if word == "end" {
        if !rest.is_empty() {
            return Err(syntax(line_number, "end must appear alone"));
        }
        if sequence.blocks.pop().is_none() {
            return Err(syntax(line_number, "end without an open block"));
        }
        return Ok(());
    }
    if word == "else" {
        if sequence.blocks.last().map(|(kind, _)| *kind) != Some("alt") {
            return Err(syntax(line_number, "else without alt block"));
        }
        if !valid_text(rest) {
            return Err(syntax(line_number, "invalid else condition"));
        }
        return Ok(());
    }
    if word == "and" {
        if sequence.blocks.last().map(|(kind, _)| *kind) != Some("par") {
            return Err(syntax(line_number, "and without par block"));
        }
        if !valid_text(rest) {
            return Err(syntax(line_number, "invalid and condition"));
        }
        return Ok(());
    }
    if let Some(kind) = fragment_keyword(word) {
        if !valid_text(rest) {
            return Err(syntax(line_number, "invalid control condition"));
        }
        sequence.blocks.push((kind, line_number));
        return Ok(());
    }
    let (source, target) = parse_message(text, line_number)?;
    if sequence.declarations > 0 {
        if !sequence.declared.contains(source) {
            return Err(syntax(line_number, format!("undeclared participant {source}")));
        }
        if !sequence.declared.contains(target) {
            return Err(syntax(line_number, format!("undeclared participant {target}")));
        }
    }
    sequence.messages += 1;
    Ok(())
}

fn fragment_keyword(word: &str) -> Option<&'static str> {
    match word {
        "alt" => Some("alt"),
        "loop" => Some("loop"),
        "opt" => Some("opt"),
        "par" => Some("par"),
        "break" => Some("break"),
        _ => None,
    }
}

fn parse_message<'a>(text: &'a str, line: usize) -> Result<(&'a str, &'a str), SyntaxError> {
    let Some((source, after_source)) = parse_id(text) else {
        return Err(syntax(line, "invalid sequence statement"));
    };
    let rest = trim_ws(after_source);
    let after_arrow = if let Some(value) = rest.strip_prefix("->>") {
        value
    } else if let Some(value) = rest.strip_prefix("-->>") {
        value
    } else {
        return Err(syntax(line, "expected ->> or -->> message arrow"));
    };
    let after_arrow = trim_ws(after_arrow);
    let Some((target, after_target)) = parse_id(after_arrow) else {
        return Err(syntax(line, "invalid message target"));
    };
    let rest = trim_ws(after_target);
    let Some(message) = rest.strip_prefix(':') else {
        return Err(syntax(line, "expected ':' before message text"));
    };
    if !valid_text(trim_ws(message)) {
        return Err(syntax(line, "invalid message text"));
    }
    Ok((source, target))
}

fn parse_class_line(
    class: &mut ClassState,
    text: &str,
    line_number: usize,
) -> Result<(), SyntaxError> {
    if class.body_line.is_some() {
        if text == "}" {
            class.body_line = None;
            return Ok(());
        }
        return parse_member(text, line_number);
    }
    if text == "}" {
        return Err(syntax(line_number, "unmatched closing brace"));
    }
    let (word, rest) = split_word(text);
    if word == "class" {
        let Some((id, after_id)) = parse_id(rest) else {
            return Err(syntax(line_number, "invalid class ID"));
        };
        let after_id = trim_ws(after_id);
        if after_id != "{" && !after_id.is_empty() {
            return Err(syntax(
                line_number,
                "expected '{' or end of line after class ID",
            ));
        }
        if !class.explicit.insert(id.to_owned()) {
            return Err(syntax(
                line_number,
                format!("duplicate class declaration: {id}"),
            ));
        }
        class.has_any = true;
        if after_id == "{" {
            class.body_line = Some(line_number);
        }
        return Ok(());
    }
    parse_class_relation(class, text, line_number)
}

fn parse_member(text: &str, line: usize) -> Result<(), SyntaxError> {
    let mut rest = text;
    if matches!(
        rest.as_bytes().first().copied(),
        Some(b'+' | b'-' | b'#' | b'~')
    ) {
        rest = &rest[1..];
    }
    let Some((_first, after_first)) = parse_id(rest) else {
        return Err(syntax(line, "invalid class member"));
    };
    let after_first = trim_ws(after_first);
    if after_first == "()" {
        return Ok(());
    }
    if after_first.is_empty() {
        return Err(syntax(
            line,
            "expected member type and name or name()",
        ));
    }
    let Some((_second, after_second)) = parse_id(after_first) else {
        return Err(syntax(line, "invalid class member name"));
    };
    if !trim_ws(after_second).is_empty() {
        return Err(syntax(line, "unexpected content after class member"));
    }
    Ok(())
}

fn parse_quoted(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix('"')?;
    let end = inner.find('"')?;
    let value = &inner[..end];
    let valid = !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '*' | '.'));
    valid.then_some((value, &inner[end + 1..]))
}

fn relation_operator(text: &str) -> Option<(&'static str, &str)> {
    for operator in ["<|--", "-->", "*--", "o--"] {
        if let Some(rest) = text.strip_prefix(operator) {
            return Some((operator, rest));
        }
    }
    None
}

fn parse_class_relation(
    class: &mut ClassState,
    text: &str,
    line_number: usize,
) -> Result<(), SyntaxError> {
    let Some((_left, after_left)) = parse_id(text) else {
        return Err(syntax(line_number, "invalid class relation"));
    };
    let mut rest = trim_ws(after_left);
    if rest.starts_with('"') {
        let Some((_cardinality, after_cardinality)) = parse_quoted(rest) else {
            return Err(syntax(line_number, "invalid relation cardinality"));
        };
        rest = trim_ws(after_cardinality);
    }
    let Some((_operator, after_operator)) = relation_operator(rest) else {
        return Err(syntax(
            line_number,
            "expected class relation operator",
        ));
    };
    rest = trim_ws(after_operator);
    if rest.starts_with('"') {
        let Some((_cardinality, after_cardinality)) = parse_quoted(rest) else {
            return Err(syntax(line_number, "invalid relation cardinality"));
        };
        rest = trim_ws(after_cardinality);
    }
    let Some((_right, after_right)) = parse_id(rest) else {
        return Err(syntax(
            line_number,
            "invalid class relation target",
        ));
    };
    let tail = trim_ws(after_right);
    if !tail.is_empty() {
        let Some(label) = tail.strip_prefix(':') else {
            return Err(syntax(
                line_number,
                "unexpected content after class relation",
            ));
        };
        if !valid_text(trim_ws(label)) {
            return Err(syntax(line_number, "invalid class relation label"));
        }
    }
    class.has_any = true;
    Ok(())
}
