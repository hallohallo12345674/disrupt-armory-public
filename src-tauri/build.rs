use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "build_depload_generator.rs"]
mod build_depload_generator;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    generate_template_library();
    generate_entity_template_source();
    build_depload_generator::generate_weapon_depload_reference(&manifest_dir);
    generate_entity_depload_source(&manifest_dir);
    tauri_build::build()
}

struct CatalogEntry {
    group: String,
    file_name: String,
    content_include: String,
}

fn generate_template_library() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let library_dir = manifest_dir.join("template_library");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let output_path = out_dir.join("template_library.rs");

    println!("cargo:rerun-if-changed={}", library_dir.display());

    let mut entries = Vec::new();
    if library_dir.exists() {
        for group_entry in fs::read_dir(&library_dir).expect("read template_library") {
            let group_entry = group_entry.expect("read template group");
            let group_path = group_entry.path();
            if !group_path.is_dir() {
                continue;
            }

            let group_name = group_path
                .file_name()
                .and_then(|name| name.to_str())
                .expect("template group name")
                .to_string();

            if group_name == "entity_depload" {
                continue;
            }

            for file_entry in fs::read_dir(&group_path).expect("read template group files") {
                let file_entry = file_entry.expect("read template file");
                let file_path = file_entry.path();
                if !is_xml_file(&file_path) {
                    continue;
                }

                let file_name = file_path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .expect("template file name")
                    .to_string();
                entries.push(CatalogEntry {
                    group: group_name.clone(),
                    file_name,
                    content_include: format!(
                        "/template_library/{}/{}",
                        group_name,
                        file_path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .expect("file name")
                    ),
                });
            }
        }
    }

    let items_dir = manifest_dir.parent().map(|parent| parent.join("items"));
    if let Some(items_dir) = items_dir.filter(|path| path.is_dir()) {
        println!("cargo:rerun-if-changed={}", items_dir.display());

        let repo_root = manifest_dir.parent().expect("repo root");
        let mut item_file_names: HashSet<String> = entries
            .iter()
            .filter(|entry| entry.group == "item")
            .map(|entry| entry.file_name.clone())
            .collect();

        collect_weapon_items_from_dir(repo_root, &items_dir, &mut entries, &mut item_file_names);
    }

    entries.sort_by(|left, right| {
        left.group
            .cmp(&right.group)
            .then_with(|| left.file_name.cmp(&right.file_name))
    });

    let mut generated = String::from("const TEMPLATE_LIBRARY: &[TemplateSpec] = &[\n");
    for entry in entries {
        generated.push_str("    TemplateSpec {\n");
        generated.push_str(&format!("        group: \"{}\",\n", escape(&entry.group)));
        generated.push_str(&format!(
            "        file_name: \"{}\",\n",
            escape(&entry.file_name)
        ));
        generated.push_str(&format!(
            "        content: include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"{}\")),\n",
            escape(&entry.content_include)
        ));
        generated.push_str("    },\n");
    }
    generated.push_str("];\n");

    fs::write(output_path, generated).expect("write generated template library");
}

fn collect_weapon_items_from_dir(
    repo_root: &Path,
    current_dir: &Path,
    entries: &mut Vec<CatalogEntry>,
    item_file_names: &mut HashSet<String>,
) {
    let read_dir = match fs::read_dir(current_dir) {
        Ok(dir) => dir,
        Err(_) => return,
    };

    for file_entry in read_dir.flatten() {
        let file_path = file_entry.path();
        if file_path.is_dir() {
            collect_weapon_items_from_dir(repo_root, &file_path, entries, item_file_names);
            continue;
        }
        if !is_xml_file(&file_path) {
            continue;
        }

        let file_name = file_path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("item template file name")
            .to_string();

        if item_file_names.contains(&file_name) {
            continue;
        }
        if !is_weapon_item_template(&file_path, &file_name) {
            continue;
        }

        let relative_from_repo = file_path
            .strip_prefix(repo_root)
            .expect("item path relative to repo root")
            .to_string_lossy()
            .replace('\\', "/");

        item_file_names.insert(file_name.clone());
        entries.push(CatalogEntry {
            group: "item".to_string(),
            file_name,
            content_include: format!("/../{}", relative_from_repo),
        });
    }
}

fn is_weapon_item_template(path: &Path, file_name: &str) -> bool {
    if file_name.starts_with("Weapon.") {
        return true;
    }

    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(_) => return false,
    };

    extract_text_hid_name(&content).is_some_and(|value| value.starts_with("Weapon."))
}

fn extract_text_hid_name(content: &str) -> Option<String> {
    let marker = "name=\"text_hidName\"";
    let start = content.find(marker)?;
    let after_marker = &content[start + marker.len()..];
    let close_angle = after_marker.find('>')?;
    let value_start = close_angle + 1;
    let value_end = after_marker[value_start..].find('<')? + value_start;
    let value = after_marker[value_start..value_end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn is_xml_file(path: &Path) -> bool {
    path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("xml")
}

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn generate_entity_template_source() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let output_path = out_dir.join("entity_template_source.rs");

    let source_path = manifest_dir
        .join("template_library")
        .join("entity_reference")
        .join("Weapons.xml");

    println!("cargo:rerun-if-changed={}", source_path.display());

    if !source_path.is_file() {
        panic!(
            "entity template source not found: {}",
            source_path.display()
        );
    }

    let relative_include = source_path
        .strip_prefix(&manifest_dir)
        .expect("entity template source relative to manifest dir")
        .to_string_lossy()
        .replace('\\', "/");

    let generated = format!(
        "pub const ENTITY_TEMPLATE_SOURCE_XML: &str = include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/{}\"));\n",
        relative_include
    );

    fs::write(output_path, generated).expect("write generated entity template source");
}

fn generate_entity_depload_source(manifest_dir: &Path) {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let output_path = out_dir.join("entity_depload_source.rs");
    let source_path = build_depload_generator::weapon_depload_reference_path(manifest_dir);

    // Kein rerun-if-changed auf source_path: der Generator schreibt diese Datei selbst;
    // Inputs (Weapons.xml, Voll-Depload, build_depload_generator.rs) triggern Rebuilds.

    if !source_path.is_file() {
        panic!(
            "weapon depload reference not found: {}",
            source_path.display()
        );
    }

    let relative_include = source_path
        .strip_prefix(manifest_dir)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .expect("weapon depload reference relative to manifest dir");

    let generated = format!(
        "pub const ENTITY_DEPLOAD_SOURCE_XML: &str = include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/{}\"));\n",
        relative_include
    );

    fs::write(output_path, generated).expect("write generated entity depload source");
}
