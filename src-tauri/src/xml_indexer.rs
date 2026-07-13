use std::collections::BTreeSet;
use std::path::Path;

use crate::entity_library;
use crate::models::{
    CurveKnot, CurveSummary, HashReference, ValidationMessage, ValidationSeverity,
    XmlDocumentIndex, XmlField, XmlFileKind,
};
use crate::spk_xml_index::{index_spk_xml, is_spk_xml_file};

pub fn is_entity_library_xml(source: &str) -> bool {
    let mut s = source
        .trim_start()
        .trim_start_matches('\u{FEFF}')
        .trim_start();
    if let Some(rest) = s.strip_prefix("<?xml") {
        s = rest
            .split_once("?>")
            .map(|(_, after)| after.trim_start())
            .unwrap_or(rest);
    }
    s.starts_with("<EntityLibrary")
}

pub fn classify_xml_file(path: &Path, text_hid_name: Option<&str>) -> XmlFileKind {
    let name = path
        .file_name()
        .and_then(|item| item.to_str())
        .unwrap_or_default();
    let text_name = text_hid_name.unwrap_or_default();

    if name.to_ascii_lowercase().ends_with(".spk.xml") {
        XmlFileKind::SpkXml
    } else if name.starts_with("Weapon.Pistols.") || text_name.starts_with("Weapon.Pistols.") {
        XmlFileKind::WeaponItem
    } else if name == "Pistol.xml" || text_name == "Pistol" {
        XmlFileKind::Pistol
    } else if name.starts_with("Pistol.") || text_name.starts_with("Pistol.") {
        XmlFileKind::WeaponParam
    } else if name.contains("Category") || text_name.contains("Category") {
        XmlFileKind::Category
    } else if name.contains("GunShop") || name.contains("Shop") || text_name.contains("GunShop") {
        XmlFileKind::GunShop
    } else {
        XmlFileKind::UnknownXml
    }
}

pub fn index_xml(path: &Path, source: &str) -> XmlDocumentIndex {
    index_xml_with_options(path, source, true)
}

pub fn index_xml_for_save(path: &Path, source: &str) -> XmlDocumentIndex {
    let display_path = path.to_string_lossy().replace('\\', "/");
    if is_entity_library_xml(source) {
        return index_entity_library_document(&display_path, source);
    }
    if is_spk_xml_file(path, source) {
        return index_spk_xml_for_save(&display_path, source);
    }
    if is_workspace_depload_file(path) {
        return index_workspace_depload_for_save(&display_path, source);
    }

    let validate_curves = matches!(
        classify_xml_file(path, None),
        XmlFileKind::WeaponParam | XmlFileKind::Pistol
    );
    index_xml_with_options(path, source, validate_curves)
}

fn index_xml_with_options(path: &Path, source: &str, validate_curves: bool) -> XmlDocumentIndex {
    let display_path = path.to_string_lossy().replace('\\', "/");
    if is_entity_library_xml(source) {
        return index_entity_library_document(&display_path, source);
    }
    if is_spk_xml_file(path, source) {
        return index_spk_xml_document(&display_path, source);
    }

    let mut stack: Vec<String> = Vec::new();
    let mut object_paths: Vec<String> = Vec::new();
    let mut fields: Vec<XmlField> = Vec::new();
    let mut validations: Vec<ValidationMessage> = Vec::new();
    let mut root_object: Option<String> = None;

    let mut cursor = 0usize;
    while let Some(open_rel) = source[cursor..].find('<') {
        let open = cursor + open_rel;
        let Some(close_rel) = source[open..].find('>') else {
            push_validation(
                &mut validations,
                &display_path,
                ValidationSeverity::Error,
                "unterminated XML tag",
            );
            break;
        };
        let close = open + close_rel;
        let tag = source[open + 1..close].trim();

        if tag.starts_with('?') || tag.starts_with('!') {
            cursor = close + 1;
            continue;
        }

        if tag.starts_with("/object") {
            if stack.pop().is_none() {
                push_validation(
                    &mut validations,
                    &display_path,
                    ValidationSeverity::Error,
                    "unexpected closing object tag",
                );
            }
            cursor = close + 1;
            continue;
        }

        if tag.starts_with("object") {
            let is_self_closing = tag.trim_end().ends_with('/');
            if let Some(name) = attr_value(tag, "name") {
                if root_object.is_none() {
                    root_object = Some(name.clone());
                }
                if is_self_closing {
                    let object_path = if stack.is_empty() {
                        name
                    } else {
                        format!("{}/{}", stack.join("/"), name)
                    };
                    object_paths.push(object_path);
                } else {
                    stack.push(name);
                    object_paths.push(stack.join("/"));
                }
            } else if !is_self_closing {
                push_validation(
                    &mut validations,
                    &display_path,
                    ValidationSeverity::Error,
                    "object without name",
                );
            }
            cursor = close + 1;
            continue;
        }

        if tag.starts_with("field") {
            let name = attr_value(tag, "name");
            let field_type = attr_value(tag, "type");
            let Some(end_rel) = source[close + 1..].find("</field>") else {
                push_validation(
                    &mut validations,
                    &display_path,
                    ValidationSeverity::Error,
                    "field without closing tag",
                );
                break;
            };
            let value_start = close + 1;
            let value_end = close + 1 + end_rel;
            if let (Some(name), Some(field_type)) = (name, field_type) {
                let object_path = stack.join("/");
                let value = source[value_start..value_end].to_string();
                fields.push(XmlField {
                    path: format!("{}/{}", object_path, name),
                    object_path,
                    name,
                    field_type,
                    value,
                    value_start,
                    value_end,
                });
            } else {
                push_validation(
                    &mut validations,
                    &display_path,
                    ValidationSeverity::Error,
                    "field without name or type",
                );
            }
            cursor = value_end + "</field>".len();
            continue;
        }

        cursor = close + 1;
    }

    if !stack.is_empty() {
        push_validation(
            &mut validations,
            &display_path,
            ValidationSeverity::Error,
            "unclosed object tag",
        );
    }

    if root_object.as_deref() != Some("libobj") {
        push_validation(
            &mut validations,
            &display_path,
            ValidationSeverity::Warning,
            "root object is not libobj",
        );
    }

    let curves = if validate_curves {
        summarize_curves(&object_paths, &fields, &display_path, &mut validations)
    } else {
        Vec::new()
    };
    let hashes = collect_hashes(&display_path, &fields);
    let text_hid_name = find_field_value(&fields, "text_hidName");
    let kind = classify_xml_file(path, text_hid_name.as_deref());

    if validations.is_empty() {
        push_validation(
            &mut validations,
            &display_path,
            ValidationSeverity::Ok,
            "XML index OK",
        );
    }

    XmlDocumentIndex {
        path: display_path,
        kind,
        root_object,
        fields,
        curves,
        hashes,
        validations,
        entity_library_index: None,
        spk_xml_index: None,
    }
}

fn index_spk_xml_document(display_path: &str, source: &str) -> XmlDocumentIndex {
    let spk_xml_index = index_spk_xml(source);
    let mut validations = Vec::new();

    if let Some(parse_error) = &spk_xml_index.parse_error {
        push_validation(
            &mut validations,
            display_path,
            ValidationSeverity::Error,
            parse_error,
        );
    } else if spk_xml_index.object_count == 0 {
        push_validation(
            &mut validations,
            display_path,
            ValidationSeverity::Warning,
            "SPK XML contains no objects",
        );
    }

    if validations.is_empty() {
        push_validation(
            &mut validations,
            display_path,
            ValidationSeverity::Ok,
            "SPK XML index OK",
        );
    }

    XmlDocumentIndex {
        path: display_path.to_string(),
        kind: XmlFileKind::SpkXml,
        root_object: None,
        fields: Vec::new(),
        curves: Vec::new(),
        hashes: Vec::new(),
        validations,
        entity_library_index: None,
        spk_xml_index: Some(spk_xml_index),
    }
}

fn index_spk_xml_for_save(display_path: &str, source: &str) -> XmlDocumentIndex {
    let mut index = index_spk_xml_document(display_path, source);
    index
        .validations
        .retain(|message| message.message != "SPK XML index OK");
    index.validations.extend(crate::spk_xml_index::validate_spk_xml_for_save(
        source,
        display_path,
    ));
    index
}

fn is_workspace_depload_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.eq_ignore_ascii_case("windy_city_depload.dat.converted.xml"))
        .unwrap_or(false)
}

fn index_workspace_depload_for_save(display_path: &str, source: &str) -> XmlDocumentIndex {
    let mut index = index_xml_with_options(Path::new(display_path), source, false);
    index.validations = crate::spk_depload::validate_spk_depload_for_save(source, display_path);
    index
}

fn index_entity_library_document(display_path: &str, source: &str) -> XmlDocumentIndex {
    let entity_library_index = entity_library::index_entity_library(source);
    let mut validations = entity_library::validate_entity_library(source, display_path);

    if validations.is_empty() {
        push_validation(
            &mut validations,
            display_path,
            ValidationSeverity::Ok,
            "XML index OK",
        );
    }

    XmlDocumentIndex {
        path: display_path.to_string(),
        kind: XmlFileKind::EntityLibrary,
        root_object: None,
        fields: Vec::new(),
        curves: Vec::new(),
        hashes: Vec::new(),
        validations,
        entity_library_index: Some(entity_library_index),
        spk_xml_index: None,
    }
}

pub fn find_field_value(fields: &[XmlField], name: &str) -> Option<String> {
    fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.value.trim().to_string())
}

fn summarize_curves(
    object_paths: &[String],
    fields: &[XmlField],
    file_path: &str,
    validations: &mut Vec<ValidationMessage>,
) -> Vec<CurveSummary> {
    let curve_paths: BTreeSet<String> = object_paths
        .iter()
        .filter(|path| {
            path.rsplit('/')
                .next()
                .is_some_and(|name| name.starts_with("curve"))
        })
        .cloned()
        .collect();

    let mut curves = Vec::new();
    for curve_path in curve_paths {
        let hid_num_knots = fields
            .iter()
            .find(|field| field.object_path == curve_path && field.name == "hidNumKnots")
            .and_then(|field| field.value.trim().parse::<usize>().ok());
        let actual_knots = object_paths
            .iter()
            .filter(|path| path.as_str() == format!("{curve_path}/Knots/Knot"))
            .count();

        if hid_num_knots != Some(actual_knots) {
            push_validation(
                validations,
                file_path,
                ValidationSeverity::Error,
                format!(
                    "{} hidNumKnots={:?} but found {} knots",
                    curve_path, hid_num_knots, actual_knots
                ),
            );
        }

        let name = curve_path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();
        let knots =
            summarize_curve_knots(&curve_path, actual_knots, fields, file_path, validations);
        curves.push(CurveSummary {
            path: curve_path,
            name,
            hid_num_knots,
            actual_knots,
            knots,
        });
    }

    curves
}

fn summarize_curve_knots(
    curve_path: &str,
    actual_knots: usize,
    fields: &[XmlField],
    file_path: &str,
    validations: &mut Vec<ValidationMessage>,
) -> Vec<CurveKnot> {
    let knot_path = format!("{curve_path}/Knots/Knot");
    let knot_fields: Vec<XmlField> = fields
        .iter()
        .filter(|field| field.object_path == knot_path)
        .cloned()
        .collect();
    let mut groups: Vec<Vec<XmlField>> = Vec::new();

    for field in knot_fields {
        if field.name == "Value" || groups.is_empty() {
            groups.push(Vec::new());
        }
        if let Some(group) = groups.last_mut() {
            group.push(field);
        }
    }

    if groups.len() != actual_knots {
        push_validation(
            validations,
            file_path,
            ValidationSeverity::Error,
            format!(
                "{curve_path} expected {actual_knots} Value fields but found {}",
                groups.len()
            ),
        );
    }

    groups
        .into_iter()
        .enumerate()
        .map(|(index, group)| {
            let value_field = group.iter().find(|field| field.name == "Value").cloned();
            let info_field = group.iter().find(|field| field.name == "Info").cloned();
            let type_field = group.iter().find(|field| field.name == "Type").cloned();
            let value_components = parse_vector_field(
                value_field.as_ref(),
                curve_path,
                index,
                "Value",
                file_path,
                validations,
            );
            let info_components = parse_vector_field(
                info_field.as_ref(),
                curve_path,
                index,
                "Info",
                file_path,
                validations,
            );
            let knot_type = type_field
                .as_ref()
                .and_then(|field| field.value.trim().parse::<i64>().ok());

            CurveKnot {
                index,
                object_path: knot_path.clone(),
                value_field,
                info_field,
                type_field,
                value_components,
                info_components,
                knot_type,
            }
        })
        .collect()
}

fn parse_vector_field(
    field: Option<&XmlField>,
    curve_path: &str,
    knot_index: usize,
    field_name: &str,
    file_path: &str,
    validations: &mut Vec<ValidationMessage>,
) -> Option<Vec<f64>> {
    let Some(field) = field else {
        push_validation(
            validations,
            file_path,
            ValidationSeverity::Error,
            format!("{curve_path} knot {knot_index} missing {field_name} field"),
        );
        return None;
    };

    let parts: Vec<&str> = field.value.split(',').collect();
    let components: Option<Vec<f64>> = parts
        .iter()
        .map(|part| part.trim().parse::<f64>().ok())
        .collect();

    let Some(components) = components else {
        push_validation(
            validations,
            file_path,
            ValidationSeverity::Error,
            format!(
                "{curve_path} knot {knot_index} {field_name} must be a finite 4-component vector"
            ),
        );
        return None;
    };

    if parts.len() != 4 || components.iter().any(|component| !component.is_finite()) {
        push_validation(
            validations,
            file_path,
            ValidationSeverity::Error,
            format!(
                "{curve_path} knot {knot_index} {field_name} must be a finite 4-component vector"
            ),
        );
        return None;
    }

    Some(components)
}

fn collect_hashes(file_path: &str, fields: &[XmlField]) -> Vec<HashReference> {
    fields
        .iter()
        .filter_map(|field| {
            let value = field.value.trim();
            let is_hash = field.field_type == "BinHex"
                || value.len() == 8 && value.chars().all(|ch| ch.is_ascii_hexdigit());
            is_hash.then(|| HashReference {
                file_path: file_path.to_string(),
                field_path: field.path.clone(),
                field_name: field.name.clone(),
                value: value.to_string(),
            })
        })
        .collect()
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(tag[start..start + end].to_string())
}

fn push_validation(
    validations: &mut Vec<ValidationMessage>,
    file_path: &str,
    severity: ValidationSeverity,
    message: impl Into<String>,
) {
    validations.push(ValidationMessage {
        file_path: file_path.to_string(),
        severity,
        message: message.into(),
    });
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{classify_xml_file, index_xml, index_xml_for_save, is_entity_library_xml};
    use crate::models::{ValidationSeverity, XmlFileKind};

    const MINIMAL_ENTITY_LIBRARY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
</EntityLibrary>"#;

    const ENTITY_LIBRARY_WITH_REFERENCE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
        </Entity>
    </EntityReference>
</EntityLibrary>"#;

    #[test]
    fn classifies_minimal_entity_library() {
        assert!(is_entity_library_xml(MINIMAL_ENTITY_LIBRARY));
        let index = index_xml(Path::new("libraries/Weapons.xml"), MINIMAL_ENTITY_LIBRARY);
        assert_eq!(index.kind, XmlFileKind::EntityLibrary);
    }

    #[test]
    fn classifies_entity_library_with_entity_reference() {
        assert!(is_entity_library_xml(ENTITY_LIBRARY_WITH_REFERENCE));
        let index = index_xml(
            Path::new("libraries/Weapons.xml"),
            ENTITY_LIBRARY_WITH_REFERENCE,
        );
        assert_eq!(index.kind, XmlFileKind::EntityLibrary);
    }

    #[test]
    fn entity_library_index_skips_libobj_warning_and_reports_ok_when_valid() {
        let index = index_xml(
            Path::new("libraries/Weapons.xml"),
            ENTITY_LIBRARY_WITH_REFERENCE,
        );
        assert!(!index
            .validations
            .iter()
            .any(|message| message.message.contains("root object is not libobj")));
        assert!(index.validations.iter().any(|message| {
            matches!(message.severity, ValidationSeverity::Ok) && message.message == "XML index OK"
        }));
    }

    #[test]
    fn entity_library_index_includes_duplicate_uid_validation_error() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.Other" disEntityId="FF 00"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        let index = index_xml(Path::new("libraries/Weapons.xml"), source);
        assert!(index.validations.iter().any(|message| {
            matches!(message.severity, ValidationSeverity::Error)
                && message
                    .message
                    .contains("Duplicate EntityReference UID: 9F BD 06 81")
        }));
    }

    #[test]
    fn classifies_libraries_weapons_xml_path() {
        let path = Path::new("..")
            .join("docs")
            .join("New Feature II")
            .join("Reference Files")
            .join("Packing Structure (Example)")
            .join("libraries")
            .join("Weapons.xml");
        let source = fs::read_to_string(&path).expect("packing example Weapons.xml fixture");
        let index = index_xml(&path, &source);
        assert_eq!(index.kind, XmlFileKind::EntityLibrary);
    }

    #[test]
    fn classifies_full_original_weapons_xml() {
        let path = Path::new("..")
            .join("docs")
            .join("New Feature II")
            .join("Reference Files")
            .join("Full Original Weapon.xml (Reference)")
            .join("Weapons.xml");
        let source = fs::read_to_string(&path).expect("full original Weapons.xml fixture");
        let index = index_xml(&path, &source);
        assert_eq!(index.kind, XmlFileKind::EntityLibrary);
    }

    #[test]
    fn weapon_item_classification_unchanged() {
        let source = r#"<object name="libobj">
  <field name="text_hidName" type="String">Weapon.Pistols.Test</field>
</object>"#;
        let index = index_xml(Path::new("weapon/Weapon.Pistols.Test.xml"), source);
        assert_eq!(index.kind, XmlFileKind::WeaponItem);
        assert!(!is_entity_library_xml(source));
    }

    #[test]
    fn classifies_spk_xml_by_filename_and_root() {
        let path = Path::new("0004ea64.spk.xml");
        assert_eq!(classify_xml_file(path, None), XmlFileKind::SpkXml);
        let source = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/SPK-XML_Tool/references/0004ea64.spk.xml"),
        )
        .expect("reference SPK XML");
        let index = index_xml(path, &source);
        assert_eq!(index.kind, XmlFileKind::SpkXml);
        let spk_index = index
            .spk_xml_index
            .as_ref()
            .expect("spk_xml_index should be populated");
        assert!(spk_index.object_count > 0);
        assert_eq!(spk_index.objects.len(), spk_index.object_count);
    }

    #[test]
    fn category_and_gunshop_classification_unchanged() {
        let category_source = r#"<object name="libobj">
  <field name="text_hidName" type="String">Weapon Category.Test</field>
</object>"#;
        let gunshop_source = r#"<object name="libobj">
  <field name="text_hidName" type="String">GunShop.Test</field>
</object>"#;

        assert_eq!(
            index_xml(
                Path::new("iteminventorylists/Weapon Category.Test.xml"),
                category_source,
            )
            .kind,
            XmlFileKind::Category
        );
        assert_eq!(
            index_xml(Path::new("shopsettings/GunShop.Test.xml"), gunshop_source).kind,
            XmlFileKind::GunShop
        );
    }

    #[test]
    fn is_entity_library_xml_handles_utf8_bom() {
        let source =
            "\u{FEFF}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EntityLibrary>\n</EntityLibrary>";
        assert!(is_entity_library_xml(source));
    }

    #[test]
    fn classifies_pistol_param_files() {
        assert_eq!(
            classify_xml_file(Path::new("weapon/Pistol.SW500.xml"), Some("Pistol.SW500")),
            XmlFileKind::WeaponParam
        );
    }

    #[test]
    fn indexes_curve_spans_from_real_pistol_xml() {
        let path = Path::new("..").join("weapon").join("Pistol.SW500.xml");
        let source = fs::read_to_string(&path).expect("real pistol xml fixture");
        let index = index_xml(&path, &source);
        assert!(index
            .fields
            .iter()
            .any(|field| field.name == "text_hidName"));
        assert!(index
            .curves
            .iter()
            .any(|curve| curve.name == "curveBulletDamageDistance"));
        assert!(index.hashes.iter().any(|hash| hash.field_name == "hidName"));
        assert!(index
            .validations
            .iter()
            .all(|message| !matches!(message.severity, crate::models::ValidationSeverity::Error)));
    }

    #[test]
    fn indexes_curve_knots_with_value_spans_from_real_pistol_xml() {
        let path = Path::new("..").join("weapon").join("Pistol.SW500.xml");
        let source = fs::read_to_string(&path).expect("real pistol xml fixture");
        let index = index_xml(&path, &source);
        let curve = index
            .curves
            .iter()
            .find(|curve| curve.name == "curveBulletDamageDistance")
            .expect("curveBulletDamageDistance");
        let first_knot = curve.knots.first().expect("first knot");

        assert_eq!(curve.actual_knots, curve.knots.len());
        assert_eq!(first_knot.value_components.as_ref().map(Vec::len), Some(4));
        assert!(first_knot
            .value_field
            .as_ref()
            .is_some_and(|field| field.value_start < field.value_end));
    }

    #[test]
    fn validates_invalid_curve_vectors() {
        let source = r#"<object name="libobj">
  <object name="curveBad">
    <field name="hidNumKnots" type="Enum">1</field>
    <object name="Knots">
      <object name="Knot">
        <field name="Value" type="Vector">1,2,broken,4</field>
        <field name="Info" type="Vector">1,2,3</field>
        <field name="Type" type="Enum">0</field>
      </object>
    </object>
  </object>
</object>"#;
        let index = index_xml(Path::new("weapon/Pistol.Bad.xml"), source);

        assert!(index.validations.iter().any(|message| {
            matches!(message.severity, crate::models::ValidationSeverity::Error)
                && message
                    .message
                    .contains("Value must be a finite 4-component vector")
        }));
        assert!(index.validations.iter().any(|message| {
            matches!(message.severity, crate::models::ValidationSeverity::Error)
                && message
                    .message
                    .contains("Info must be a finite 4-component vector")
        }));
    }

    #[test]
    fn save_index_skips_curve_validation_for_weapon_item_files() {
        let source = r#"<object name="libobj">
  <object name="curveBad">
    <field name="hidNumKnots" type="Enum">2</field>
    <object name="Knots">
      <object name="Knot">
        <field name="Value" type="Vector">1,2,3,4</field>
        <field name="Info" type="Vector">1,2,3,4</field>
        <field name="Type" type="Enum">0</field>
      </object>
    </object>
  </object>
  <field name="text_hidName" type="String">Weapon.Pistols.G19</field>
</object>"#;
        let path = Path::new("weapon/Weapon.Pistols.G19.xml");
        let index = index_xml(path, source);
        assert!(index.validations.iter().any(|message| {
            matches!(message.severity, crate::models::ValidationSeverity::Error)
        }));

        let save_index = index_xml_for_save(path, source);
        assert!(save_index.curves.is_empty());
        assert!(save_index
            .validations
            .iter()
            .all(|message| !matches!(message.severity, crate::models::ValidationSeverity::Error)));
    }

    #[test]
    fn indexes_self_closing_object_tags_without_unclosed_error() {
        let source = r#"<object name="libobj">
  <object name="Empty" />
  <field name="text_hidName" type="String">Weapon.Pistols.Test</field>
</object>"#;
        let path = Path::new("weapon/Weapon.Pistols.Test.xml");
        let index = index_xml(path, source);

        assert!(index
            .validations
            .iter()
            .all(|message| message.message != "unclosed object tag"));
        assert!(index
            .validations
            .iter()
            .all(|message| !matches!(message.severity, crate::models::ValidationSeverity::Error)));
    }

    #[test]
    fn indexes_weapon_pistols_g19_self_closing_objects() {
        let source = r#"<object name="libobj">
  <field name="text_hidName" type="String">Weapon.Pistols.G19</field>
  <object name="ItemDescriptor">
    <object name="RewardProperties">
      <object name="locstridTitleRewardMessage" />
      <object name="locstridDescriptionRewardMessage">
        <field name="LocalizationId" type="Int64">13952</field>
      </object>
    </object>
    <object name="ProgressionProperties">
      <object name="ProgressionNodeRequirements" />
    </object>
  </object>
</object>"#;
        let path = Path::new("weapon/Weapon.Pistols.G19.xml");

        for index_fn in [index_xml as fn(&Path, &str) -> _, index_xml_for_save] {
            let index = index_fn(path, source);
            assert!(index
                .validations
                .iter()
                .all(|message| message.message != "unclosed object tag"));
            assert!(index.validations.iter().all(|message| {
                !matches!(message.severity, crate::models::ValidationSeverity::Error)
            }));
        }
    }

    #[test]
    fn validates_hid_num_knots_mismatch() {
        let source = r#"<object name="libobj">
  <object name="curveBadCount">
    <field name="hidNumKnots" type="Enum">2</field>
    <object name="Knots">
      <object name="Knot">
        <field name="Value" type="Vector">1,2,3,4</field>
        <field name="Info" type="Vector">1,2,3,4</field>
        <field name="Type" type="Enum">0</field>
      </object>
    </object>
  </object>
</object>"#;
        let index = index_xml(Path::new("weapon/Pistol.BadCount.xml"), source);

        assert!(index.validations.iter().any(|message| {
            matches!(message.severity, crate::models::ValidationSeverity::Error)
                && message
                    .message
                    .contains("hidNumKnots=Some(2) but found 1 knots")
        }));
    }

    const ENTITY_LIBRARY_WITH_RESOURCE_OBJECTS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9F BD 06 81">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05">
            <Components>
                <CGraphicComponent>
                    <object fileModel="40 9E D2 38" />
                    <object
                        hidIndex="0"
                        fileModel="90 26 7F 60"
                        hidNodeName="$(Clip)">
                    </object>
                </CGraphicComponent>
            </Components>
        </Entity>
    </EntityReference>
</EntityLibrary>"#;

    fn has_libobj_object_validation_error(index: &crate::models::XmlDocumentIndex) -> bool {
        index.validations.iter().any(|message| {
            matches!(message.severity, ValidationSeverity::Error)
                && (message.message == "object without name"
                    || message.message == "unexpected closing object tag"
                    || message.message == "unclosed object tag")
        })
    }

    #[test]
    fn save_index_skips_libobj_validation_for_entity_library() {
        let path = Path::new("libraries/Weapons.xml");

        for index_fn in [index_xml as fn(&Path, &str) -> _, index_xml_for_save] {
            let index = index_fn(path, ENTITY_LIBRARY_WITH_RESOURCE_OBJECTS);
            assert_eq!(index.kind, XmlFileKind::EntityLibrary);
            assert!(!has_libobj_object_validation_error(&index));
            assert!(index.fields.is_empty());
            assert!(index.curves.is_empty());
            assert!(index.validations.iter().any(|message| {
                matches!(message.severity, ValidationSeverity::Ok) && message.message == "XML index OK"
            }));
        }
    }

    #[test]
    fn save_index_blocks_invalid_entity_library_byte_format() {
        let source = r#"<?xml version="1.0" encoding="utf-8"?>
<EntityLibrary>
    <EntityReference UID="9FBD0681">
        <Entity hidName="Weapons.Pistols.P9mm" disEntityId="E9 05"></Entity>
    </EntityReference>
</EntityLibrary>"#;
        let index = index_xml_for_save(Path::new("libraries/Weapons.xml"), source);

        assert_eq!(index.kind, XmlFileKind::EntityLibrary);
        assert!(!has_libobj_object_validation_error(&index));
        assert!(index.validations.iter().any(|message| {
            matches!(message.severity, ValidationSeverity::Error)
        }));
    }
}
