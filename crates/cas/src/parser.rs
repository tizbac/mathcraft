//! Maxima-like expression reader.

use crate::ast::{Expr, call, flo, mul, num, pow};

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(Expr),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Dot,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Eq,
    Bang,
    Colon,
    Define,
    Semi,
    Dollar,
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    tok: Tok,
    pos: usize,
}

pub struct Statement {
    pub expr: Expr,
    pub suppress: bool,
}

pub fn parse_program(input: &str) -> Result<Vec<Statement>, String> {
    let tokens = tokenize(input)?;
    let mut parser = Parser { tokens, pos: 0 };
    let mut statements = Vec::new();
    loop {
        while matches!(parser.peek(), Tok::Semi | Tok::Dollar) {
            parser.advance();
        }
        if matches!(parser.peek(), Tok::Eof) {
            break;
        }
        let expr = parser.parse_assign()?;
        let suppress = match parser.peek() {
            Tok::Semi => {
                parser.advance();
                false
            }
            Tok::Dollar => {
                parser.advance();
                true
            }
            Tok::Eof => false,
            _ => {
                return Err(parser.error_here("expected ';' or end of input"));
            }
        };
        statements.push(Statement { expr, suppress });
    }
    Ok(statements)
}

pub fn parse_expr(input: &str) -> Result<Expr, String> {
    let stmts = parse_program(input)?;
    match stmts.len() {
        0 => Err("empty expression".to_string()),
        1 => Ok(stmts.into_iter().next().unwrap().expr),
        _ => Err("expected a single expression".to_string()),
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        self.tokens
            .get(self.pos)
            .map(|t| &t.tok)
            .unwrap_or(&Tok::Eof)
    }

    fn peek_n(&self, n: usize) -> &Tok {
        self.tokens
            .get(self.pos + n)
            .map(|t| &t.tok)
            .unwrap_or(&Tok::Eof)
    }

    fn peek_pos(&self) -> usize {
        self.tokens.get(self.pos).map(|t| t.pos).unwrap_or(0)
    }

    fn advance(&mut self) -> Tok {
        let tok = self.peek().clone();
        if !matches!(tok, Tok::Eof) {
            self.pos += 1;
        }
        tok
    }

    fn error_here(&self, msg: &str) -> String {
        format!("{} at column {}", msg, self.peek_pos() + 1)
    }

    fn expect(&mut self, expected: Tok, label: &str) -> Result<(), String> {
        if *self.peek() == expected {
            self.advance();
            Ok(())
        } else {
            Err(self.error_here(&format!("expected {}", label)))
        }
    }

    fn parse_assign(&mut self) -> Result<Expr, String> {
        if let (Tok::Ident(name), Tok::Colon) = (self.peek().clone(), self.peek_n(1).clone()) {
            self.advance();
            self.advance();
            let rhs = self.parse_assign()?;
            return Ok(Expr::Assign(name, Box::new(rhs)));
        }
        // f(x, y) := body
        if let Tok::Ident(name) = self.peek().clone()
            && matches!(self.peek_n(1), Tok::LParen)
        {
            let mut depth = 0usize;
            let mut rparen = None;
            for j in 1..self.tokens.len().saturating_sub(self.pos) {
                match self.peek_n(j) {
                    Tok::LParen => depth += 1,
                    Tok::RParen => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            rparen = Some(j);
                            break;
                        }
                    }
                    Tok::Eof => break,
                    _ => {}
                }
            }
            if let Some(rparen) = rparen
                && matches!(self.peek_n(rparen + 1), Tok::Define)
            {
                self.advance(); // name
                self.advance(); // (
                let mut params = Vec::new();
                if !matches!(self.peek(), Tok::RParen) {
                    loop {
                        match self.advance() {
                            Tok::Ident(param) => params.push(param),
                            _ => return Err(self.error_here("expected a parameter name")),
                        }
                        if matches!(self.peek(), Tok::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(Tok::RParen, "')'")?;
                self.expect(Tok::Define, "':='")?;
                let rhs = self.parse_assign()?;
                return Ok(Expr::FuncDef(name, params, Box::new(rhs)));
            }
        }
        self.parse_eq()
    }

    fn parse_eq(&mut self) -> Result<Expr, String> {
        let left = self.parse_add()?;
        if matches!(self.peek(), Tok::Eq) {
            self.advance();
            let right = self.parse_add()?;
            Ok(Expr::Eq(Box::new(left), Box::new(right)))
        } else {
            Ok(left)
        }
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul()?;
        loop {
            match self.peek() {
                Tok::Plus => {
                    self.advance();
                    let right = self.parse_mul()?;
                    left = Expr::Add(vec![left, right]);
                }
                Tok::Minus => {
                    self.advance();
                    let right = self.parse_mul()?;
                    left = Expr::Add(vec![left, mul(vec![num(-1), right])]);
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            match self.peek() {
                Tok::Star => {
                    self.advance();
                    let right = self.parse_unary()?;
                    left = mul(vec![left, right]);
                }
                Tok::Slash => {
                    self.advance();
                    let right = self.parse_unary()?;
                    left = mul(vec![left, pow(right, num(-1))]);
                }
                Tok::Dot => {
                    self.advance();
                    let right = self.parse_unary()?;
                    left = Expr::Dot(Box::new(left), Box::new(right));
                }
                tok if starts_primary(tok) => {
                    let right = self.parse_unary()?;
                    left = mul(vec![left, right]);
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Tok::Plus => {
                self.advance();
                self.parse_unary()
            }
            Tok::Minus => {
                self.advance();
                let e = self.parse_unary()?;
                Ok(mul(vec![num(-1), e]))
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Result<Expr, String> {
        let base = self.parse_postfix()?;
        if matches!(self.peek(), Tok::Caret) {
            self.advance();
            let exp = self.parse_unary()?;
            Ok(pow(base, exp))
        } else {
            Ok(base)
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        while matches!(self.peek(), Tok::Bang) {
            self.advance();
            expr = call("factorial", vec![expr]);
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            Tok::Num(e) => {
                self.advance();
                Ok(e)
            }
            Tok::Ident(name) => {
                self.advance();
                if matches!(self.peek(), Tok::LParen) {
                    self.advance();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Tok::RParen) {
                        loop {
                            args.push(self.parse_eq()?);
                            if matches!(self.peek(), Tok::Comma) {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect(Tok::RParen, "')'")?;
                    Ok(call(&name, args))
                } else {
                    Ok(Expr::Sym(name))
                }
            }
            Tok::LParen => {
                self.advance();
                let e = self.parse_eq()?;
                self.expect(Tok::RParen, "')'")?;
                Ok(e)
            }
            Tok::LBracket => {
                self.advance();
                let mut items = Vec::new();
                if !matches!(self.peek(), Tok::RBracket) {
                    loop {
                        items.push(self.parse_eq()?);
                        if matches!(self.peek(), Tok::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                }
                self.expect(Tok::RBracket, "']'")?;
                Ok(Expr::List(items))
            }
            _ => Err(self.error_here("expected an expression")),
        }
    }
}

fn starts_primary(tok: &Tok) -> bool {
    matches!(tok, Tok::Num(_) | Tok::Ident(_) | Tok::LParen)
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut out = Vec::new();
    let len = chars.len();
    while i < len {
        let c = chars[i];
        if c.is_whitespace() || c == '\'' {
            i += 1;
            continue;
        }
        let pos = i;
        if c.is_ascii_digit() || (c == '.' && i + 1 < len && chars[i + 1].is_ascii_digit()) {
            let start = i;
            let mut is_float = false;
            while i < len && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < len && chars[i] == '.' {
                is_float = true;
                i += 1;
                while i < len && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            // Optional scientific exponent, but leave `2e` as 2 * e.
            if i < len && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < len && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < len && chars[j].is_ascii_digit() {
                    is_float = true;
                    i = j;
                    while i < len && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let text: String = chars[start..i].iter().collect();
            let expr = if is_float {
                match text.parse::<f64>() {
                    Ok(v) => flo(v),
                    Err(_) => {
                        return Err(format!("invalid number '{}' at column {}", text, start + 1));
                    }
                }
            } else {
                match text.parse::<i128>() {
                    Ok(v) => num(v),
                    Err(_) => match text.parse::<f64>() {
                        Ok(v) => flo(v),
                        Err(_) => {
                            return Err(format!(
                                "invalid number '{}' at column {}",
                                text,
                                start + 1
                            ));
                        }
                    },
                }
            };
            out.push(Token {
                tok: Tok::Num(expr),
                pos,
            });
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' || c == '%' {
            let start = i;
            if c == '%' {
                i += 1;
                if i < len && (chars[i].is_ascii_alphabetic() || chars[i] == '_') {
                    i += 1;
                    while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                        i += 1;
                    }
                }
            } else {
                i += 1;
                while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
            }
            let name: String = chars[start..i].iter().collect();
            out.push(Token {
                tok: Tok::Ident(name),
                pos,
            });
            continue;
        }
        match c {
            '+' => {
                out.push(Token {
                    tok: Tok::Plus,
                    pos,
                });
                i += 1;
            }
            '-' => {
                out.push(Token {
                    tok: Tok::Minus,
                    pos,
                });
                i += 1;
            }
            '*' => {
                if i + 1 < len && chars[i + 1] == '*' {
                    out.push(Token {
                        tok: Tok::Caret,
                        pos,
                    });
                    i += 2;
                } else {
                    out.push(Token {
                        tok: Tok::Star,
                        pos,
                    });
                    i += 1;
                }
            }
            '/' => {
                out.push(Token {
                    tok: Tok::Slash,
                    pos,
                });
                i += 1;
            }
            '^' => {
                out.push(Token {
                    tok: Tok::Caret,
                    pos,
                });
                i += 1;
            }
            '.' => {
                out.push(Token { tok: Tok::Dot, pos });
                i += 1;
            }
            '(' => {
                out.push(Token {
                    tok: Tok::LParen,
                    pos,
                });
                i += 1;
            }
            ')' => {
                out.push(Token {
                    tok: Tok::RParen,
                    pos,
                });
                i += 1;
            }
            '[' => {
                out.push(Token {
                    tok: Tok::LBracket,
                    pos,
                });
                i += 1;
            }
            ']' => {
                out.push(Token {
                    tok: Tok::RBracket,
                    pos,
                });
                i += 1;
            }
            ',' => {
                out.push(Token {
                    tok: Tok::Comma,
                    pos,
                });
                i += 1;
            }
            '=' => {
                if i + 1 < len && chars[i + 1] == '=' {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(Token { tok: Tok::Eq, pos });
            }
            '!' => {
                out.push(Token {
                    tok: Tok::Bang,
                    pos,
                });
                i += 1;
            }
            ':' => {
                if i + 1 < len && chars[i + 1] == '=' {
                    i += 2;
                    out.push(Token {
                        tok: Tok::Define,
                        pos,
                    });
                } else {
                    i += 1;
                    out.push(Token {
                        tok: Tok::Colon,
                        pos,
                    });
                }
            }
            ';' => {
                out.push(Token {
                    tok: Tok::Semi,
                    pos,
                });
                i += 1;
            }
            '$' => {
                out.push(Token {
                    tok: Tok::Dollar,
                    pos,
                });
                i += 1;
            }
            _ => {
                return Err(format!(
                    "unexpected character '{}' at column {}",
                    c,
                    pos + 1
                ));
            }
        }
    }
    out.push(Token {
        tok: Tok::Eof,
        pos: len,
    });
    Ok(out)
}
