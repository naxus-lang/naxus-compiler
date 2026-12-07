//! TypeScript / Nest 風構文解析。

use std::collections::HashMap;

use crate::ast::{
    Block, ClassDecl, CtorParam, Expr, FunctionAst, ImportDecl, MethodDecl, SourceFile, SourceSpan,
    Stmt,
};
use crate::lexer::{Lexer, SpannedToken, Token};

const CMP_PREC: i32 = 10;
const ADD_PREC: i32 = 20;
const MUL_PREC: i32 = 40;

pub struct Parser {
    tokens: Vec<SpannedToken>,
    pos: usize,
    prec: HashMap<String, i32>,
}

#[derive(Debug, Clone)]
pub struct ParseError {
    pub line: usize,
    pub message: &'static str,
}

impl Parser {
    pub fn new(source: &str) -> Result<Self, ParseError> {
        let tokens = Lexer::new(source)
            .tokenize()
            .map_err(|(line, message)| ParseError { line, message })?;
        let mut prec = HashMap::new();
        for op in ["+", "-"] {
            prec.insert(op.to_string(), ADD_PREC);
        }
        for op in ["*", "/"] {
            prec.insert(op.to_string(), MUL_PREC);
        }
        for op in ["<", ">", "<=", ">=", "==", "!="] {
            prec.insert(op.to_string(), CMP_PREC);
        }
        Ok(Self { tokens, pos: 0, prec })
    }

    pub fn parse_source_file(&mut self) -> Result<SourceFile, ParseError> {
        let mut imports = Vec::new();
        while self.check(&Token::Import) {
            imports.push(self.parse_import()?);
        }
        let class = self.parse_class_decl()?;
        if !self.at_end() {
            return Err(self.err_here("1 ファイル 1 クラス: 余分な入力があります"));
        }
        Ok(SourceFile { imports, class })
    }

    fn parse_import(&mut self) -> Result<ImportDecl, ParseError> {
        self.expect(&Token::Import, "import")?;
        self.expect(&Token::LBrace, "{")?;
        let mut names = Vec::new();
        names.push(self.expect_ident("クラス名")?);
        while self.check(&Token::Comma) {
            self.advance();
            names.push(self.expect_ident("クラス名")?);
        }
        self.expect(&Token::RBrace, "}")?;
        self.expect(&Token::From, "from")?;
        let path = self.expect_string("import パス")?;
        self.expect(&Token::Semi, ";")?;
        Ok(ImportDecl { names, path })
    }

    fn parse_class_decl(&mut self) -> Result<ClassDecl, ParseError> {
        self.expect(&Token::Class, "class")?;
        let name = self.expect_ident("クラス名")?;
        let mut ctor_params = Vec::new();
        let mut methods = Vec::new();
        self.expect(&Token::LBrace, "{")?;
        while !self.check(&Token::RBrace) && !self.at_end() {
            if self.check(&Token::Constructor) {
                if !ctor_params.is_empty() {
                    return Err(self.err_here("constructor は1つだけです"));
                }
                ctor_params = self.parse_constructor()?;
            } else {
                methods.push(self.parse_method()?);
            }
        }
        self.expect(&Token::RBrace, "}")?;
        Ok(ClassDecl {
            name,
            ctor_params,
            methods,
        })
    }

    fn parse_constructor(&mut self) -> Result<Vec<CtorParam>, ParseError> {
        self.advance();
        self.expect(&Token::LParen, "(")?;
        let mut params = Vec::new();
        if !self.check(&Token::RParen) {
            loop {
                if self.check(&Token::Private) {
                    self.advance();
                }
                let name = self.expect_ident("引数名")?;
                self.expect(&Token::Colon, ":")?;
                let type_name = self.expect_ident("型名")?;
                params.push(CtorParam { name, type_name });
                if self.check(&Token::Comma) {
                    self.advance();
                    continue;
                }
                break;
            }
        }
        self.expect(&Token::RParen, ")")?;
        self.parse_block()?;
        Ok(params)
    }

    fn parse_method(&mut self) -> Result<MethodDecl, ParseError> {
        let name = self.expect_ident("メソッド名")?;
        self.expect(&Token::LParen, "(")?;
        let params = self.parse_param_list()?;
        self.expect(&Token::RParen, ")")?;
        let body = self.parse_block()?;
        Ok(MethodDecl { name, params, body })
    }

    #[allow(dead_code)]
    fn parse_function_item(&mut self) -> Result<FunctionAst, ParseError> {
        let is_extern = if self.check(&Token::Extern) {
            self.advance();
            true
        } else {
            false
        };
        self.expect(&Token::Function, "function")?;
        let name = self.expect_ident("関数名")?;
        self.expect(&Token::LParen, "(")?;
        let params = self.parse_param_list()?;
        self.expect(&Token::RParen, ")")?;
        if is_extern {
            self.expect(&Token::Semi, ";")?;
            return Ok(FunctionAst {
                name,
                params,
                body: None,
                is_extern: true,
            });
        }
        let body = self.parse_block()?;
        Ok(FunctionAst {
            name,
            params,
            body: Some(body),
            is_extern: false,
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<String>, ParseError> {
        let mut params = Vec::new();
        if self.check(&Token::RParen) {
            return Ok(params);
        }
        loop {
            params.push(self.expect_ident("仮引数")?);
            if self.check(&Token::Comma) {
                self.advance();
                continue;
            }
            break;
        }
        Ok(params)
    }

    fn parse_block(&mut self) -> Result<Block, ParseError> {
        self.expect(&Token::LBrace, "{")?;
        let mut stmts = Vec::new();
        while !self.check(&Token::RBrace) && !self.at_end() {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&Token::RBrace, "}")?;
        Ok(Block { stmts })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        if self.check(&Token::Let) {
            return self.parse_let_stmt();
        }
        if self.check(&Token::Return) {
            self.advance();
            let expr = self.parse_expr()?;
            self.expect(&Token::Semi, ";")?;
            return Ok(Stmt::Return(expr));
        }
        if self.check(&Token::If) {
            return self.parse_if_stmt();
        }
        if self.check(&Token::For) {
            return self.parse_for_stmt();
        }
        if self.check(&Token::LBrace) {
            let b = self.parse_block()?;
            return Ok(Stmt::Block(b));
        }
        let expr = self.parse_expr()?;
        self.expect(&Token::Semi, ";")?;
        Ok(Stmt::Expr(expr))
    }

    fn parse_let_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.advance();
        let name = self.expect_ident("変数名")?;
        let init = if self.check_op("=") {
            self.advance();
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.expect(&Token::Semi, ";")?;
        Ok(Stmt::Let { name, init })
    }

    fn parse_if_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.advance();
        self.expect(&Token::LParen, "(")?;
        let cond = self.parse_expr()?;
        self.expect(&Token::RParen, ")")?;
        let then_branch = self.parse_block()?;
        let else_branch = if self.check(&Token::Else) {
            self.advance();
            Some(self.parse_block()?)
        } else {
            None
        };
        Ok(Stmt::If {
            cond,
            then_branch,
            else_branch,
        })
    }

    fn parse_for_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.advance();
        self.expect(&Token::LParen, "(")?;
        let init = if self.check(&Token::Semi) {
            self.advance();
            None
        } else if self.check(&Token::Let) {
            let stmt = self.parse_let_stmt()?;
            Some(Box::new(stmt))
        } else {
            let expr = self.parse_expr()?;
            self.expect(&Token::Semi, ";")?;
            Some(Box::new(Stmt::Expr(expr)))
        };
        let cond = if self.check(&Token::Semi) {
            self.advance();
            None
        } else {
            let e = self.parse_expr()?;
            self.expect(&Token::Semi, ";")?;
            Some(e)
        };
        let step = if self.check(&Token::RParen) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&Token::RParen, ")")?;
        let body = self.parse_block()?;
        Ok(Stmt::For {
            init,
            cond,
            step,
            body,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_ternary()
    }

    fn parse_ternary(&mut self) -> Result<Expr, ParseError> {
        let mut cond = self.parse_assignment()?;
        if self.check(&Token::Question) {
            self.advance();
            let then_e = self.parse_expr()?;
            self.expect(&Token::Colon, ":")?;
            let else_e = self.parse_expr()?;
            cond = Expr::Ternary {
                cond: Box::new(cond),
                then_expr: Box::new(then_e),
                else_expr: Box::new(else_e),
            };
        }
        Ok(cond)
    }

    fn parse_assignment(&mut self) -> Result<Expr, ParseError> {
        let lhs = self.parse_binary(0)?;
        if let Expr::Variable { name, .. } = &lhs {
            if self.check_op("=") {
                self.advance();
                let rhs = self.parse_assignment()?;
                return Ok(Expr::Assign {
                    name: name.clone(),
                    value: Box::new(rhs),
                });
            }
        }
        Ok(lhs)
    }

    fn parse_binary(&mut self, min_prec: i32) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_postfix()?;
        loop {
            let prec = self.infix_prec();
            if prec <= 0 || prec < min_prec {
                break;
            }
            let op = match self.peek_token() {
                Token::Op(s) => s,
                _ => break,
            };
            self.advance();
            let mut rhs = self.parse_postfix()?;
            let next = self.infix_prec();
            if prec < next {
                rhs = self.parse_binary(prec + 1)?;
            }
            lhs = Expr::Binary {
                op,
                left: Box::new(lhs),
                right: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_unary()?;
        loop {
            if !self.check(&Token::Dot) {
                break;
            }
            self.advance();
            let (field, span) = self.expect_ident_spanned("フィールド名")?;
            if self.check(&Token::LParen) {
                self.advance();
                let args = self.parse_call_args()?;
                self.expect(&Token::RParen, ")")?;
                expr = Expr::MethodCall {
                    receiver: Box::new(expr),
                    method: field,
                    args,
                    span: Some(span),
                };
            } else {
                expr = Expr::Field {
                    object: Box::new(expr),
                    field,
                };
            }
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.check_op("-") {
            self.advance();
            let o = self.parse_unary()?;
            return Ok(Expr::Binary {
                op: "-".to_string(),
                left: Box::new(Expr::Number(0.0)),
                right: Box::new(o),
            });
        }
        if self.check_op("+") {
            self.advance();
            return self.parse_unary();
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        if self.check(&Token::This) {
            self.advance();
            return Ok(Expr::This);
        }
        match self.peek_token() {
            Token::Number(n) => {
                self.advance();
                Ok(Expr::Number(n))
            }
            Token::StringLiteral(s) => {
                self.advance();
                Ok(Expr::String(s))
            }
            Token::Ident(name) => {
                let span = self.current_span();
                self.advance();
                if self.check(&Token::LParen) {
                    self.advance();
                    let args = self.parse_call_args()?;
                    self.expect(&Token::RParen, ")")?;
                    Ok(Expr::Call { callee: name, args })
                } else {
                    Ok(Expr::Variable {
                        name,
                        span: Some(span),
                    })
                }
            }
            Token::LParen => {
                self.advance();
                let e = self.parse_expr()?;
                self.expect(&Token::RParen, ")")?;
                Ok(e)
            }
            _ => Err(self.err_here("式を書いてください")),
        }
    }

    fn parse_call_args(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        if self.check(&Token::RParen) {
            return Ok(args);
        }
        loop {
            args.push(self.parse_expr()?);
            if self.check(&Token::Comma) {
                self.advance();
                continue;
            }
            break;
        }
        Ok(args)
    }

    fn infix_prec(&self) -> i32 {
        match self.peek_token() {
            Token::Op(op) => *self.prec.get(&op).unwrap_or(&0),
            _ => -1,
        }
    }

    fn peek_token(&self) -> Token {
        self.tokens
            .get(self.pos)
            .map(|t| t.token.clone())
            .unwrap_or(Token::Semi)
    }

    fn check(&self, tok: &Token) -> bool {
        if self.at_end() {
            return false;
        }
        match (&self.tokens[self.pos].token, tok) {
            (Token::Ident(a), Token::Ident(b)) => a == b,
            (Token::Number(a), Token::Number(b)) => (a - b).abs() < f64::EPSILON,
            (Token::Op(a), Token::Op(b)) => a == b,
                    (Token::StringLiteral(a), Token::StringLiteral(b)) => a == b,
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b)
                && matches!(
                    (a, b),
                    (Token::Import, Token::Import)
                        | (Token::From, Token::From)
                        | (Token::Function, Token::Function)
                        | (Token::Extern, Token::Extern)
                        | (Token::Let, Token::Let)
                        | (Token::Return, Token::Return)
                        | (Token::If, Token::If)
                        | (Token::Else, Token::Else)
                        | (Token::For, Token::For)
                        | (Token::Class, Token::Class)
                        | (Token::Constructor, Token::Constructor)
                        | (Token::This, Token::This)
                        | (Token::Private, Token::Private)
                        | (Token::LParen, Token::LParen)
                        | (Token::RParen, Token::RParen)
                        | (Token::LBrace, Token::LBrace)
                        | (Token::RBrace, Token::RBrace)
                        | (Token::LBracket, Token::LBracket)
                        | (Token::RBracket, Token::RBracket)
                        | (Token::Comma, Token::Comma)
                        | (Token::Semi, Token::Semi)
                        | (Token::Question, Token::Question)
                        | (Token::Colon, Token::Colon)
                        | (Token::Dot, Token::Dot)
                ),
        }
    }

    fn advance(&mut self) {
        if !self.at_end() {
            self.pos += 1;
        }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn expect(&mut self, tok: &Token, what: &'static str) -> Result<(), ParseError> {
        if self.check(tok) {
            self.advance();
            Ok(())
        } else {
            Err(self.err_here(what))
        }
    }

    fn expect_ident(&mut self, what: &'static str) -> Result<String, ParseError> {
        self.expect_ident_spanned(what).map(|(name, _)| name)
    }

    fn expect_ident_spanned(&mut self, what: &'static str) -> Result<(String, SourceSpan), ParseError> {
        if let Token::Ident(name) = self.peek_token() {
            let span = SourceSpan::from(self.tokens[self.pos].span);
            self.advance();
            Ok((name, span))
        } else {
            Err(self.err_here(what))
        }
    }

    fn current_span(&self) -> SourceSpan {
        self.tokens
            .get(self.pos)
            .map(|t| SourceSpan::from(t.span))
            .unwrap_or(SourceSpan {
                line: 1,
                column: 1,
            })
    }

    fn expect_string(&mut self, what: &'static str) -> Result<String, ParseError> {
        if let Token::StringLiteral(s) = self.peek_token() {
            self.advance();
            Ok(s)
        } else {
            Err(self.err_here(what))
        }
    }

    fn check_op(&self, op: &str) -> bool {
        matches!(self.peek_token(), Token::Op(ref s) if s == op)
    }

    fn err_here(&self, what: &'static str) -> ParseError {
        let line = self.tokens.get(self.pos).map(|t| t.span.line).unwrap_or(1);
        ParseError {
            line,
            message: what,
        }
    }
}

pub fn parse_source_file(source: &str) -> Result<SourceFile, (usize, &'static str)> {
    let mut p = Parser::new(source).map_err(|e| (e.line, e.message))?;
    p.parse_source_file().map_err(|e| (e.line, e.message))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_console_log_in_method() {
        let src = r#"
class Foo {
  run() {
    console.log(1);
    return 1;
  }
}
"#;
        let file = parse_source_file(src).expect("parse");
        assert_eq!(file.class.name, "Foo");
    }

    #[test]
    fn parse_import_and_class() {
        let src = r#"
import { SumService } from './sum-service.nx';
class App {
  constructor(private sum: SumService) {}
  run() { return this.sum.compute(); }
}
"#;
        let file = parse_source_file(src).expect("parse");
        assert_eq!(file.imports.len(), 1);
        assert_eq!(file.class.name, "App");
    }
}