//! コンパイル時 DI 解決（`App` エントリ・ctor の推移閉包）。

use std::collections::{HashMap, HashSet};

use crate::ast::{ClassDecl, Program, TopLevel};
use crate::naming::class_to_kebab_stem;

const ENTRY_CLASS: &str = "App";
const ENTRY_METHOD: &str = "run";

#[derive(Debug, Clone)]
pub struct ResolvedDi {
    pub classes: HashMap<String, ClassDecl>,
    pub providers: Vec<String>,
    pub entry_class: String,
    pub entry_method: String,
}

pub fn resolve(program: &Program) -> Result<ResolvedDi, String> {
    let mut classes = HashMap::new();

    for item in &program.items {
        let TopLevel::Class(c) = item else {
            continue;
        };
        if classes.contains_key(&c.name) {
            return Err(format!("クラス名が重複しています: {}", c.name));
        }
        classes.insert(c.name.clone(), c.clone());
    }

    let app = classes
        .get(ENTRY_CLASS)
        .ok_or_else(|| format!("{ENTRY_CLASS} クラスが必要です"))?;
    if !method_exists(app, ENTRY_METHOD) {
        return Err(format!("class {ENTRY_CLASS} に run() が必要です"));
    }

    let providers = closure_from_entry(ENTRY_CLASS, &classes)?;
    topo_sort_providers(&providers, &classes)?;

    Ok(ResolvedDi {
        classes,
        providers,
        entry_class: ENTRY_CLASS.to_string(),
        entry_method: ENTRY_METHOD.to_string(),
    })
}

/// `App` から ctor で辿れるクラス名（`App` 含む）。
fn closure_from_entry(
    entry: &str,
    classes: &HashMap<String, ClassDecl>,
) -> Result<Vec<String>, String> {
    let mut stack = Vec::new();
    let mut done = HashSet::new();
    let mut order = Vec::new();

    visit(entry, classes, &mut stack, &mut done, &mut order)?;
    Ok(order)
}

fn visit(
    name: &str,
    classes: &HashMap<String, ClassDecl>,
    stack: &mut Vec<String>,
    done: &mut HashSet<String>,
    order: &mut Vec<String>,
) -> Result<(), String> {
    if done.contains(name) {
        return Ok(());
    }
    if let Some(pos) = stack.iter().position(|s| s == name) {
        let mut cycle: Vec<String> = stack[pos..].to_vec();
        cycle.push(name.to_string());
        return Err(format!(
            "DI グラフに循環があります: {}",
            cycle.join(" → ")
        ));
    }
    stack.push(name.to_string());
    let class = classes.get(name).ok_or_else(|| format!("クラスが見つかりません: {name}"))?;
    for dep in &class.ctor_params {
        if !classes.contains_key(&dep.type_name) {
            let stem = class_to_kebab_stem(&dep.type_name);
            return Err(format!(
                "class {name}: コンストラクタの型 {ty} が見つかりません（`import {{ {ty} }} from './{stem}.nx';` を確認してください）",
                ty = dep.type_name
            ));
        }
        visit(&dep.type_name, classes, stack, done, order)?;
    }
    stack.pop();
    done.insert(name.to_string());
    order.push(name.to_string());
    Ok(())
}

pub fn provider_order(
    providers: &[String],
    classes: &HashMap<String, ClassDecl>,
) -> Result<Vec<String>, String> {
    let set: HashSet<_> = providers.iter().cloned().collect();
    let mut stack = Vec::new();
    let mut done = HashSet::new();
    let mut order = Vec::new();

    fn visit_prov(
        name: &str,
        classes: &HashMap<String, ClassDecl>,
        set: &HashSet<String>,
        stack: &mut Vec<String>,
        done: &mut HashSet<String>,
        order: &mut Vec<String>,
    ) -> Result<(), String> {
        if done.contains(name) {
            return Ok(());
        }
        if let Some(pos) = stack.iter().position(|s| s == name) {
            let mut cycle: Vec<String> = stack[pos..].to_vec();
            cycle.push(name.to_string());
            return Err(format!(
                "DI グラフに循環があります: {}",
                cycle.join(" → ")
            ));
        }
        stack.push(name.to_string());
        let class = classes.get(name).ok_or_else(|| format!("クラスが見つかりません: {name}"))?;
        for dep in &class.ctor_params {
            if set.contains(&dep.type_name) {
                visit_prov(&dep.type_name, classes, set, stack, done, order)?;
            }
        }
        stack.pop();
        done.insert(name.to_string());
        order.push(name.to_string());
        Ok(())
    }

    for p in providers {
        visit_prov(p, classes, &set, &mut stack, &mut done, &mut order)?;
    }
    Ok(order)
}

fn topo_sort_providers(
    providers: &[String],
    classes: &HashMap<String, ClassDecl>,
) -> Result<(), String> {
    provider_order(providers, classes).map(|_| ())
}

fn method_exists(class: &ClassDecl, method: &str) -> bool {
    class.methods.iter().any(|m| m.name == method)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::load_program;
    use std::path::PathBuf;

    #[test]
    fn resolve_examples_layout() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/main.nx");
        let prog = load_program(&root).expect("load");
        let di = resolve(&prog).expect("di");
        assert_eq!(di.entry_class, "App");
        assert_eq!(di.providers, vec!["GreetingService", "App"]);
    }
}