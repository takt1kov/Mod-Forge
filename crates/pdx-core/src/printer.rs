use crate::parser::{Block, Document, Scalar, Value};

pub fn print_document(doc: &Document) -> String {
    let mut out = String::new();
    write_block(&doc.root, 0, &mut out);
    out
}

fn write_block(block: &Block, depth: usize, out: &mut String) {
    for entry in &block.entries {
        write_indent(depth, out);
        match (&entry.key, &entry.op) {
            (Some(key), Some(op)) => {
                out.push_str(&scalar_text(key));
                out.push(' ');
                out.push_str(op);
                out.push(' ');
                write_value(&entry.value, depth, out);
            }
            _ => write_value(&entry.value, depth, out),
        }
    }
}

fn write_value(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Scalar(scalar) => {
            out.push_str(&scalar_text(scalar));
            out.push('\n');
        }
        Value::Block(block) => {
            out.push_str("{\n");
            write_block(block, depth + 1, out);
            write_indent(depth, out);
            out.push_str("}\n");
        }
    }
}

fn scalar_text(scalar: &Scalar) -> String {
    if scalar.quoted {
        format!("\"{}\"", scalar.text)
    } else {
        scalar.text.clone()
    }
}

fn write_indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push('\t');
    }
}
