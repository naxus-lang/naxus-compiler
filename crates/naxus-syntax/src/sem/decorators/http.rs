//! HTTP 用 compile-time decorator handler（stdlib の `Get` / `Controller`）。

use std::collections::HashMap;

use crate::ast::{
    Block, ClassDecl, Decorator, Expr, MethodDecl, MethodParam, Stmt,
};
use crate::sem::decorators::{
    string_from_arg, validate_const_arg, DecoratorApplication, DecoratorArtifacts,
    DecoratorDefinition, DecoratorSite,
};
use crate::sem::di::ResolvedDi;
use crate::sem::types::{
    method_return_type, ValType, HTTP_HANDLE_METHOD, HTTP_REQUEST_STRUCT, HTTP_RESPONSE_STRUCT,
};

#[derive(Debug, Clone)]
pub struct HttpRoute {
    pub http_method: String,
    pub path: String,
    pub handler_method: String,
}

pub fn validate_controller_args(dec: &Decorator) -> Result<(), String> {
    match dec.args.len() {
        0 => Ok(()),
        1 => validate_const_arg(&dec.args[0], "string"),
        n => Err(format!(
            "デコレータ `@Controller` の引数は 0 個または 1 個です（いま: {n}）"
        )),
    }
}

pub fn accumulate_http(
    applications: &[DecoratorApplication],
    classes: &HashMap<String, ClassDecl>,
    definitions: &HashMap<String, DecoratorDefinition>,
    artifacts: &mut DecoratorArtifacts,
) -> Result<(), String> {
    let mut prefixes: HashMap<String, String> = HashMap::new();
    let mut routes_by_class: HashMap<String, Vec<HttpRoute>> = HashMap::new();

    for app in applications {
        if app.decorator_name == "Controller" {
            let DecoratorSite::Class { class_name } = &app.site else {
                return Err(format!(
                    "デコレータ `@Controller` は class にだけ付けられます（いま: {class_name} のメソッド）",
                    class_name = match &app.site {
                        DecoratorSite::Method { class_name, .. } => class_name,
                        _ => unreachable!(),
                    }
                ));
            };
            if !definitions.contains_key("Controller") {
                continue;
            }
            let prefix = controller_prefix_args(&app.args)?;
            prefixes.insert(class_name.clone(), prefix);
        }
    }

    for app in applications {
        if app.decorator_name != "Get" && app.decorator_name != "Post" {
            continue;
        }
        if !definitions.contains_key(&app.decorator_name) {
            continue;
        }
        let DecoratorSite::Method {
            class_name,
            method_name,
        } = &app.site
        else {
            return Err(format!(
                "デコレータ `@Get` はメソッドにだけ付けられます（いま: class {class_name}）",
                class_name = match &app.site {
                    DecoratorSite::Class { class_name } => class_name,
                    _ => unreachable!(),
                }
            ));
        };
        let class = classes
            .get(class_name)
            .ok_or_else(|| format!("内部エラー: class がありません: {class_name}"))?;
        if class.methods.iter().any(|m| m.name == HTTP_HANDLE_METHOD) {
            return Err(format!(
                "class {class_name}: 手書きの `handle()` と `@Get` は同時に使えません"
            ));
        }
        let method = class
            .methods
            .iter()
            .find(|m| m.name == *method_name)
            .ok_or_else(|| format!("内部エラー: method がありません: {class_name}.{method_name}"))?;
        let is_post = app.decorator_name == "Post";
        if is_post {
            if method.params.len() != 1 {
                return Err(format!(
                    "class {class_name}.{method_name}(): `@Post` は `req: {HTTP_REQUEST_STRUCT}` の仮引数 1 個が必要です"
                ));
            }
            if method.params[0].type_name != HTTP_REQUEST_STRUCT {
                return Err(format!(
                    "class {class_name}.{method_name}(): `@Post` の仮引数は `{HTTP_REQUEST_STRUCT}` 型です"
                ));
            }
        } else if !method.params.is_empty() {
            return Err(format!(
                "class {class_name}.{method_name}(): `@Get` 付きメソッドは仮引数なしである必要があります"
            ));
        }
        let path = string_from_arg(&app.args[0])?;
        let prefix = prefixes.get(class_name).map(|s| s.as_str()).unwrap_or("");
        let route = HttpRoute {
            http_method: if is_post {
                "POST".to_string()
            } else {
                "GET".to_string()
            },
            path: join_controller_path(prefix, &path),
            handler_method: method_name.clone(),
        };
        routes_by_class
            .entry(class_name.clone())
            .or_default()
            .push(route);
    }

    artifacts.http_routes = routes_by_class;
    Ok(())
}

pub fn validate_routes(di: &ResolvedDi, http_routes: &HashMap<String, Vec<HttpRoute>>) -> Result<(), String> {
    if !http_routes.is_empty()
        && (!di.structs.contains_key(HTTP_REQUEST_STRUCT) || !di.structs.contains_key(HTTP_RESPONSE_STRUCT))
    {
        return Err(
            "HTTP デコレータを使うには struct `HttpRequest` と `HttpResponse` を import してください"
                .to_string(),
        );
    }
    for (class_name, routes) in http_routes {
        let class = di
            .classes
            .get(class_name)
            .ok_or_else(|| format!("内部エラー: クラスがありません: {class_name}"))?;
        for route in routes {
            if !class.methods.iter().any(|m| m.name == route.handler_method) {
                return Err(format!(
                    "内部エラー: ルート先メソッドがありません: {class_name}.{}",
                    route.handler_method
                ));
            }
            let ret = method_return_type(di, class_name, &route.handler_method)
                .map_err(|d| d.to_string())?;
            if ret != ValType::Struct(HTTP_RESPONSE_STRUCT.to_string()) {
                return Err(format!(
                    "class {class_name}.{}(): `@Get` の戻りは `{HTTP_RESPONSE_STRUCT}` である必要があります",
                    route.handler_method
                ));
            }
        }
    }
    Ok(())
}

pub fn synthetic_http_handle_method(routes: &[HttpRoute]) -> MethodDecl {
    let mut stmts = Vec::new();
    for route in routes {
        let handler_args = if route.http_method == "POST" {
            vec![Expr::Variable {
                name: "req".to_string(),
                span: None,
            }]
        } else {
            vec![]
        };
        stmts.push(Stmt::If {
            cond: route_match_expr(route),
            then_branch: Block {
                stmts: vec![Stmt::Return(Expr::MethodCall {
                    receiver: Box::new(Expr::This),
                    method: route.handler_method.clone(),
                    type_args: vec![],
                    args: handler_args,
                    span: None,
                })],
            },
            else_branch: None,
        });
    }
    stmts.push(Stmt::Return(Expr::New {
        type_name: HTTP_RESPONSE_STRUCT.to_string(),
        type_args: vec![],
        entries: vec![],
        struct_fields: vec![
            ("status".to_string(), Expr::Number(404.0)),
            ("body".to_string(), Expr::String("Not Found".to_string())),
        ],
        span: None,
    }));

    MethodDecl {
        name: HTTP_HANDLE_METHOD.to_string(),
        decorators: vec![],
        params: vec![MethodParam {
            name: "req".to_string(),
            type_name: HTTP_REQUEST_STRUCT.to_string(),
        }],
        body: Block { stmts },
    }
}

fn route_match_expr(route: &HttpRoute) -> Expr {
    let req_field = |field: &str| Expr::Field {
        object: Box::new(Expr::Variable {
            name: "req".to_string(),
            span: None,
        }),
        field: field.to_string(),
    };
    let str_eq = |field: &str, lit: &str| Expr::Call {
        callee: "naxus_string_eq".to_string(),
        args: vec![req_field(field), Expr::String(lit.to_string())],
    };
    Expr::Binary {
        op: "*".to_string(),
        left: Box::new(str_eq("method", &route.http_method)),
        right: Box::new(str_eq("path", &route.path)),
    }
}

fn controller_prefix_args(args: &[Expr]) -> Result<String, String> {
    match args.len() {
        0 => Ok(String::new()),
        1 => string_from_arg(&args[0]),
        n => Err(format!(
            "デコレータ `@Controller` の引数は 0 個または 1 個です（いま: {n}）"
        )),
    }
}

fn join_controller_path(prefix: &str, path: &str) -> String {
    let mut p = prefix.trim().to_string();
    if !p.is_empty() && !p.starts_with('/') {
        p = format!("/{p}");
    }
    let mut r = path.trim().to_string();
    if r.is_empty() {
        return p;
    }
    if !r.starts_with('/') {
        r = format!("/{r}");
    }
    if p.is_empty() {
        r
    } else {
        format!("{}{}", p.trim_end_matches('/'), r)
    }
}