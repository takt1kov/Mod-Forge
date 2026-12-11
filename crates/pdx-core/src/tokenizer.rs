use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Ident,
    Str,
    OpenBrace,
    CloseBrace,
    Op,
    Comma,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenizeError {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

impl fmt::Display for TokenizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for TokenizeError {}

fn is_delimiter(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '{' | '}' | '#' | '=' | '<' | '>' | '!' | '"' | ',')
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, TokenizeError> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    let mut line: u32 = 1;
    let mut column: u32 = 0;

    while let Some(ch) = chars.next() {
        column += 1;
        match ch {
            '\n' => {
                line += 1;
                column = 0;
            }
            c if c.is_whitespace() => {}
            '#' => {
                while let Some(&c) = chars.peek() {
                    if c == '\n' {
                        break;
                    }
                    chars.next();
                    column += 1;
                }
            }
            '{' => tokens.push(Token {
                kind: TokenKind::OpenBrace,
                text: "{".into(),
                line,
                column,
            }),
            '}' => tokens.push(Token {
                kind: TokenKind::CloseBrace,
                text: "}".into(),
                line,
                column,
            }),
            ',' => tokens.push(Token {
                kind: TokenKind::Comma,
                text: ",".into(),
                line,
                column,
            }),
            '"' => {
                let start_line = line;
                let start_column = column;
                let mut text = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    column += 1;
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\n' {
                        line += 1;
                        column = 0;
                    }
                    text.push(c);
                }
                if !closed {
                    return Err(TokenizeError {
                        line: start_line,
                        column: start_column,
                        message: "unterminated string literal".into(),
                    });
                }
                tokens.push(Token {
                    kind: TokenKind::Str,
                    text,
                    line: start_line,
                    column: start_column,
                });
            }
            '=' | '<' | '>' => {
                let mut text = String::from(ch);
                if let Some(&next) = chars.peek() {
                    if next == '=' {
                        chars.next();
                        column += 1;
                        text.push('=');
                    }
                }
                tokens.push(Token {
                    kind: TokenKind::Op,
                    text,
                    line,
                    column,
                });
            }
            '!' => {
                if matches!(chars.peek(), Some('=') | Some('<') | Some('>')) {
                    let next = chars.next().unwrap();
                    column += 1;
                    tokens.push(Token {
                        kind: TokenKind::Op,
                        text: format!("!{next}"),
                        line,
                        column,
                    });
                } else {
                    return Err(TokenizeError {
                        line,
                        column,
                        message: "unexpected '!'".into(),
                    });
                }
            }
            start => {
                let start_column = column;
                let mut text = String::new();
                text.push(start);
                while let Some(&next) = chars.peek() {
                    if is_delimiter(next) {
                        break;
                    }
                    chars.next();
                    column += 1;
                    text.push(next);
                }
                tokens.push(Token {
                    kind: TokenKind::Ident,
                    text,
                    line,
                    column: start_column,
                });
            }
        }
    }

    Ok(tokens)
}
