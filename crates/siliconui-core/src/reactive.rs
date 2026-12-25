use serde_json::Value;
use std::collections::HashMap;

/// Scope holds JSON state + loop variables for evaluating `s-*` directives.
#[derive(Debug, Clone, Default)]
pub struct Scope {
    pub state: Value,
    pub locals: HashMap<String, Value>,
}

impl Scope {
    pub fn from_json(json: &str) -> Self {
        let state = serde_json::from_str(json).unwrap_or(Value::Object(Default::default()));
        Self { state, locals: HashMap::new() }
    }

    pub fn lookup(&self, path: &str) -> Value {
        let mut parts = path.split('.');
        let Some(first) = parts.next() else {
            return Value::Null;
        };
        let mut cur = if let Some(v) = self.locals.get(first) {
            v
        } else if let Some(v) = self.state.get(first) {
            v
        } else {
            return Value::Null;
        };
        for p in parts {
            match cur {
                Value::Object(map) => {
                    cur = match map.get(p) {
                        Some(v) => v,
                        None => return Value::Null,
                    };
                }
                Value::Array(arr) => {
                    if p == "length" {
                        return Value::from(arr.len() as u64);
                    }
                    let Ok(idx) = p.parse::<usize>() else {
                        return Value::Null;
                    };
                    cur = match arr.get(idx) {
                        Some(v) => v,
                        None => return Value::Null,
                    };
                }
                _ => return Value::Null,
            }
        }
        cur.clone()
    }
}

pub fn to_bool(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => !s.is_empty() && s != "false" && s != "0",
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn to_display_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 {
                    format!("{}", f as i64)
                } else {
                    format!("{:.2}", f)
                }
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

pub fn eval_expr(expr: &str, scope: &Scope) -> Value {
    let toks = tokenize(expr);
    let mut p = Parser { toks: &toks, pos: 0, scope };
    p.parse_ternary()
}

pub fn eval_string(expr: &str, scope: &Scope) -> String {
    to_display_string(&eval_expr(expr, scope))
}

pub fn eval_bool(expr: &str, scope: &Scope) -> bool {
    to_bool(&eval_expr(expr, scope))
}

/// Evaluate `s-class="active: tab == 0, danger: hp <= 20"`.
pub fn eval_class_map(spec: &str, scope: &Scope) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for item in spec.split(',') {
        let Some((cls, cond)) = item.split_once(':') else {
            continue;
        };
        let cls = cls.trim();
        if !cls.is_empty() {
            out.push((cls.to_string(), eval_bool(cond.trim(), scope)));
        }
    }
    out
}

/// Evaluate `s-style="width: hp + '%'; opacity: active ? 1 : 0.4"`.
pub fn eval_style_map(spec: &str, scope: &Scope) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in spec.split(';') {
        let Some((prop, expr)) = item.split_once(':') else {
            continue;
        };
        let prop = prop.trim();
        if !prop.is_empty() {
            out.push((prop.to_ascii_lowercase(), eval_string(expr.trim(), scope)));
        }
    }
    out
}

#[derive(Debug, Clone)]
pub enum ActionCall {
    Set { key: String, value: Value },
    Emit { event: String, payload: Value },
}

/// Parse `s-on:click="set('tab', 1); emit('buy', item.id)"`.
pub fn parse_actions(spec: &str, scope: &Scope) -> Vec<ActionCall> {
    let mut out = Vec::new();
    for stmt in spec.split(';') {
        let s = stmt.trim();
        if let Some(inner) = s.strip_prefix("set(").and_then(|x| x.strip_suffix(')')) {
            if let Some((k_expr, v_expr)) = split_first_arg(inner) {
                let key = eval_string(k_expr, scope);
                let value = eval_expr(v_expr, scope);
                if !key.is_empty() {
                    out.push(ActionCall::Set { key, value });
                }
            }
        } else if let Some(inner) = s.strip_prefix("emit(").and_then(|x| x.strip_suffix(')')) {
            if let Some((e_expr, p_expr)) = split_first_arg(inner) {
                let event = eval_string(e_expr, scope);
                let payload = eval_expr(p_expr, scope);
                out.push(ActionCall::Emit { event, payload });
            } else {
                let event = eval_string(inner.trim(), scope);
                out.push(ActionCall::Emit { event, payload: Value::Null });
            }
        }
    }
    out
}

fn split_first_arg(s: &str) -> Option<(&str, &str)> {
    let mut paren = 0i32;
    let mut in_q: Option<char> = None;
    for (i, ch) in s.char_indices() {
        if let Some(q) = in_q {
            if ch == q { in_q = None; }
            continue;
        }
        match ch {
            '\'' | '"' => in_q = Some(ch),
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            ',' if paren == 0 => return Some((s[..i].trim(), s[i + 1..].trim())),
            _ => {}
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Bool(bool),
    Null,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Not,
    Q,
    Colon,
    LParen,
    RParen,
}

fn tokenize(src: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        match c {
            '\'' | '"' => {
                let q = chars.next().unwrap();
                let mut s = String::new();
                while let Some(x) = chars.next() {
                    if x == '\\' {
                        if let Some(esc) = chars.next() {
                            s.push(esc);
                        }
                    } else if x == q {
                        break;
                    } else {
                        s.push(x);
                    }
                }
                out.push(Tok::Str(s));
            }
            '(' => { chars.next(); out.push(Tok::LParen); }
            ')' => { chars.next(); out.push(Tok::RParen); }
            '?' => { chars.next(); out.push(Tok::Q); }
            ':' => { chars.next(); out.push(Tok::Colon); }
            '+' => { chars.next(); out.push(Tok::Plus); }
            '-' => { chars.next(); out.push(Tok::Minus); }
            '*' => { chars.next(); out.push(Tok::Star); }
            '/' => { chars.next(); out.push(Tok::Slash); }
            '%' => { chars.next(); out.push(Tok::Percent); }
            '=' => {
                chars.next();
                if chars.peek() == Some(&'=') { chars.next(); }
                if chars.peek() == Some(&'=') { chars.next(); }
                out.push(Tok::Eq);
            }
            '!' => {
                chars.next();
                if chars.peek() == Some(&'=') {
                    chars.next();
                    if chars.peek() == Some(&'=') { chars.next(); }
                    out.push(Tok::Neq);
                } else {
                    out.push(Tok::Not);
                }
            }
            '<' => {
                chars.next();
                if chars.peek() == Some(&'=') { chars.next(); out.push(Tok::Le); } else { out.push(Tok::Lt); }
            }
            '>' => {
                chars.next();
                if chars.peek() == Some(&'=') { chars.next(); out.push(Tok::Ge); } else { out.push(Tok::Gt); }
            }
            '&' => {
                chars.next();
                if chars.peek() == Some(&'&') { chars.next(); }
                out.push(Tok::And);
            }
            '|' => {
                chars.next();
                if chars.peek() == Some(&'|') { chars.next(); }
                out.push(Tok::Or);
            }
            d if d.is_ascii_digit() => {
                let mut s = String::new();
                while let Some(&x) = chars.peek() {
                    if x.is_ascii_digit() || x == '.' {
                        s.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }
                out.push(Tok::Num(s.parse().unwrap_or(0.0)));
            }
            a if a.is_alphabetic() || a == '_' || a == '$' => {
                let mut s = String::new();
                while let Some(&x) = chars.peek() {
                    if x.is_alphanumeric() || x == '_' || x == '.' || x == '$' {
                        s.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }
                match s.as_str() {
                    "true" => out.push(Tok::Bool(true)),
                    "false" => out.push(Tok::Bool(false)),
                    "null" | "undefined" => out.push(Tok::Null),
                    _ => out.push(Tok::Ident(s)),
                }
            }
            _ => { chars.next(); }
        }
    }
    out
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    scope: &'a Scope,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> { self.toks.get(self.pos) }
    fn next(&mut self) -> Option<&'a Tok> {
        let t = self.toks.get(self.pos)?;
        self.pos += 1;
        Some(t)
    }

    fn parse_ternary(&mut self) -> Value {
        let cond = self.parse_or();
        if self.peek() == Some(&Tok::Q) {
            self.next();
            let a = self.parse_ternary();
            if self.peek() == Some(&Tok::Colon) { self.next(); }
            let b = self.parse_ternary();
            if to_bool(&cond) { a } else { b }
        } else {
            cond
        }
    }

    fn parse_or(&mut self) -> Value {
        let mut lhs = self.parse_and();
        while self.peek() == Some(&Tok::Or) {
            self.next();
            let rhs = self.parse_and();
            lhs = if to_bool(&lhs) { lhs } else { rhs };
        }
        lhs
    }

    fn parse_and(&mut self) -> Value {
        let mut lhs = self.parse_eq();
        while self.peek() == Some(&Tok::And) {
            self.next();
            let rhs = self.parse_eq();
            lhs = if to_bool(&lhs) { rhs } else { lhs };
        }
        lhs
    }

    fn parse_eq(&mut self) -> Value {
        let mut lhs = self.parse_cmp();
        loop {
            match self.peek() {
                Some(Tok::Eq) => {
                    self.next();
                    let rhs = self.parse_cmp();
                    lhs = Value::Bool(values_eq(&lhs, &rhs));
                }
                Some(Tok::Neq) => {
                    self.next();
                    let rhs = self.parse_cmp();
                    lhs = Value::Bool(!values_eq(&lhs, &rhs));
                }
                _ => break,
            }
        }
        lhs
    }

    fn parse_cmp(&mut self) -> Value {
        let mut lhs = self.parse_add();
        loop {
            let op = match self.peek() {
                Some(Tok::Lt) => '<',
                Some(Tok::Le) => 'l',
                Some(Tok::Gt) => '>',
                Some(Tok::Ge) => 'g',
                _ => break,
            };
            self.next();
            let rhs = self.parse_add();
            let a = lhs.as_f64().unwrap_or(0.0);
            let b = rhs.as_f64().unwrap_or(0.0);
            lhs = Value::Bool(match op {
                '<' => a < b,
                'l' => a <= b,
                '>' => a > b,
                _ => a >= b,
            });
        }
        lhs
    }

    fn parse_add(&mut self) -> Value {
        let mut lhs = self.parse_mul();
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.next();
                    let rhs = self.parse_mul();
                    if lhs.is_string() || rhs.is_string() {
                        lhs = Value::String(format!("{}{}", to_display_string(&lhs), to_display_string(&rhs)));
                    } else {
                        lhs = Value::from(lhs.as_f64().unwrap_or(0.0) + rhs.as_f64().unwrap_or(0.0));
                    }
                }
                Some(Tok::Minus) => {
                    self.next();
                    let rhs = self.parse_mul();
                    lhs = Value::from(lhs.as_f64().unwrap_or(0.0) - rhs.as_f64().unwrap_or(0.0));
                }
                _ => break,
            }
        }
        lhs
    }

    fn parse_mul(&mut self) -> Value {
        let mut lhs = self.parse_unary();
        loop {
            match self.peek() {
                Some(Tok::Star) => {
                    self.next();
                    let rhs = self.parse_unary();
                    lhs = Value::from(lhs.as_f64().unwrap_or(0.0) * rhs.as_f64().unwrap_or(0.0));
                }
                Some(Tok::Slash) => {
                    self.next();
                    let rhs = self.parse_unary();
                    let d = rhs.as_f64().unwrap_or(1.0);
                    lhs = Value::from(if d == 0.0 { 0.0 } else { lhs.as_f64().unwrap_or(0.0) / d });
                }
                Some(Tok::Percent) => {
                    self.next();
                    let rhs = self.parse_unary();
                    let d = rhs.as_f64().unwrap_or(1.0);
                    lhs = Value::from(if d == 0.0 { 0.0 } else { lhs.as_f64().unwrap_or(0.0) % d });
                }
                _ => break,
            }
        }
        lhs
    }

    fn parse_unary(&mut self) -> Value {
        match self.peek() {
            Some(Tok::Not) => { self.next(); Value::Bool(!to_bool(&self.parse_unary())) }
            Some(Tok::Minus) => { self.next(); Value::from(-self.parse_unary().as_f64().unwrap_or(0.0)) }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Value {
        match self.next().cloned() {
            Some(Tok::Num(n)) => Value::from(n),
            Some(Tok::Str(s)) => Value::String(s),
            Some(Tok::Bool(b)) => Value::Bool(b),
            Some(Tok::Null) => Value::Null,
            Some(Tok::Ident(name)) => self.scope.lookup(&name),
            Some(Tok::LParen) => {
                let v = self.parse_ternary();
                if self.peek() == Some(&Tok::RParen) { self.next(); }
                v
            }
            _ => Value::Null,
        }
    }
}

fn values_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap_or(0.0) - y.as_f64().unwrap_or(0.0)).abs() < 1e-6,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Null, Value::Null) => true,
        _ => to_display_string(a) == to_display_string(b),
    }
}
