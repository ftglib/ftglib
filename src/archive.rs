use crate::error::{Error, Result};
use plist::{Dictionary, Value};
use std::collections::BTreeSet;
use std::io::Cursor;

pub const MAX_MEMBER: u64 = 256 * 1024 * 1024;
pub const MAX_OBJECTS: usize = 1_000_000;
pub const MAX_DEPTH: usize = 512;

#[derive(Debug)]
pub struct Archive {
    pub objects: Vec<Value>,
    pub top: Dictionary,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(objects: Vec<Value>, root: u64) -> Vec<u8> {
        let mut top = Dictionary::new();
        top.insert("root".to_owned(), Value::Uid(plist::Uid::new(root)));
        let mut record = Dictionary::new();
        record.insert("$objects".to_owned(), Value::Array(objects));
        record.insert("$top".to_owned(), Value::Dictionary(top));
        let mut data = Vec::new();
        Value::Dictionary(record).to_writer_binary(&mut data).unwrap();
        data
    }

    #[test]
    fn binary_references_round_trip() {
        let data = bytes(vec![Value::String("$null".to_owned()), Value::String("value".to_owned())], 1);
        let archive = Archive::parse(&data).unwrap().unwrap();
        assert_eq!(archive.string(&Value::Uid(plist::Uid::new(1))).as_deref(), Some("value"));
    }

    #[test]
    fn invalid_reference_is_an_error() {
        let data = bytes(vec![Value::String("$null".to_owned())], 99);
        assert_eq!(Archive::parse(&data).unwrap_err().code, "invalid_reference");
    }

    #[test]
    fn cyclic_string_is_bounded() {
        let mut string = Dictionary::new();
        string.insert("NS.string".to_owned(), Value::Uid(plist::Uid::new(1)));
        let data = bytes(vec![Value::String("$null".to_owned()), Value::Dictionary(string)], 1);
        let archive = Archive::parse(&data).unwrap().unwrap();
        assert_eq!(archive.string(&Value::Uid(plist::Uid::new(1))), None);
    }

    #[test]
    fn xml_reference_is_supported() {
        let mut uid = Dictionary::new();
        uid.insert("CF$UID".to_owned(), Value::Integer(7_u64.into()));
        assert_eq!(reference(&Value::Dictionary(uid)), Some(7));
    }

    #[test]
    fn deep_xml_is_rejected_before_constructing_the_tree() {
        let xml = format!("<?xml version=\"1.0\"?><plist>{}<string>value</string>{}</plist>", "<array>".repeat(4096), "</array>".repeat(4096));
        assert_eq!(checked_plist(xml.as_bytes()).unwrap_err().code, "depth_limit");
    }
}

pub fn reference(value: &Value) -> Option<u64> {
    match value {
        Value::Uid(uid) => Some(uid.get()),
        Value::Dictionary(dictionary) if dictionary.len() == 1 => dictionary.get("CF$UID").and_then(Value::as_unsigned_integer),
        _ => None,
    }
}

pub fn checked_plist(data: &[u8]) -> Result<Option<Value>> {
    if data.len() as u64 > MAX_MEMBER {
        return Err(Error::new("size_limit", "A property list exceeds its size limit."));
    }
    let mut depth = 0_usize;
    for (count, event) in plist::stream::Reader::new(Cursor::new(data)).enumerate() {
        if count >= 8_000_000 {
            return Err(Error::new("size_limit", "A property list exceeds its event limit."));
        }
        let event = match event {
            Ok(event) => event,
            Err(_) => return Ok(None),
        };
        match event {
            plist::stream::Event::StartArray(length) | plist::stream::Event::StartDictionary(length) => {
                if length.is_some_and(|length| length > MAX_OBJECTS as u64) {
                    return Err(Error::new("size_limit", "A property-list collection exceeds its size limit."));
                }
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(Error::new("depth_limit", "A property list is too deeply nested."));
                }
            }
            plist::stream::Event::EndCollection => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| Error::new("invalid_archive", "A property-list container is unbalanced."))?;
            }
            _ => {}
        }
    }
    Ok(Value::from_reader(Cursor::new(data)).ok())
}

impl Archive {
    pub fn parse(data: &[u8]) -> Result<Option<Self>> {
        if data.len() as u64 > MAX_MEMBER {
            return Err(Error::new("size_limit", "An archive exceeds its size limit."));
        }
        let Some(value) = checked_plist(data)? else { return Ok(None) };
        let Value::Dictionary(mut dictionary) = value else {
            return Ok(None);
        };
        if !dictionary.contains_key("$objects") && !dictionary.contains_key("$top") {
            return Ok(None);
        }
        let Some(Value::Array(objects)) = dictionary.remove("$objects") else {
            return Err(Error::new("invalid_archive", "An archive has no object table."));
        };
        let Some(Value::Dictionary(top)) = dictionary.remove("$top") else {
            return Err(Error::new("invalid_archive", "An archive has no root table."));
        };
        if objects.is_empty() || objects.len() > MAX_OBJECTS {
            return Err(Error::new("size_limit", "An archive object table is empty or exceeds its limit."));
        }
        let result = Self { objects, top };
        for object in &result.objects {
            result.validate_value(object, 0)?;
        }
        for value in result.top.values() {
            result.validate_value(value, 0)?;
        }
        Ok(Some(result))
    }

    fn validate_value(&self, value: &Value, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(Error::new("depth_limit", "An archive container is too deeply nested."));
        }
        if let Some(index) = reference(value) {
            if index as usize >= self.objects.len() {
                return Err(Error::new("invalid_reference", "An archive contains an invalid object reference."));
            }
            return Ok(());
        }
        match value {
            Value::Array(values) => {
                for value in values {
                    self.validate_value(value, depth + 1)?;
                }
            }
            Value::Dictionary(values) => {
                for value in values.values() {
                    self.validate_value(value, depth + 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn object(&self, value: &Value) -> Option<&Value> {
        reference(value).and_then(|index| self.objects.get(index as usize))
    }

    pub fn dictionary(&self, value: &Value) -> Option<&Dictionary> {
        self.object(value)?.as_dictionary()
    }

    pub fn string(&self, value: &Value) -> Option<String> {
        self.string_inner(value, &mut BTreeSet::new(), 0)
    }

    fn string_inner(&self, value: &Value, visited: &mut BTreeSet<u64>, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        let target = if let Some(index) = reference(value) {
            if index == 0 || !visited.insert(index) {
                return None;
            }
            self.objects.get(index as usize)?
        } else {
            value
        };
        match target {
            Value::String(string) => Some(string.clone()),
            Value::Dictionary(dictionary) => self.string_inner(dictionary.get("NS.string")?, visited, depth + 1),
            _ => None,
        }
    }

    pub fn pairs(&self, value: &Value) -> Result<Vec<(String, String)>> {
        let Some(dictionary) = self.dictionary(value) else {
            return Ok(Vec::new());
        };
        let keys = dictionary.get("NS.keys").and_then(Value::as_array);
        let values = dictionary.get("NS.objects").and_then(Value::as_array);
        let (Some(keys), Some(values)) = (keys, values) else {
            return Ok(Vec::new());
        };
        if keys.len() != values.len() {
            return Err(Error::new(
                "invalid_archive",
                "An archived dictionary has mismatched keys and values.",
            ));
        }
        Ok(keys
            .iter()
            .zip(values)
            .filter_map(|(key, value)| Some((self.string(key)?, self.string(value)?)))
            .collect())
    }

    pub fn page_root(&self, root_keys: &BTreeSet<String>) -> Option<u64> {
        for (key, value) in &self.top {
            let Some(dictionary) = self.dictionary(value) else { continue };
            if dictionary.contains_key("children") || root_keys.contains(key) {
                if let Some(index) = reference(value) {
                    return Some(index);
                }
            }
        }
        None
    }

    pub fn partial_indices(&self) -> Vec<usize> {
        let mut indices = Vec::new();
        let mut seen = BTreeSet::new();
        if let Some(value) = self
            .top
            .get("partials")
            .and_then(|v| self.dictionary(v))
            .and_then(|v| v.get("NS.objects"))
            .and_then(Value::as_array)
        {
            for value in value {
                if let Some(index) = reference(value) {
                    if seen.insert(index as usize) {
                        indices.push(index as usize);
                    }
                }
            }
        }
        for index in 1..self.objects.len() {
            if seen.insert(index) {
                indices.push(index);
            }
        }
        indices.retain(|index| {
            let Some(dictionary) = self.objects[*index].as_dictionary() else {
                return false;
            };
            dictionary.contains_key("topNode") && dictionary.contains_key("uid") && dictionary.contains_key("title")
        });
        indices
    }
}
