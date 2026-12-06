//! Kaleidoscope 風構文解析。

use std::collections::HashMap;

use crate::ast::{Expr, FunctionAst, Prototype, ANON_FN_NAME};
use crate::lexer::{Lexer, Token};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    prec: HashMap<char, i32>,
}

impl Parser {
    pub fn new(input: &str) -> Self {
        let mut prec = HashMap::with_capacity(4);
        prec.insert('+', 20);
        prec.insert('-', 20);
        prec.insert('*', 40);
        prec.insert('/', 40);

        let tokens: Vec<Token> = Lexer::new(input).collect();
        Self { tokens, pos: 0, prec }
    }

    pub fn parse_top_level(&mut self) -> Result<FunctionAst, &'static str> {
        let func = match self.current()? {
            Token::Def => self.parse_def()?,
            Token::Extern => self.parse_extern()?,
            _ => self.parse_toplevel_expr()?,
        };

        while matches!(self.current(), Ok(Token::Semi)) {
            self.advance()?;
        }

        if !self.at_end() {
            Err("式の後に余分なトークンがあります")
        } else {
            Ok(func)
        }
    }

    fn current(&self) -> Result<Token, &'static str> {
        self.tokens
            .get(self.pos)
            .cloned()
            .ok_or("入力が足りません")
    }

    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn advance(&mut self) -> Result<(), &'static str> {
        if self.pos < self.tokens.len() {
            self.pos += 1;
            Ok(())
        } else {
            Err("入力が足りません")
        }
    }

    fn get_tok_precedence(&self) -> i32 {
        match self.current() {
            Ok(Token::Op(op)) => *self.prec.get(&op).unwrap_or(&0),
            _ => -1,
        }
    }

    fn parse_def(&mut self) -> Result<FunctionAst, &'static str> {
        self.advance()?;
        let proto = self.parse_prototype()?;
        let body = self.parse_expr()?;
        Ok(FunctionAst {
            proto,
            body: Some(body),
            is_anon: false,
        })
    }

    fn parse_extern(&mut self) -> Result<FunctionAst, &'static str> {
        self.advance()?;
        let proto = self.parse_prototype()?;
        Ok(FunctionAst {
            proto,
            body: None,
            is_anon: false,
        })
    }

    fn parse_prototype(&mut self) -> Result<Prototype, &'static str> {
        let name = match self.current()? {
            Token::Ident(n) => n,
            _ => return Err("関数名を識別子で書いてください"),
        };
        self.advance()?;

        if !matches!(self.current(), Ok(Token::LParen)) {
            return Err("'(' が必要です");
        }
        self.advance()?;

        let mut args = Vec::new();
        while !self.at_end() && !matches!(self.current(), Ok(Token::RParen)) {
            if matches!(self.current(), Ok(Token::Comma)) {
                self.advance()?;
                continue;
            }
            let arg = match self.current()? {
                Token::Ident(n) => n,
                _ => return Err("仮引数は識別子で書いてください"),
            };
            self.advance()?;
            args.push(arg);
        }

        if !matches!(self.current(), Ok(Token::RParen)) {
            return Err("')' が必要です");
        }
        self.advance()?;
        Ok(Prototype { name, args })
    }

    fn parse_toplevel_expr(&mut self) -> Result<FunctionAst, &'static str> {
        let body = self.parse_expr()?;
        Ok(FunctionAst {
            proto: Prototype {
                name: ANON_FN_NAME.to_string(),
                args: vec![],
            },
            body: Some(body),
            is_anon: true,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, &'static str> {
        let lhs = self.parse_primary()?;
        self.parse_binary_rhs(0, lhs)
    }

    fn parse_primary(&mut self) -> Result<Expr, &'static str> {
        match self.current()? {
            Token::Number(n) => {
                self.advance()?;
                Ok(Expr::Number(n))
            }
            Token::Ident(_) => self.parse_ident_expr(),
            Token::LParen => {
                self.advance()?;
                let expr = self.parse_expr()?;
                if !matches!(self.current()?, Token::RParen) {
                    return Err("')' が必要です");
                }
                self.advance()?;
                Ok(expr)
            }
            Token::Op('-') => {
                self.advance()?;
                let operand = self.parse_primary()?;
                Ok(Expr::Binary {
                    op: '-',
                    left: Box::new(Expr::Number(0.0)),
                    right: Box::new(operand),
                })
            }
            Token::Op('+') => {
                self.advance()?;
                self.parse_primary()
            }
            _ => Err("式を書いてください（数値・識別子・'('）"),
        }
    }

    fn parse_ident_expr(&mut self) -> Result<Expr, &'static str> {
        let name = match self.current()? {
            Token::Ident(n) => n,
            _ => return Err("識別子が必要です"),
        };
        self.advance()?;

        if !matches!(self.current(), Ok(Token::LParen)) {
            return Ok(Expr::Variable(name));
        }
        self.advance()?;

        let mut args = Vec::new();
        while !self.at_end() && !matches!(self.current(), Ok(Token::RParen)) {
            if matches!(self.current(), Ok(Token::Comma)) {
                self.advance()?;
                continue;
            }
            args.push(self.parse_expr()?);
        }

        if !matches!(self.current(), Ok(Token::RParen)) {
            return Err("')' が必要です");
        }
        self.advance()?;
        Ok(Expr::Call { callee: name, args })
    }

    fn parse_binary_rhs(&mut self, expr_prec: i32, mut lhs: Expr) -> Result<Expr, &'static str> {
        loop {
            if self.at_end() {
                return Ok(lhs);
            }
            let tok_prec = self.get_tok_precedence();
            if tok_prec < expr_prec {
                return Ok(lhs);
            }

            let op = match self.current()? {
                Token::Op(c) => c,
                _ => return Ok(lhs),
            };
            self.advance()?;

            let mut rhs = self.parse_primary()?;
            let next_prec = self.get_tok_precedence();
            if tok_prec < next_prec {
                rhs = self.parse_binary_rhs(tok_prec + 1, rhs)?;
            }

            lhs = Expr::Binary {
                op,
                left: Box::new(lhs),
                right: Box::new(rhs),
            };
        }
    }
}