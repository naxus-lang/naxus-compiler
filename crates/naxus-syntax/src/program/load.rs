//! `main.nx` エントリから import をたどって `Program` を組み立てる。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::ast::{ClassDecl, Program, TopLevel};
use crate::naming::{class_to_kebab_stem, kebab_stem_to_class};
use crate::parser::parse_source_file;
use crate::sem::types::is_primitive_type;

const ENTRY_CLASS: &str = "App";
const ENTRY_FILE: &str = "main.nx";

pub fn load_program(entry: &Path) -> Result<Program, String> {
    let entry = entry
        .canonicalize()
        .map_err(|_| format!("入力を解決できません: {}", entry.display()))?;
    if entry.file_name().and_then(|s| s.to_str()) != Some(ENTRY_FILE) {
        return Err(format!(
            "エントリは {ENTRY_FILE} にしてください（指定: {}）",
            entry.display()
        ));
    }

    let mut classes: HashMap<String, ClassDecl> = HashMap::new();
    let mut class_files: HashMap<String, PathBuf> = HashMap::new();
    let mut visiting: HashSet<PathBuf> = HashSet::new();
    load_file(&entry, &mut classes, &mut class_files, &mut visiting)?;
    validate_ctor_dependencies(&classes, &class_files)?;

    let app = classes
        .get(ENTRY_CLASS)
        .ok_or_else(|| format!("{ENTRY_FILE} に class {ENTRY_CLASS} が必要です"))?;

    if !app.methods.iter().any(|m| m.name == "run") {
        return Err(format!("class {ENTRY_CLASS} に run() が必要です"));
    }

    let mut items: Vec<TopLevel> = classes.into_values().map(TopLevel::Class).collect();
    items.sort_by(|a, b| class_name(a).cmp(class_name(b)));

    Ok(Program { items })
}

fn class_name(item: &TopLevel) -> &str {
    match item {
        TopLevel::Class(c) => &c.name,
        TopLevel::Function(f) => &f.name,
    }
}

fn load_file(
    path: &Path,
    classes: &mut HashMap<String, ClassDecl>,
    class_files: &mut HashMap<String, PathBuf>,
    visiting: &mut HashSet<PathBuf>,
) -> Result<(), String> {
    let canonical = path
        .canonicalize()
        .map_err(|_| format!("ファイルを解決できません: {}", path.display()))?;

    if !visiting.insert(canonical.clone()) {
        return Err(format!(
            "{}: import に循環があります（同じ .nx を import 経路で二度たどっています）",
            path.display()
        ));
    }

    let source = std::fs::read_to_string(&canonical)
        .map_err(|_| format!("ファイルを読めません: {}", path.display()))?;
    let unit = parse_source_file(&source).map_err(|(line, msg)| {
        if line == 0 {
            format!("{}: {msg}", path.display())
        } else {
            format!("{}:{line}: {msg}", path.display())
        }
    })?;

    validate_class_name_for_file(&canonical, &unit.class.name)?;

    if classes.contains_key(&unit.class.name) {
        return Err(format!("クラス名が重複しています: {}", unit.class.name));
    }

    let class_name = unit.class.name.clone();
    classes.insert(class_name.clone(), unit.class);
    class_files.insert(class_name, canonical.clone());

    for import in unit.imports {
        let resolved = resolve_import_path(&canonical, &import.path)?;
        let expected = expected_class_from_path(&resolved)?;
        for name in &import.names {
            if name != &expected {
                return Err(format!(
                    "{}: import {{ {name} }} はファイル名に対応する {expected} と一致させてください（例: import {{ {expected} }} from './{}.nx';）",
                    path.display(),
                    class_to_kebab_stem(&expected)
                ));
            }
        }
        load_file(&resolved, classes, class_files, visiting)?;
    }

    visiting.remove(&canonical);
    Ok(())
}

fn validate_class_name_for_file(path: &Path, class_name: &str) -> Result<(), String> {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("不正なパスです")?;

    if file_name == ENTRY_FILE {
        if class_name != ENTRY_CLASS {
            return Err(format!(
                "{} のクラス名は {ENTRY_CLASS} にしてください（いま: {class_name}）",
                path.display()
            ));
        }
        return Ok(());
    }

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("不正なファイル名です")?;
    let expected = kebab_stem_to_class(stem);
    if class_name != expected {
        return Err(format!(
            "{}: クラス名は {expected} にしてください（いま: {class_name}）",
            path.display()
        ));
    }
    Ok(())
}

fn expected_class_from_path(path: &Path) -> Result<String, String> {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("import パスが不正です")?;
    if file_name == ENTRY_FILE {
        return Ok(ENTRY_CLASS.to_string());
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("import パスが不正です")?;
    Ok(kebab_stem_to_class(stem))
}

fn resolve_import_path(from_file: &Path, import_path: &str) -> Result<PathBuf, String> {
    let parent = from_file
        .parent()
        .ok_or_else(|| "import の基準ディレクトリがありません".to_string())?;
    let candidate = parent.join(import_path);
    candidate
        .canonicalize()
        .map_err(|_| {
            format!(
                "{}: import を解決できません: '{import_path}'（{} が見つかりません。`.nx` 拡張子と相対パスを確認してください）",
                from_file.display(),
                candidate.display()
            )
        })
}

fn validate_ctor_dependencies(
    classes: &HashMap<String, ClassDecl>,
    class_files: &HashMap<String, PathBuf>,
) -> Result<(), String> {
    for (owner, class) in classes {
        let from = class_files
            .get(owner)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| owner.clone());
        for param in &class.ctor_params {
            if is_primitive_type(&param.type_name) {
                return Err(format!(
                    "{from}: ctor の型 `{ty}` は MVP では未対応です（依存注入はクラス型のみ）",
                    ty = param.type_name
                ));
            }
            if classes.contains_key(&param.type_name) {
                continue;
            }
            let stem = class_to_kebab_stem(&param.type_name);
            return Err(format!(
                "{from}: コンストラクタの型 {ty} がプログラムにありません。`import {{ {ty} }} from './{stem}.nx';` を追加するか、import パスを確認してください",
                ty = param.type_name
            ));
        }
    }
    Ok(())
}