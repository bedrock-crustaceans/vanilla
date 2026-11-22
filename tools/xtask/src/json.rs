use std::error::Error;

use facet_value::Value;

const BYTE_ORDER_MARK: [u8; 3] = [0xEF, 0xBB, 0xBF];

pub fn parse(raw: &[u8]) -> Result<Value, Box<dyn Error>> {
    let raw = raw.strip_prefix(&BYTE_ORDER_MARK).unwrap_or(raw);
    Ok(facet_json::from_slice_jsonc(raw)?)
}

pub fn render(document: &Value) -> Result<String, Box<dyn Error>> {
    let mut text = facet_json::to_string_pretty(document)?;
    text.push('\n');
    Ok(text)
}
