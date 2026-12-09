//! LLVM IR をテキストで生成（inkwell / ランタイム LLVM リンクなし）。

use std::collections::HashMap;

use naxus_syntax::ast::{
    Block, ClassDecl, Expr, FunctionAst, Program, Stmt, StructDecl, TopLevel,
};
use naxus_syntax::di::{provider_order, resolve, ResolvedDi};
use naxus_syntax::synthetic_http_handle_method;
use naxus_syntax::layout::arena_layout;
use naxus_syntax::{
    entry_run_return_type, extern_param_types, extern_return_type, infer_method_return,
    method_param_types, method_return_type, ValType,
};
use naxus_syntax::HTTP_RESPONSE_STRUCT;

#[derive(Debug, Clone, Copy, Default)]
pub enum DiStorage {
    /// 既定: 1 回の `malloc` で DI 閉包を載せ、`run` 後に `free`。
    #[default]
    Arena,
    /// `naxus graph` で候補と判定されたときのみ `--di-stack` で選択可。
    Stack,
}

pub fn emit_module(program: &Program, storage: DiStorage) -> Result<String, String> {
    let di = resolve(program)?;

    let mut out = String::from("; ModuleID = 'naxus'\nsource_filename = \"naxus\"\n\n");
    out.push_str("declare ptr @malloc(i64)\n");
    out.push_str("declare void @free(ptr)\n");
    out.push_str("declare void @naxus_console_log(double)\n");
    out.push_str("declare void @naxus_console_log_many(i32, ptr)\n");
    out.push_str("%Naxus.String = type { ptr, i64 }\n");
    out.push_str("declare void @naxus_print_string(ptr)\n");
    out.push_str("declare ptr @naxus_string_dup(ptr)\n");
    out.push_str("declare double @naxus_http_serve(double, ptr, ptr)\n");
    out.push_str("declare double @naxus_kv_set(ptr, ptr)\n");
    out.push_str("declare ptr @naxus_kv_get(ptr)\n");
    out.push_str("declare double @naxus_kv_del(ptr)\n");
    out.push_str("declare double @naxus_map_set_string(ptr, ptr, ptr)\n");
    out.push_str("declare ptr @naxus_map_get_string(ptr, ptr)\n");
    out.push_str("declare double @naxus_map_set_point(ptr, ptr, ptr)\n");
    out.push_str("declare double @naxus_map_get_point_into(ptr, ptr, ptr)\n");
    out.push_str("declare double @naxus_string_eq(ptr, ptr)\n");

    let mut string_literals: Vec<String> = Vec::new();

    const LINKED_IN_RT: &[&str] = &["naxus_string_dup"];
    for item in &program.items {
        if let TopLevel::Function(f) = item {
            if f.is_extern && !LINKED_IN_RT.contains(&f.name.as_str()) {
                out.push_str(&emit_declare_extern_fn(&di, f)?);
                out.push('\n');
            }
        }
    }

    emit_class_types(&mut out, &di)?;
    emit_struct_types(&mut out, &di)?;
    if di.structs.contains_key(HTTP_RESPONSE_STRUCT) {
        out.push_str("@naxus.http.response.scratch = private global %HttpResponse zeroinitializer\n\n");
    }
    out.push('\n');
    emit_class_methods(&mut out, &di, &mut string_literals)?;
    emit_string_literals(&mut out, &string_literals);
    out.push('\n');
    match storage {
        DiStorage::Arena => emit_bootstrap_main_arena(&mut out, &di)?,
        DiStorage::Stack => emit_bootstrap_main_stack(&mut out, &di)?,
    }
    out.push('\n');
    out.push_str(emit_lli_exit_wrapper());

    Ok(out)
}

fn type_name(class: &str) -> String {
    format!("%{class}")
}

fn method_symbol(class: &str, method: &str) -> String {
    format!("{class}_{method}")
}

fn init_symbol(class: &str) -> String {
    format!("{class}_init")
}

fn emit_struct_types(out: &mut String, di: &ResolvedDi) -> Result<(), String> {
    let mut names: Vec<_> = di.structs.keys().collect();
    names.sort();
    for name in names {
        let st = di.structs.get(name).expect("validated");
        out.push_str(&format!("{} = type {{ ", type_name(name)));
        let fields: Vec<&str> = st
            .fields
            .iter()
            .map(|f| llvm_struct_field_type(&f.type_name))
            .collect();
        out.push_str(&fields.join(", "));
        out.push_str(" }\n");
    }
    Ok(())
}

fn llvm_struct_field_type(type_name: &str) -> &'static str {
    match type_name {
        "double" => "double",
        "string" => "ptr",
        _ => "ptr",
    }
}

fn struct_field_val_type(decl: &StructDecl, field: &str) -> Result<ValType, String> {
    let f = decl
        .fields
        .iter()
        .find(|f| f.name == field)
        .ok_or_else(|| format!("未知のフィールドです: {field}"))?;
    match f.type_name.as_str() {
        "double" => Ok(ValType::Double),
        "string" => Ok(ValType::String),
        other => Err(format!("未対応のフィールド型です: {other}")),
    }
}

fn struct_field_index(decl: &StructDecl, field: &str) -> Result<u32, String> {
    decl.fields
        .iter()
        .position(|f| f.name == field)
        .map(|i| i as u32)
        .ok_or_else(|| format!("未知のフィールドです: {field}"))
}

fn emit_class_types(out: &mut String, di: &ResolvedDi) -> Result<(), String> {
    for name in &di.providers {
        let class = di.classes.get(name).expect("validated");
        let n = class.ctor_params.len();
        if n == 0 {
            out.push_str(&format!("{0} = type {{ }}\n", type_name(name)));
        } else {
            let fields = std::iter::repeat_n("ptr", n)
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("{} = type {{ {fields} }}\n", type_name(name)));
        }
    }
    if di.classes.contains_key("Map") && !di.providers.iter().any(|n| n == "Map") {
        out.push_str("%Map = type { }\n");
    }
    Ok(())
}

fn emit_class_methods(
    out: &mut String,
    di: &ResolvedDi,
    string_literals: &mut Vec<String>,
) -> Result<(), String> {
    for name in &di.providers {
        if name == "Map" {
            continue;
        }
        let class = di.classes.get(name).expect("validated");
        out.push_str(&emit_class_init(class)?);
        out.push('\n');
        for method in &class.methods {
            out.push_str(&emit_class_method(di, class, method, string_literals)?);
            out.push('\n');
        }
        if let Some(routes) = di.decorator_artifacts.http_routes.get(name) {
            if !routes.is_empty() {
                let handle = synthetic_http_handle_method(routes);
                out.push_str(&emit_class_method(di, class, &handle, string_literals)?);
                out.push('\n');
            }
        }
    }
    if let Some(map_class) = di.classes.get("Map") {
        if di.providers.iter().any(|n| n == "Map") {
            out.push_str(&emit_class_init(map_class)?);
            out.push('\n');
        }
        for method in &map_class.methods {
            out.push_str(&emit_class_method(di, map_class, method, string_literals)?);
            out.push('\n');
        }
    }
    Ok(())
}

fn emit_class_init(class: &ClassDecl) -> Result<String, String> {
    let mut params = vec!["ptr %this".to_string()];
    for (i, p) in class.ctor_params.iter().enumerate() {
        params.push(format!("ptr %{}", p.name));
        let _ = i;
    }
    let mut s = format!(
        "define void @{}({}) {{\nentry:\n",
        init_symbol(&class.name),
        params.join(", ")
    );
    for (i, p) in class.ctor_params.iter().enumerate() {
        s.push_str(&format!(
            "  %gep{i} = getelementptr {}, ptr %this, i32 0, i32 {i}\n",
            type_name(&class.name)
        ));
        s.push_str(&format!(
            "  store ptr %{}, ptr %gep{i}, align 8\n",
            p.name
        ));
    }
    s.push_str("  ret void\n}\n");
    Ok(s)
}

fn emit_class_method(
    di: &ResolvedDi,
    class: &ClassDecl,
    method: &naxus_syntax::ast::MethodDecl,
    string_literals: &mut Vec<String>,
) -> Result<String, String> {
    if class.name == "Map" {
        return emit_builtin_map_method(di, method);
    }
    let return_type = infer_method_return(di, class, method).map_err(|d| d.to_string())?;
    let param_types = method_param_types(di, method).map_err(|d| d.to_string())?;
    let mut param_names = vec!["this".to_string()];
    param_names.extend(method.params.iter().map(|p| p.name.clone()));

    let field_map: HashMap<String, (u32, String)> = class
        .ctor_params
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.clone(), (i as u32, p.type_name.clone())))
        .collect();

    let mut emit = FnEmit::new_method(
        &param_names,
        param_types,
        MethodContext {
            class_name: class.name.clone(),
            fields: field_map,
        },
        di,
        return_type,
        string_literals,
    );
    emit.emit_block(&method.body, false)?;
    if !emit.returned {
        return Err("メソッドは return で終わる必要があります".to_string());
    }
    let ret_llvm = llvm_val_type(&emit.return_type);
    let mut s = format!(
        "define {ret_llvm} @{}(ptr %this",
        method_symbol(&class.name, &method.name)
    );
    for p in &method.params {
        let ty = emit
            .param_val_types
            .get(&p.name)
            .ok_or_else(|| format!("内部エラー: 仮引数型がありません: {}", p.name))?;
        match ty {
            ValType::Double => s.push_str(&format!(", double %{}", p.name)),
            ValType::Struct(_) => s.push_str(&format!(", ptr %{}", p.name)),
            ValType::String | ValType::Native | ValType::MapInstance { .. } => {
                s.push_str(&format!(", ptr %{}", p.name))
            }
        }
    }
    s.push_str(") {\n");
    s.push_str(&emit.finish_body());
    s.push_str("}\n");
    Ok(s)
}

fn emit_bootstrap_main_arena(out: &mut String, di: &ResolvedDi) -> Result<(), String> {
    let order = provider_order(&di.providers, &di.classes)?;
    let layout = arena_layout(di)?;
    let mut s = String::from("define double @__naxus_user_main() {\nentry:\n");
    s.push_str(&format!(
        "  %arena = call ptr @malloc(i64 {})\n",
        layout.total_bytes
    ));

    let mut instances: HashMap<String, String> = HashMap::new();
    for slot in &layout.slots {
        let inst = format!("%{}_inst", slot.name);
        s.push_str(&format!(
            "  {inst} = getelementptr i8, ptr %arena, i64 {}\n",
            slot.offset
        ));
        instances.insert(slot.name.clone(), inst);
    }
    emit_inits_and_run(&mut s, &order, di, &instances)?;

    s.push_str("  call void @free(ptr %arena)\n");
    s.push_str("  ret double %ret\n}\n");
    out.push_str(&s);
    Ok(())
}

fn emit_bootstrap_main_stack(out: &mut String, di: &ResolvedDi) -> Result<(), String> {
    let order = provider_order(&di.providers, &di.classes)?;
    let mut s = String::from("define double @__naxus_user_main() {\nentry:\n");
    let mut instances: HashMap<String, String> = HashMap::new();

    for class_name in &order {
        let inst = format!("%{class_name}_inst");
        s.push_str(&format!(
            "  {inst} = alloca {}, align 8\n",
            type_name(class_name)
        ));
        instances.insert(class_name.clone(), inst);
    }

    emit_inits_and_run(&mut s, &order, di, &instances)?;
    s.push_str("  ret double %ret\n}\n");
    out.push_str(&s);
    Ok(())
}

fn emit_inits_and_run(
    s: &mut String,
    order: &[String],
    di: &ResolvedDi,
    instances: &HashMap<String, String>,
) -> Result<(), String> {
    for class_name in order {
        let class = di.classes.get(class_name).expect("validated");
        let inst = instances
            .get(class_name)
            .ok_or_else(|| "インスタンスがありません".to_string())?;
        emit_init_call(s, class_name, class, inst, instances)?;
    }

    let entry_ptr = instances
        .get(&di.entry_class)
        .ok_or_else(|| "エントリクラスのインスタンスがありません".to_string())?;
    let run_ret = entry_run_return_type(di).map_err(|d| d.to_string())?;
    let sym = method_symbol(&di.entry_class, &di.entry_method);
    match run_ret {
        ValType::Double => {
            s.push_str(&format!("  %ret = call double @{sym}(ptr {entry_ptr})\n"));
        }
        ValType::String => {
            s.push_str(&format!("  %ret_s = call ptr @{sym}(ptr {entry_ptr})\n"));
            s.push_str("  call void @naxus_print_string(ptr %ret_s)\n");
            s.push_str("  %ret = fadd double 0.0, 0.0\n");
        }
        ValType::Struct(_) => {
            return Err("App.run() の戻りに struct は使えません（MVP）".to_string());
        }
        ValType::Native | ValType::MapInstance { .. } => {
            return Err("App.run() の戻りに native / Map は使えません".to_string());
        }
    }
    Ok(())
}

fn emit_init_call(
    s: &mut String,
    class_name: &str,
    class: &ClassDecl,
    inst_ptr: &str,
    instances: &HashMap<String, String>,
) -> Result<(), String> {
    let mut args = vec![format!("ptr {inst_ptr}")];
    for dep in &class.ctor_params {
        let dep_ptr = instances
            .get(&dep.type_name)
            .ok_or_else(|| "DI の依存解決に失敗しました".to_string())?;
        args.push(format!("ptr {dep_ptr}"));
    }
    s.push_str(&format!(
        "  call void @{}({})\n",
        init_symbol(class_name),
        args.join(", ")
    ));
    Ok(())
}

fn emit_lli_exit_wrapper() -> &'static str {
    "\n; lli 実行用\n\
define i32 @main() {\n\
entry:\n\
  %naxus_ret = call double @__naxus_user_main()\n\
  %exit = fptosi double %naxus_ret to i32\n\
  ret i32 %exit\n\
}\n"
}

fn emit_declare_extern_fn(di: &ResolvedDi, func: &FunctionAst) -> Result<String, String> {
    let ret_ty = extern_return_type(di, func).map_err(|d| d.to_string())?;
    let param_tys = extern_param_types(di, func).map_err(|d| d.to_string())?;
    let mut params = Vec::new();
    for p in &func.params {
        let ty = param_tys
            .get(&p.name)
            .ok_or_else(|| format!("内部エラー: 仮引数型がありません: {}", p.name))?;
        let llvm = llvm_val_type(ty);
        params.push(format!("{llvm}"));
    }
    Ok(format!(
        "declare {} @{}({})",
        llvm_val_type(&ret_ty),
        &func.name,
        params.join(", ")
    ))
}

fn llvm_fn_name(name: &str) -> String {
    if name == "main" {
        "__naxus_user_main".to_string()
    } else {
        name.to_string()
    }
}

fn param_types_llvm(argc: usize) -> String {
    std::iter::repeat_n("double", argc)
        .collect::<Vec<_>>()
        .join(", ")
}

fn param_names_llvm(args: &[String]) -> String {
    args.iter()
        .map(|name| format!("double %{name}"))
        .collect::<Vec<_>>()
        .join(", ")
}

struct MethodContext {
    class_name: String,
    fields: HashMap<String, (u32, String)>,
}

struct EmittedBlock {
    label: String,
    insts: Vec<String>,
}

struct FnEmit<'a> {
    param_names: HashMap<String, ()>,
    param_val_types: HashMap<String, ValType>,
    local_allocas: HashMap<String, (String, ValType)>,
    entry_allocas: Vec<String>,
    blocks: Vec<EmittedBlock>,
    cur_block: usize,
    tmp: usize,
    label_id: usize,
    returned: bool,
    method_ctx: Option<MethodContext>,
    di: Option<&'a ResolvedDi>,
    return_type: ValType,
    string_literals: &'a mut Vec<String>,
}

impl<'a> FnEmit<'a> {
    fn new_fn(args: &[String], string_literals: &'a mut Vec<String>) -> Self {
        let param_val_types = args
            .iter()
            .map(|a| (a.clone(), ValType::Double))
            .collect();
        Self::new_inner(
            args,
            param_val_types,
            None,
            None,
            ValType::Double,
            string_literals,
        )
    }

    fn new_method(
        args: &[String],
        param_val_types: HashMap<String, ValType>,
        ctx: MethodContext,
        di: &'a ResolvedDi,
        return_type: ValType,
        string_literals: &'a mut Vec<String>,
    ) -> Self {
        Self::new_inner(
            args,
            param_val_types,
            Some(ctx),
            Some(di),
            return_type,
            string_literals,
        )
    }

    fn new_inner(
        args: &[String],
        param_val_types: HashMap<String, ValType>,
        method_ctx: Option<MethodContext>,
        di: Option<&'a ResolvedDi>,
        return_type: ValType,
        string_literals: &'a mut Vec<String>,
    ) -> Self {
        let param_names = args.iter().map(|a| (a.clone(), ())).collect();
        Self {
            param_names,
            param_val_types,
            local_allocas: HashMap::new(),
            entry_allocas: Vec::new(),
            blocks: vec![EmittedBlock {
                label: "entry".to_string(),
                insts: Vec::new(),
            }],
            cur_block: 0,
            tmp: 0,
            label_id: 0,
            returned: false,
            method_ctx,
            di,
            return_type,
            string_literals,
        }
    }

    fn fresh_tmp(&mut self) -> String {
        let n = self.tmp;
        self.tmp += 1;
        format!("%tmp{n}")
    }

    fn fresh_label(&mut self, prefix: &str) -> String {
        let n = self.label_id;
        self.label_id += 1;
        format!("{prefix}{n}")
    }

    fn emit_line(&mut self, line: String) {
        self.blocks[self.cur_block].insts.push(line);
    }

    fn start_block(&mut self, label: String) {
        self.blocks.push(EmittedBlock {
            label,
            insts: Vec::new(),
        });
        self.cur_block = self.blocks.len() - 1;
    }

    fn finish_body(&self) -> String {
        let mut out = String::new();
        for (i, block) in self.blocks.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&format!("{}:\n", block.label));
            if block.label == "entry" && !self.entry_allocas.is_empty() {
                for a in &self.entry_allocas {
                    out.push_str(a);
                    out.push('\n');
                }
            }
            for inst in &block.insts {
                out.push_str(inst);
                out.push('\n');
            }
        }
        out
    }

    fn declare_local(&mut self, name: &str, init: Option<&Expr>) -> Result<(), String> {
        if let Some(Expr::New { .. }) = init {
            let (v, ty) = self.emit_expr(init.as_ref().unwrap())?;
            self.local_allocas.insert(name.to_string(), (v, ty));
            return Ok(());
        }
        let ty = if let Some(init_expr) = init {
            self.emit_expr(init_expr)?.1
        } else {
            ValType::Double
        };
        let ptr = self.fresh_tmp();
        match ty {
            ValType::Double => {
                self.entry_allocas
                    .push(format!("  {ptr} = alloca double, align 8"));
            }
            ValType::String => {
                self.entry_allocas
                    .push(format!("  {ptr} = alloca ptr, align 8"));
            }
            ValType::Struct(ref struct_name) => {
                self.entry_allocas.push(format!(
                    "  {ptr} = alloca {}, align 8",
                    type_name(struct_name)
                ));
            }
            ValType::Native => {
                self.entry_allocas
                    .push(format!("  {ptr} = alloca ptr, align 8"));
            }
            ValType::MapInstance { .. } => {
                return Err("内部エラー: Map は new Map<…> { … } で初期化してください".to_string());
            }
        }
        self.local_allocas
            .insert(name.to_string(), (ptr.clone(), ty.clone()));
        if let Some(init_expr) = init {
            let (v, _) = self.emit_expr(init_expr)?;
            self.store_val(&ptr, ty, &v)?;
        }
        Ok(())
    }

    fn store_val(&mut self, ptr: &str, ty: ValType, val: &str) -> Result<(), String> {
        match ty {
            ValType::Double => {
                self.emit_line(format!("  store double {val}, ptr {ptr}, align 8"));
            }
            ValType::String => {
                let dup = self.fresh_tmp();
                self.emit_line(format!("  {dup} = call ptr @naxus_string_dup(ptr {val})"));
                self.emit_line(format!("  store ptr {dup}, ptr {ptr}, align 8"));
            }
            ValType::Struct(struct_name) => {
                self.emit_struct_copy(ptr, val, &struct_name)?;
            }
            ValType::Native | ValType::MapInstance { .. } => {
                self.emit_line(format!("  store ptr {val}, ptr {ptr}, align 8"));
            }
        }
        Ok(())
    }

    fn emit_struct_copy(&mut self, dest: &str, src: &str, struct_name: &str) -> Result<(), String> {
        let di = self
            .di
            .as_ref()
            .ok_or_else(|| "内部エラー: DI がありません".to_string())?;
        let decl = di
            .structs
            .get(struct_name)
            .ok_or_else(|| format!("struct が見つかりません: {struct_name}"))?;
        for (i, field) in decl.fields.iter().enumerate() {
            let src_gep = self.fresh_tmp();
            self.emit_line(format!(
                "  {src_gep} = getelementptr {}, ptr {src}, i32 0, i32 {i}",
                type_name(struct_name)
            ));
            let dest_gep = self.fresh_tmp();
            self.emit_line(format!(
                "  {dest_gep} = getelementptr {}, ptr {dest}, i32 0, i32 {i}",
                type_name(struct_name)
            ));
            match field.type_name.as_str() {
                "double" => {
                    let v = self.fresh_tmp();
                    self.emit_line(format!(
                        "  {v} = load double, ptr {src_gep}, align 8"
                    ));
                    self.emit_line(format!(
                        "  store double {v}, ptr {dest_gep}, align 8"
                    ));
                }
                "string" => {
                    let v = self.fresh_tmp();
                    self.emit_line(format!("  {v} = load ptr, ptr {src_gep}, align 8"));
                    let dup = self.fresh_tmp();
                    self.emit_line(format!("  {dup} = call ptr @naxus_string_dup(ptr {v})"));
                    self.emit_line(format!("  store ptr {dup}, ptr {dest_gep}, align 8"));
                }
                other => return Err(format!("未対応のフィールド型です: {other}")),
            }
        }
        Ok(())
    }

    fn load_local(&mut self, ptr: &str, ty: &ValType) -> String {
        let tmp = self.fresh_tmp();
        match ty {
            ValType::Double => {
                self.emit_line(format!("  {tmp} = load double, ptr {ptr}, align 8"));
            }
            ValType::String | ValType::Native | ValType::MapInstance { .. } => {
                self.emit_line(format!("  {tmp} = load ptr, ptr {ptr}, align 8"));
            }
            ValType::Struct(_) => {
                return ptr.to_string();
            }
        }
        tmp
    }

    fn emit_block(&mut self, block: &Block, tail_expr_ok: bool) -> Result<Option<String>, String> {
        let mut last_val = None;
        for stmt in &block.stmts {
            if self.returned {
                break;
            }
            last_val = self.emit_stmt(stmt)?;
        }
        Ok(if tail_expr_ok { last_val } else { None })
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<Option<String>, String> {
        match stmt {
            Stmt::Let { name, init } => {
                self.declare_local(name, init.as_ref())?;
                Ok(None)
            }
            Stmt::Return(expr) => {
                let (v, _) = self.emit_expr(expr)?;
                if matches!(
                    &self.return_type,
                    ValType::Struct(name) if name == HTTP_RESPONSE_STRUCT
                ) {
                    self.emit_copy_struct_fields_to_global(
                        &v,
                        HTTP_RESPONSE_STRUCT,
                        "@naxus.http.response.scratch",
                    )?;
                    self.emit_line("  ret ptr @naxus.http.response.scratch".to_string());
                } else {
                    let ret_llvm = llvm_val_type(&self.return_type);
                    self.emit_line(format!("  ret {ret_llvm} {v}"));
                }
                self.returned = true;
                Ok(None)
            }
            Stmt::Expr(expr) => Ok(Some(self.emit_expr(expr)?.0)),
            Stmt::If {
                cond,
                then_branch,
                else_branch,
            } => self.emit_if_stmt(cond, then_branch, else_branch.as_ref()),
            Stmt::For {
                init,
                cond,
                step,
                body,
            } => self.emit_for_stmt(init.as_deref(), cond.as_ref(), step.as_ref(), body),
            Stmt::Block(b) => self.emit_block(b, false),
        }
    }

    fn emit_if_stmt(
        &mut self,
        cond: &Expr,
        then_branch: &Block,
        else_branch: Option<&Block>,
    ) -> Result<Option<String>, String> {
        let (cond_v, _) = self.emit_expr(cond)?;
        let cmp = self.fresh_tmp();
        self.emit_line(format!(
            "  {cmp} = fcmp one double {cond_v}, {}",
            format_float(0.0)
        ));
        let then_label = self.fresh_label("then");
        let else_label = self.fresh_label("else");
        let merge_label = self.fresh_label("ifcont");
        self.emit_line(format!(
            "  br i1 {cmp}, label %{then_label}, label %{else_label}"
        ));

        self.start_block(then_label.clone());
        self.emit_block(then_branch, false)?;
        if !self.returned {
            self.emit_line(format!("  br label %{merge_label}"));
        }
        let then_ret = self.returned;
        self.returned = false;

        self.start_block(else_label.clone());
        if let Some(eb) = else_branch {
            self.emit_block(eb, false)?;
        }
        if !self.returned {
            self.emit_line(format!("  br label %{merge_label}"));
        }
        let else_ret = self.returned;
        self.returned = then_ret && else_ret;

        if !(then_ret && else_ret) {
            self.start_block(merge_label);
        }
        Ok(None)
    }

    fn emit_for_stmt(
        &mut self,
        init: Option<&Stmt>,
        cond: Option<&Expr>,
        step: Option<&Expr>,
        body: &Block,
    ) -> Result<Option<String>, String> {
        if let Some(init_stmt) = init {
            self.emit_stmt(init_stmt)?;
        }
        let header = self.fresh_label("forcond");
        let body_label = self.fresh_label("forbody");
        let step_label = self.fresh_label("forstep");
        let exit_label = self.fresh_label("forexit");

        self.emit_line(format!("  br label %{header}"));
        self.start_block(header.clone());
        if let Some(c) = cond {
            let (cv, _) = self.emit_expr(c)?;
            let cmp = self.fresh_tmp();
            self.emit_line(format!(
                "  {cmp} = fcmp one double {cv}, {}",
                format_float(0.0)
            ));
            self.emit_line(format!(
                "  br i1 {cmp}, label %{body_label}, label %{exit_label}"
            ));
        } else {
            self.emit_line(format!("  br label %{body_label}"));
        }
        self.start_block(body_label.clone());
        self.emit_block(body, false)?;
        if !self.returned {
            self.emit_line(format!("  br label %{step_label}"));
        } else {
            return Ok(None);
        }
        self.start_block(step_label);
        if let Some(s) = step {
            let _ = self.emit_expr(s)?;
        }
        self.emit_line(format!("  br label %{header}"));
        self.start_block(exit_label);
        Ok(None)
    }

    fn emit_console_log(&mut self, args: &[Expr]) -> Result<(String, ValType), String> {
        debug_assert!(!args.is_empty(), "check should reject empty console.log");
        if args.len() == 1 {
            let (val, _) = self.emit_expr(&args[0])?;
            self.emit_line(format!("  call void @naxus_console_log(double {val})"));
        } else {
            let n = args.len();
            let arr = self.fresh_tmp();
            self.emit_line(format!("  {arr} = alloca [{n} x double], align 8"));
            for (i, arg) in args.iter().enumerate() {
                let (val, _) = self.emit_expr(arg)?;
                let elem = self.fresh_tmp();
                self.emit_line(format!(
                    "  {elem} = getelementptr [{n} x double], ptr {arr}, i32 0, i32 {i}"
                ));
                self.emit_line(format!("  store double {val}, ptr {elem}, align 8"));
            }
            self.emit_line(format!(
                "  call void @naxus_console_log_many(i32 {n}, ptr {arr})"
            ));
        }
        let zero = self.fresh_tmp();
        self.emit_line(format!("  {zero} = fadd double 0.0, 0.0"));
        Ok((zero, ValType::Double))
    }

    fn emit_http_serve(&mut self, args: &[Expr]) -> Result<(String, ValType), String> {
        if args.len() != 2 {
            return Err("Http.serve は 2 引数です".to_string());
        }
        let (port, _) = self.emit_expr(&args[0])?;
        let Expr::Field { object, field } = &args[1] else {
            return Err("Http.serve の第2引数は this.フィールドです".to_string());
        };
        if !matches!(object.as_ref(), Expr::This) {
            return Err("Http.serve の第2引数は this.フィールドです".to_string());
        }
        let (inst_ptr, handler_class) = self.emit_field_ptr(object.as_ref(), field)?;
        let handle_sym = method_symbol(&handler_class, "handle");
        let tmp = self.fresh_tmp();
        self.emit_line(format!(
            "  {tmp} = call double @naxus_http_serve(double {port}, ptr {inst_ptr}, ptr @{handle_sym})"
        ));
        Ok((tmp, ValType::Double))
    }

    fn emit_struct_field_load(
        &mut self,
        struct_name: &str,
        struct_ptr: &str,
        field: &str,
    ) -> Result<(String, ValType), String> {
        let di = self
            .di
            .as_ref()
            .ok_or_else(|| "内部エラー: DI がありません".to_string())?;
        let decl = di
            .structs
            .get(struct_name)
            .ok_or_else(|| format!("struct が見つかりません: {struct_name}"))?;
        let idx = struct_field_index(decl, field)?;
        let fty = struct_field_val_type(decl, field)?;
        let gep = self.fresh_tmp();
        self.emit_line(format!(
            "  {gep} = getelementptr {}, ptr {struct_ptr}, i32 0, i32 {idx}",
            type_name(struct_name)
        ));
        let loaded = self.fresh_tmp();
        match fty {
            ValType::Double => {
                self.emit_line(format!(
                    "  {loaded} = load double, ptr {gep}, align 8"
                ));
            }
            ValType::String => {
                self.emit_line(format!("  {loaded} = load ptr, ptr {gep}, align 8"));
            }
            ValType::Struct(_) => {
                return Err("struct の入れ子フィールドは未対応です".to_string());
            }
            ValType::Native | ValType::MapInstance { .. } => {
                return Err("struct フィールドに native / Map は使えません".to_string());
            }
        }
        Ok((loaded, fty))
    }

    fn emit_copy_struct_fields_to_global(
        &mut self,
        src: &str,
        struct_name: &str,
        global: &str,
    ) -> Result<(), String> {
        let di = self
            .di
            .as_ref()
            .ok_or_else(|| "内部エラー: DI がありません".to_string())?;
        let decl = di
            .structs
            .get(struct_name)
            .ok_or_else(|| format!("struct が見つかりません: {struct_name}"))?;
        for (i, field_decl) in decl.fields.iter().enumerate() {
            let src_gep = self.fresh_tmp();
            self.emit_line(format!(
                "  {src_gep} = getelementptr {}, ptr {src}, i32 0, i32 {i}",
                type_name(struct_name)
            ));
            let dst_gep = self.fresh_tmp();
            self.emit_line(format!(
                "  {dst_gep} = getelementptr {}, ptr {global}, i32 0, i32 {i}",
                type_name(struct_name)
            ));
            match field_decl.type_name.as_str() {
                "double" => {
                    let v = self.fresh_tmp();
                    self.emit_line(format!("  {v} = load double, ptr {src_gep}, align 8"));
                    self.emit_line(format!("  store double {v}, ptr {dst_gep}, align 8"));
                }
                "string" => {
                    let v = self.fresh_tmp();
                    self.emit_line(format!("  {v} = load ptr, ptr {src_gep}, align 8"));
                    let dup = self.fresh_tmp();
                    self.emit_line(format!("  {dup} = call ptr @naxus_string_dup(ptr {v})"));
                    self.emit_line(format!("  store ptr {dup}, ptr {dst_gep}, align 8"));
                }
                other => return Err(format!("コピー未対応のフィールド型です: {other}")),
            }
        }
        Ok(())
    }

    fn emit_struct_lit(
        &mut self,
        st_name: &str,
        fields: &[(String, Expr)],
    ) -> Result<(String, ValType), String> {
        let di = self
            .di
            .as_ref()
            .ok_or_else(|| "内部エラー: DI がありません".to_string())?;
        let decl = di
            .structs
            .get(st_name)
            .ok_or_else(|| format!("struct が見つかりません: {st_name}"))?;
        let tmp = self.fresh_tmp();
        self.entry_allocas.push(format!(
            "  {tmp} = alloca {}, align 8",
            type_name(st_name)
        ));
        for (i, field_decl) in decl.fields.iter().enumerate() {
            let (_, expr) = fields
                .iter()
                .find(|(n, _)| n == &field_decl.name)
                .ok_or_else(|| format!("struct リテラルにフィールド {} がありません", field_decl.name))?;
            let (v, val_ty) = self.emit_expr(expr)?;
            let gep = self.fresh_tmp();
            self.emit_line(format!(
                "  {gep} = getelementptr {}, ptr {tmp}, i32 0, i32 {i}",
                type_name(st_name)
            ));
            match val_ty {
                ValType::Double => {
                    self.emit_line(format!("  store double {v}, ptr {gep}, align 8"));
                }
                ValType::String => {
                    let dup = self.fresh_tmp();
                    self.emit_line(format!("  {dup} = call ptr @naxus_string_dup(ptr {v})"));
                    self.emit_line(format!("  store ptr {dup}, ptr {gep}, align 8"));
                }
                ValType::Struct(_) => {
                    return Err("struct リテラルに struct フィールドは未対応です".to_string());
                }
                ValType::Native | ValType::MapInstance { .. } => {
                    return Err("struct リテラルに native / Map フィールドは未対応です".to_string());
                }
            }
        }
        Ok((tmp, ValType::Struct(st_name.to_string())))
    }

    fn emit_kv_set(&mut self, args: &[Expr]) -> Result<(String, ValType), String> {
        if args.len() != 2 {
            return Err("Kv.set は 2 引数です".to_string());
        }
        let (k, _) = self.emit_expr(&args[0])?;
        let (v, _) = self.emit_expr(&args[1])?;
        let tmp = self.fresh_tmp();
        self.emit_line(format!(
            "  {tmp} = call double @naxus_kv_set(ptr {k}, ptr {v})"
        ));
        Ok((tmp, ValType::Double))
    }

    fn emit_kv_get(&mut self, args: &[Expr]) -> Result<(String, ValType), String> {
        if args.len() != 1 {
            return Err("Kv.get は 1 引数です".to_string());
        }
        let (k, _) = self.emit_expr(&args[0])?;
        let tmp = self.fresh_tmp();
        self.emit_line(format!("  {tmp} = call ptr @naxus_kv_get(ptr {k})"));
        Ok((tmp, ValType::String))
    }

    fn emit_kv_del(&mut self, args: &[Expr]) -> Result<(String, ValType), String> {
        if args.len() != 1 {
            return Err("Kv.del は 1 引数です".to_string());
        }
        let (k, _) = self.emit_expr(&args[0])?;
        let tmp = self.fresh_tmp();
        self.emit_line(format!("  {tmp} = call double @naxus_kv_del(ptr {k})"));
        Ok((tmp, ValType::Double))
    }

    fn emit_field_ptr(&mut self, object: &Expr, field: &str) -> Result<(String, String), String> {
        let Some(ctx) = self.method_ctx.as_ref() else {
            return Err("フィールド参照はクラスメソッド内のみです".to_string());
        };
        if !matches!(object, Expr::This) {
            return Err("this.x のみ対応しています".to_string());
        }
        let (index, type_name) = ctx
            .fields
            .get(field)
            .ok_or_else(|| format!("未知のフィールドです: {field}"))?
            .clone();
        let owner = ctx.class_name.clone();
        let gep = self.fresh_tmp();
        self.emit_line(format!(
            "  {gep} = getelementptr {}, ptr %this, i32 0, i32 {index}",
            type_name_mangled(&owner)
        ));
        let loaded = self.fresh_tmp();
        self.emit_line(format!("  {loaded} = load ptr, ptr {gep}, align 8"));
        Ok((loaded, type_name.clone()))
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<(String, ValType), String> {
        match expr {
            Expr::Number(n) => Ok((format_float(*n), ValType::Double)),
            Expr::String(s) => {
                let id = intern_string_literal(self.string_literals, s);
                Ok((format!("@naxus.str.{id}"), ValType::String))
            }
            Expr::This => Ok(("%this".to_string(), ValType::Native)),
            Expr::Variable { name, span: _ } => {
                if self.param_names.contains_key(name) {
                    if name == "this" {
                        return Ok(("%this".to_string(), ValType::Native));
                    }
                    if let Some(ty) = self.param_val_types.get(name) {
                        return match ty {
                            ValType::Struct(_) | ValType::Native => {
                                Ok((format!("%{name}"), ty.clone()))
                            }
                            ValType::Double => Ok((format!("%{name}"), ValType::Double)),
                            ValType::String => Ok((format!("%{name}"), ValType::String)),
                            ValType::MapInstance { .. } => {
                                Err("メソッド仮引数に Map は使えません".to_string())
                            }
                        };
                    }
                    return Ok((format!("%{name}"), ValType::Double));
                }
                if let Some((ptr, ty)) = self.local_allocas.get(name).cloned() {
                    match ty {
                        ValType::Struct(_) | ValType::MapInstance { .. } => Ok((ptr, ty)),
                        _ => Ok((self.load_local(&ptr, &ty), ty)),
                    }
                } else {
                    Err(format!("未定義の変数です: {name}"))
                }
            }
            Expr::Field { object, field } => {
                let (obj, obj_ty) = self.emit_expr(object)?;
                if let ValType::Struct(struct_name) = obj_ty {
                    return self.emit_struct_field_load(&struct_name, &obj, field);
                }
                if !matches!(object.as_ref(), Expr::This) {
                    return Err("フィールドアクセスは struct 変数または this を想定しています".to_string());
                }
                let (ptr, _) = self.emit_field_ptr(object, field)?;
                Ok((ptr, ValType::Double))
            }
            Expr::StructLit { type_name, fields } => self.emit_struct_lit(type_name, fields),
            Expr::AnonStructLit { fields } => {
                Err("匿名 struct は単独ではコード生成できません".to_string())
            }
            Expr::New {
                type_name,
                type_args,
                entries,
                struct_fields,
                span: _,
            } => {
                if type_name == "Map" {
                    self.emit_new_map(type_name, type_args, entries)
                } else {
                    self.emit_struct_lit(type_name, struct_fields)
                }
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                span: _,
            } => {
                if let Expr::Variable { name, .. } = receiver.as_ref() {
                    if name == "console" && method == "log" {
                        return self.emit_console_log(args);
                    }
                    if name == "console" {
                        return Err(format!(
                            "console.{method} は未対応です。組み込みは console.log(...) のみです（import 不要）"
                        ));
                    }
                    if name == "Http" && method == "serve" {
                        return self.emit_http_serve(args);
                    }
                    if name == "Http" {
                        return Err(format!(
                            "Http.{method} は未対応です。組み込みは Http.serve(port, this.フィールド) のみです（import 不要）"
                        ));
                    }
                    if name == "Kv" {
                        return match method.as_str() {
                            "set" => self.emit_kv_set(args),
                            "get" => self.emit_kv_get(args),
                            "del" => self.emit_kv_del(args),
                            _ => Err(format!(
                                "Kv.{method} は未対応です。組み込みは Kv.set / Kv.get / Kv.del のみです（import 不要）"
                            )),
                        };
                    }
                    if let Some((recv_ptr, ValType::MapInstance { .. })) =
                        self.local_allocas.get(name).cloned()
                    {
                        return self.emit_user_map_method(recv_ptr, method, args);
                    }
                    return Err(format!("未定義の変数です: {name}"));
                }
                let (recv_ptr, recv_class) = match receiver.as_ref() {
                    Expr::This => {
                        let class_name = self
                            .method_ctx
                            .as_ref()
                            .ok_or_else(|| {
                                "メソッド呼び出しはクラスメソッド内のみです".to_string()
                            })?
                            .class_name
                            .clone();
                        ("%this".to_string(), class_name)
                    }
                    Expr::Field { object, field } => self.emit_field_ptr(object, field)?,
                    _ => return Err(
                        "メソッド呼び出しのレシーバが不正です（this または this.フィールド.method() を想定）"
                            .to_string(),
                    ),
                };
                let di = self
                    .di
                    .ok_or_else(|| "内部エラー: DI がありません".to_string())?;
                let recv_class_decl = di
                    .classes
                    .get(&recv_class)
                    .ok_or_else(|| format!("クラスが見つかりません: {recv_class}"))?;
                let m = recv_class_decl
                    .methods
                    .iter()
                    .find(|m| m.name == *method)
                    .ok_or_else(|| format!("class {recv_class} にメソッド {method} がありません"))?;
                let param_tys = method_param_types(di, m).map_err(|d| d.to_string())?;
                let ret_ty =
                    method_return_type(di, &recv_class, method).map_err(|d| d.to_string())?;
                let mut arg_vals = vec![format!("ptr {recv_ptr}")];
                for (arg, p) in args.iter().zip(&m.params) {
                    let expected = param_tys
                        .get(&p.name)
                        .ok_or_else(|| format!("内部エラー: 仮引数型がありません: {}", p.name))?;
                    let (v, got) = self.emit_expr(arg)?;
                    if got != *expected {
                        return Err(format!(
                            "引数 `{}` の型が合いません（codegen）",
                            p.name
                        ));
                    }
                    match expected {
                        ValType::Double => arg_vals.push(format!("double {v}")),
                        ValType::Struct(_) => arg_vals.push(format!("ptr {v}")),
                        ValType::String | ValType::Native | ValType::MapInstance { .. } => {
                            arg_vals.push(format!("ptr {v}"))
                        }
                    }
                }
                let tmp = self.fresh_tmp();
                let ret_llvm = llvm_val_type(&ret_ty);
                self.emit_line(format!(
                    "  {tmp} = call {ret_llvm} @{}({})",
                    method_symbol(&recv_class, method),
                    arg_vals.join(", ")
                ));
                Ok((tmp, ret_ty))
            }
            Expr::Binary { op, left, right } => self.emit_binary(op, left, right),
            Expr::Ternary {
                cond,
                then_expr,
                else_expr,
            } => self.emit_ternary(cond, then_expr, else_expr),
            Expr::Call { callee, args } => self.emit_extern_call(callee, args),
            Expr::Assign { name, value } => self.emit_assign(name, value),
        }
    }

    fn emit_ternary(
        &mut self,
        cond: &Expr,
        then_expr: &Expr,
        else_expr: &Expr,
    ) -> Result<(String, ValType), String> {
        let (cond_val, _) = self.emit_expr(cond)?;
        let cmp = self.fresh_tmp();
        self.emit_line(format!(
            "  {cmp} = fcmp one double {cond_val}, {}",
            format_float(0.0)
        ));
        let then_label = self.fresh_label("then");
        let else_label = self.fresh_label("else");
        let merge_label = self.fresh_label("ifcont");
        self.emit_line(format!(
            "  br i1 {cmp}, label %{then_label}, label %{else_label}"
        ));
        self.start_block(then_label.clone());
        let (then_val, val_ty) = self.emit_expr(then_expr)?;
        self.emit_line(format!("  br label %{merge_label}"));
        self.start_block(else_label.clone());
        let (else_val, else_ty) = self.emit_expr(else_expr)?;
        if val_ty != else_ty {
            return Err("三項演算子の両分支の型が一致しません".to_string());
        }
        self.emit_line(format!("  br label %{merge_label}"));
        self.start_block(merge_label.clone());
        let phi = self.fresh_tmp();
        match val_ty {
            ValType::Double => {
                self.emit_line(format!(
                    "  {phi} = phi double [ {then_val}, %{then_label} ], [ {else_val}, %{else_label} ]"
                ));
            }
            ValType::String | ValType::Native | ValType::MapInstance { .. } => {
                self.emit_line(format!(
                    "  {phi} = phi ptr [ {then_val}, %{then_label} ], [ {else_val}, %{else_label} ]"
                ));
            }
            ValType::Struct(_) => {
                return Err("三項演算子に struct は使えません（MVP）".to_string());
            }
        }
        Ok((phi, val_ty))
    }

    fn emit_binary(
        &mut self,
        op: &str,
        left: &Expr,
        right: &Expr,
    ) -> Result<(String, ValType), String> {
        let (lhs, lt) = self.emit_expr(left)?;
        let (rhs, rt) = self.emit_expr(right)?;
        if matches!(op, "==" | "!=") && lt == ValType::String && rt == ValType::String {
            let eq = self.fresh_tmp();
            self.emit_line(format!(
                "  {eq} = call double @naxus_string_eq(ptr {lhs}, ptr {rhs})"
            ));
            if op == "==" {
                return Ok((eq, ValType::Double));
            }
            let one = self.fresh_tmp();
            self.emit_line(format!("  {one} = fadd double 0.0, 1.0"));
            let tmp = self.fresh_tmp();
            self.emit_line(format!("  {tmp} = fsub double {one}, {eq}"));
            return Ok((tmp, ValType::Double));
        }
        if let Some(pred) = fcmp_predicate(op) {
            let cmp = self.fresh_tmp();
            self.emit_line(format!("  {cmp} = fcmp {pred} double {lhs}, {rhs}"));
            let tmp = self.fresh_tmp();
            self.emit_line(format!("  {tmp} = uitofp i1 {cmp} to double"));
            return Ok((tmp, ValType::Double));
        }
        let inst = match op {
            "+" => "fadd",
            "-" => "fsub",
            "*" => "fmul",
            "/" => "fdiv",
            _ => return Err("未対応の二項演算子です".to_string()),
        };
        let tmp = self.fresh_tmp();
        self.emit_line(format!("  {tmp} = {inst} double {lhs}, {rhs}"));
        Ok((tmp, ValType::Double))
    }

    fn emit_assign(&mut self, name: &str, value: &Expr) -> Result<(String, ValType), String> {
        if name == "this" {
            return Err("this への代入はできません".to_string());
        }
        if self.param_names.contains_key(name) && !self.local_allocas.contains_key(name) {
            return Err("引数への代入はできません".to_string());
        }
        let (ptr, ty) = self
            .local_allocas
            .get(name)
            .cloned()
            .ok_or_else(|| {
                format!("代入先の変数がありません（先に let {name} = … で宣言してください）")
            })?;
        let (v, vt) = self.emit_expr(value)?;
        if vt != ty {
            return Err(format!("変数 {name} への代入の型が一致しません"));
        }
        self.store_val(&ptr, ty, &v)?;
        Ok((v, vt))
    }

    fn emit_new_map(
        &mut self,
        type_name: &str,
        type_args: &[String],
        entries: &[(Expr, Expr)],
    ) -> Result<(String, ValType), String> {
        if type_args.len() != 2 {
            return Err("new Map は型引数 2 個が必要です".to_string());
        }
        let key_type = type_args[0].clone();
        let value_type = type_args[1].clone();
        let ptr = self.fresh_tmp();
        self.entry_allocas
            .push(format!("  {ptr} = alloca %Map, align 8"));
        for (key, value) in entries {
            let (k, _) = self.emit_expr(key)?;
            if value_type == "string" {
                let (v, _) = self.emit_expr(value)?;
                self.emit_line(format!(
                    "  call double @naxus_map_set_string(ptr {ptr}, ptr {k}, ptr {v})"
                ));
            } else {
                let vptr = self.emit_map_value_struct(&value_type, value)?;
                self.emit_line(format!(
                    "  call double @naxus_map_set_point(ptr {ptr}, ptr {k}, ptr {vptr})"
                ));
            }
        }
        Ok((
            ptr,
            ValType::MapInstance {
                key_type,
                value_type,
            },
        ))
    }

    fn emit_map_value_struct(
        &mut self,
        struct_name: &str,
        expr: &Expr,
    ) -> Result<String, String> {
        match expr {
            Expr::New {
                type_name,
                struct_fields,
                entries,
                type_args,
                ..
            } if entries.is_empty() && type_args.is_empty() => {
                let (p, _) = self.emit_struct_lit(type_name, struct_fields)?;
                Ok(p)
            }
            Expr::AnonStructLit { fields } => {
                let (p, _) = self.emit_struct_lit(struct_name, fields)?;
                Ok(p)
            }
            other => {
                let (p, ty) = self.emit_expr(other)?;
                if ty != ValType::Struct(struct_name.to_string()) {
                    return Err("Map 初期化の値の型が合いません".to_string());
                }
                Ok(p)
            }
        }
    }

    fn emit_user_map_method(
        &mut self,
        recv_ptr: String,
        method: &str,
        args: &[Expr],
    ) -> Result<(String, ValType), String> {
        let di = self
            .di
            .as_ref()
            .ok_or_else(|| "内部エラー: DI がありません".to_string())?;
        let map_class = di
            .classes
            .get("Map")
            .ok_or_else(|| "組み込み Map がありません".to_string())?;
        let m = map_class
            .methods
            .iter()
            .find(|m| m.name == method)
            .ok_or_else(|| format!("Map にメソッド {method} がありません"))?;
        let param_tys = method_param_types(di, m).map_err(|d| d.to_string())?;
        let ret_ty = method_return_type(di, "Map", method).map_err(|d| d.to_string())?;
        let mut arg_vals = vec![format!("ptr {recv_ptr}")];
        for (arg, p) in args.iter().zip(&m.params) {
            let expected = param_tys
                .get(&p.name)
                .ok_or_else(|| format!("内部エラー: 仮引数型がありません: {}", p.name))?;
            let (v, got) = self.emit_expr(arg)?;
            if got != *expected {
                return Err(format!(
                    "引数 `{}` の型が合いません（codegen）",
                    p.name
                ));
            }
            match expected {
                ValType::Double => arg_vals.push(format!("double {v}")),
                ValType::Struct(_) => arg_vals.push(format!("ptr {v}")),
                ValType::String | ValType::Native => arg_vals.push(format!("ptr {v}")),
                ValType::MapInstance { .. } => {
                    return Err("Map メソッド引数に Map は渡せません".to_string())
                }
            }
        }
        let tmp = self.fresh_tmp();
        let ret_llvm = llvm_val_type(&ret_ty);
        self.emit_line(format!(
            "  {tmp} = call {ret_llvm} @{}({})",
            method_symbol("Map", method),
            arg_vals.join(", ")
        ));
        Ok((tmp, ret_ty))
    }

    fn emit_extern_call(
        &mut self,
        callee: &str,
        args: &[Expr],
    ) -> Result<(String, ValType), String> {
        let di = self
            .di
            .as_ref()
            .ok_or_else(|| "内部エラー: DI がありません".to_string())?;
        let func = di
            .extern_fns
            .get(callee)
            .ok_or_else(|| format!("未定義の extern 関数です: {callee}"))?;
        let param_tys = extern_param_types(di, func).map_err(|d| d.to_string())?;
        let ret_ty = extern_return_type(di, func).map_err(|d| d.to_string())?;
        let mut arg_vals = Vec::new();
        for (arg, p) in args.iter().zip(&func.params) {
            let expected = param_tys
                .get(&p.name)
                .ok_or_else(|| format!("内部エラー: 仮引数型がありません: {}", p.name))?;
            let (v, got) = self.emit_expr(arg)?;
            if got != *expected {
                return Err(format!(
                    "引数 `{}` の型が合いません（codegen）",
                    p.name
                ));
            }
            let llvm = llvm_val_type(expected);
            arg_vals.push(format!("{llvm} {v}"));
        }
        let tmp = self.fresh_tmp();
        let ret_llvm = llvm_val_type(&ret_ty);
        self.emit_line(format!(
            "  {tmp} = call {ret_llvm} @{callee}({})",
            arg_vals.join(", ")
        ));
        Ok((tmp, ret_ty))
    }
}

fn emit_builtin_map_method(
    di: &ResolvedDi,
    method: &naxus_syntax::ast::MethodDecl,
) -> Result<String, String> {
    let return_type = method_return_type(di, "Map", &method.name).map_err(|d| d.to_string())?;
    let param_types = method_param_types(di, method).map_err(|d| d.to_string())?;
    let ret_llvm = llvm_val_type(&return_type);
    let sym = method_symbol("Map", &method.name);
    let mut s = format!("define {ret_llvm} @{sym}(ptr %this");
    for p in &method.params {
        let ty = param_types
            .get(&p.name)
            .ok_or_else(|| format!("内部エラー: 仮引数型がありません: {}", p.name))?;
        let llvm = llvm_val_type(ty);
        s.push_str(&format!(", {llvm} %{}", p.name));
    }
    s.push_str(") {\nentry:\n");
    match method.name.as_str() {
        "setString" => {
            s.push_str("  call double @naxus_map_set_string(ptr %this, ptr %key, ptr %v)\n");
            s.push_str("  ret double 0.0\n");
        }
        "getString" => {
            s.push_str("  %raw = call ptr @naxus_map_get_string(ptr %this, ptr %key)\n");
            s.push_str("  %dup = call ptr @naxus_string_dup(ptr %raw)\n  ret ptr %dup\n");
        }
        "setPoint" => {
            s.push_str("  call double @naxus_map_set_point(ptr %this, ptr %key, ptr %p)\n");
            s.push_str("  ret double 0.0\n");
        }
        "getPointInto" => {
            s.push_str(
                "  call double @naxus_map_get_point_into(ptr %this, ptr %key, ptr %dest)\n",
            );
            s.push_str("  ret double 0.0\n");
        }
        other => {
            return Err(format!("組み込み Map.{other} は未実装です"));
        }
    }
    s.push_str("}\n");
    Ok(s)
}

fn llvm_val_type(ty: &ValType) -> &'static str {
    match ty {
        ValType::Double => "double",
        ValType::String | ValType::Native | ValType::MapInstance { .. } => "ptr",
        ValType::Struct(_) => "ptr",
    }
}

fn intern_string_literal(pool: &mut Vec<String>, s: &str) -> usize {
    if let Some(i) = pool.iter().position(|x| x == s) {
        return i;
    }
    pool.push(s.to_string());
    pool.len() - 1
}

fn emit_string_literals(out: &mut String, literals: &[String]) {
    for (i, lit) in literals.iter().enumerate() {
        let escaped = llvm_escape_c_string(lit);
        let n = lit.len();
        let buf = n + 1;
        out.push_str(&format!(
            "@.naxus.str.{i}.data = private unnamed_addr constant [{buf} x i8] c\"{escaped}\\00\", align 1\n"
        ));
        out.push_str(&format!(
            "@naxus.str.{i} = private constant %Naxus.String {{ ptr getelementptr inbounds ([{buf} x i8], ptr @.naxus.str.{i}.data, i32 0, i32 0), i64 {n} }}\n",
        ));
    }
    if !literals.is_empty() {
        out.push('\n');
    }
}

fn llvm_escape_c_string(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'\\' => out.push_str("\\5C"),
            b'"' => out.push_str("\\22"),
            b'\n' => out.push_str("\\0A"),
            b'\r' => out.push_str("\\0D"),
            b'\t' => out.push_str("\\09"),
            32..=126 => out.push(b as char),
            _ => out.push_str(&format!("\\{:02X}", b)),
        }
    }
    out
}

fn type_name_mangled(class: &str) -> String {
    type_name(class)
}

fn fcmp_predicate(op: &str) -> Option<&'static str> {
    match op {
        "<" => Some("olt"),
        ">" => Some("ogt"),
        "<=" => Some("ole"),
        ">=" => Some("oge"),
        "==" => Some("oeq"),
        "!=" => Some("one"),
        _ => None,
    }
}

fn format_float(n: f64) -> String {
    if !n.is_finite() {
        return "0.000000e+00".to_string();
    }
    let s = format!("{:.6e}", n);
    let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
    let exp = exp.trim_start_matches('+');
    format!("{mant}e+{exp}")
}