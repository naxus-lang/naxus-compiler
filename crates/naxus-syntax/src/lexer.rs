//! Kaleidoscope 風字句解析。

use std::iter::Peekable;
use std::str::Chars;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Def,
    Extern,
    Ident(String),
    Number(f64),
    Op(char),
    LParen,
    RParen,
    Comma,
    Semi,
}

pub struct Lexer<'a> {
    input: &'a str,
    chars: Peekable<Chars<'a>>,
    pos: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(input: &'a str) -> Self {
        Self {
            input,
            chars: input.chars().peekable(),
            pos: 0,
        }
    }

    pub fn next_token(&mut self) -> Option<Token> {
        loop {
            self.skip_space_and_comments();
            let ch = self.chars.peek().copied()?;
            let start = self.pos;

            let token = match ch {
                '(' => {
                    self.bump();
                    Token::LParen
                }
                ')' => {
                    self.bump();
                    Token::RParen
                }
                ',' => {
                    self.bump();
                    Token::Comma
                }
                ';' => {
                    self.bump();
                    Token::Semi
                }
                '0'..='9' | '.' => self.lex_number(start)?,
                'a'..='z' | 'A'..='Z' | '_' => self.lex_ident(start),
                '+' | '-' | '*' | '/' => {
                    self.bump();
                    Token::Op(ch)
                }
                _ => return None,
            };

            return Some(token);
        }
    }

    fn skip_space_and_comments(&mut self) {
        loop {
            match self.chars.peek().copied() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some('#') => {
                    self.bump();
                    while matches!(self.chars.peek(), Some(c) if *c != '\n') {
                        self.bump();
                    }
                }
                _ => break,
            }
        }
    }

    fn lex_number(&mut self, start: usize) -> Option<Token> {
        while matches!(
            self.chars.peek(),
            Some(c) if c.is_ascii_digit() || *c == '.'
        ) {
            self.bump();
        }
        let slice = &self.input[start..self.pos];
        let value = slice.parse().ok()?;
        Some(Token::Number(value))
    }

    fn lex_ident(&mut self, start: usize) -> Token {
        while matches!(
            self.chars.peek(),
            Some(c) if c.is_alphanumeric() || *c == '_'
        ) {
            self.bump();
        }
        let word = &self.input[start..self.pos];
        match word {
            "def" => Token::Def,
            "extern" => Token::Extern,
            _ => Token::Ident(word.to_string()),
        }
    }

    fn bump(&mut self) {
        if self.chars.next().is_some() {
            self.pos += 1;
        }
    }
}

impl<'a> Iterator for Lexer<'a> {
    type Item = Token;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_token()
    }
}