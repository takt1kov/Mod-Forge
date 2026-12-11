use pdx_core::{Block, Document, Value};
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DescriptorInfo {
    pub name: Option<String>,
    pub supported_version: Option<String>,
    pub version: Option<String>,
    pub tags: Vec<String>,
    pub dependencies: Vec<String>,
    pub path: Option<String>,
}

pub fn parse_descriptor_text(text: &str) -> Option<DescriptorInfo> {
    let doc = Document::parse(text).ok()?;
    Some(from_block(&doc.root))
}

fn from_block(block: &Block) -> DescriptorInfo {
    DescriptorInfo {
        name: scalar(block, "name"),
        supported_version: scalar(block, "supported_version"),
        version: scalar(block, "version"),
        path: scalar(block, "path"),
        tags: string_list(block, "tags"),
        dependencies: string_list(block, "dependencies"),
    }
}

fn scalar(block: &Block, key: &str) -> Option<String> {
    block
        .get(key)
        .and_then(Value::as_scalar)
        .map(|value| value.to_string())
}

fn string_list(block: &Block, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    for value in block.get_all(key) {
        match value {
            Value::Scalar(scalar) => out.push(scalar.text.clone()),
            Value::Block(inner) => out.extend(inner.scalars().map(|s| s.text.clone())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_typical_descriptor() {
        let text = "\u{feff}name = \"My Mod\"\nsupported_version = \"1.15.*\"\nversion = \"1.0\"\n\
                    tags = { \"Historical\" \"Gameplay\" }\ndependencies = { \"Other Mod\" }\n\
                    path = \"mod/my_mod\"";
        let descriptor = parse_descriptor_text(text).unwrap();
        assert_eq!(descriptor.name.as_deref(), Some("My Mod"));
        assert_eq!(descriptor.supported_version.as_deref(), Some("1.15.*"));
        assert_eq!(
            descriptor.tags,
            vec!["Historical".to_string(), "Gameplay".to_string()]
        );
        assert_eq!(descriptor.dependencies, vec!["Other Mod".to_string()]);
        assert_eq!(descriptor.path.as_deref(), Some("mod/my_mod"));
    }
}
