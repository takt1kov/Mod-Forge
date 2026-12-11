use std::fmt;

use crate::tokenizer::{tokenize, Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scalar {
    pub text: String,
    pub quoted: bool,
}

impl Scalar {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            quoted: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Scalar(Scalar),
    Block(Block),
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub key: Option<Scalar>,
    pub op: Option<String>,
    pub value: Value,
    pub line: u32,
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.op == other.op && self.value == other.value
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block {
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub root: Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for ParseError {}

impl Document {
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        let tokens = tokenize(input).map_err(|err| ParseError {
            line: err.line,
            column: err.column,
            message: err.message,
        })?;
        let mut parser = Parser {
            tokens: &tokens,
            pos: 0,
        };
        let root = parser.parse_block(true)?;
        Ok(Document { root })
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.root.get(key)
    }
}

impl Block {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|entry| {
                entry.key.as_ref().map(|k| k.text == key).unwrap_or(false)
                    && entry.op.as_deref() == Some("=")
            })
            .map(|entry| &entry.value)
    }

    pub fn get_all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
        self.entries
            .iter()
            .filter(move |entry| {
                entry.key.as_ref().map(|k| k.text == key).unwrap_or(false)
                    && entry.op.as_deref() == Some("=")
            })
            .map(|entry| &entry.value)
    }

    pub fn scalars(&self) -> impl Iterator<Item = &Scalar> {
        self.entries.iter().filter_map(|entry| match &entry.value {
            Value::Scalar(scalar) => Some(scalar),
            Value::Block(_) => None,
        })
    }
}

impl Value {
    pub fn as_scalar(&self) -> Option<&str> {
        match self {
            Value::Scalar(scalar) => Some(scalar.text.as_str()),
            Value::Block(_) => None,
        }
    }

    pub fn as_block(&self) -> Option<&Block> {
        match self {
            Value::Scalar(_) => None,
            Value::Block(block) => Some(block),
        }
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn parse_block(&mut self, top: bool) -> Result<Block, ParseError> {
        let mut entries = Vec::new();

        loop {
            match self.peek() {
                None => {
                    if top {
                        return Ok(Block { entries });
                    }
                    let last = self.tokens.last();
                    return Err(ParseError {
                        line: last.map(|t| t.line).unwrap_or(0),
                        column: last.map(|t| t.column).unwrap_or(0),
                        message: "unexpected end of input, expected '}'".into(),
                    });
                }
                Some(token) if token.kind == TokenKind::CloseBrace => {
                    let line = token.line;
                    self.pos += 1;
                    if top {
                        return Err(ParseError {
                            line,
                            column: token.column,
                            message: "unexpected '}'".into(),
                        });
                    }
                    return Ok(Block { entries });
                }
                Some(token) if token.kind == TokenKind::Comma => {
                    self.pos += 1;
                }
                Some(token) if token.kind == TokenKind::OpenBrace => {
                    let line = token.line;
                    self.pos += 1;
                    let inner = self.parse_block(false)?;
                    entries.push(Entry {
                        key: None,
                        op: None,
                        value: Value::Block(inner),
                        line,
                    });
                }
                Some(token) => {
                    let line = token.line;
                    let first = scalar_from(token)?;
                    self.pos += 1;

                    let is_operator = self
                        .peek()
                        .map(|next| next.kind == TokenKind::Op)
                        .unwrap_or(false);

                    if is_operator {
                        let op = self.peek().unwrap().text.clone();
                        self.pos += 1;
                        let value = self.parse_value()?;
                        entries.push(Entry {
                            key: Some(first),
                            op: Some(op),
                            value,
                            line,
                        });
                    } else {
                        entries.push(Entry {
                            key: None,
                            op: None,
                            value: Value::Scalar(first),
                            line,
                        });
                    }
                }
            }
        }
    }

    fn parse_value(&mut self) -> Result<Value, ParseError> {
        match self.peek() {
            None => {
                let last = self.tokens.last();
                Err(ParseError {
                    line: last.map(|t| t.line).unwrap_or(0),
                    column: last.map(|t| t.column).unwrap_or(0),
                    message: "unexpected end of input after operator".into(),
                })
            }
            Some(token) if token.kind == TokenKind::OpenBrace => {
                self.pos += 1;
                Ok(Value::Block(self.parse_block(false)?))
            }
            Some(token) if matches!(token.kind, TokenKind::Ident | TokenKind::Str) => {
                let scalar = scalar_from(token)?;
                self.pos += 1;
                Ok(Value::Scalar(scalar))
            }
            Some(token) => Err(ParseError {
                line: token.line,
                column: token.column,
                message: format!("unexpected token '{}' after operator", token.text),
            }),
        }
    }
}

fn scalar_from(token: &Token) -> Result<Scalar, ParseError> {
    match token.kind {
        TokenKind::Ident => Ok(Scalar {
            text: token.text.clone(),
            quoted: false,
        }),
        TokenKind::Str => Ok(Scalar {
            text: token.text.clone(),
            quoted: true,
        }),
        _ => Err(ParseError {
            line: token.line,
            column: token.column,
            message: format!("unexpected token '{}'", token.text),
        }),
    }
}
