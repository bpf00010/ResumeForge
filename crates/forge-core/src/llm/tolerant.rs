use std::fmt;

use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::vault::{BulletItem, SkillCategory};

/// Treat BOTH missing fields AND explicit JSON `null` as `T::default()`.
pub fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    let opt = Option::<T>::deserialize(deserializer)?;
    Ok(opt.unwrap_or_default())
}

/// Deserialize an optional string cleanly: `null`, whitespace-only `""`, and non-empty strings,
/// also coercing JSON numbers/booleans into trimmed strings if emitted by an LLM.
pub fn deserialize_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Value>::deserialize(deserializer)?;
    Ok(opt.and_then(|v| value_to_clean_string(&v)))
}

/// Deserialize a required `String` field leniently from `null`, string, number, or boolean.
pub fn deserialize_lenient_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<Value>::deserialize(deserializer)?;
    Ok(opt
        .and_then(|v| value_to_clean_string(&v))
        .unwrap_or_default())
}

/// Accept `null` -> `[]`, a single string `"Dean's List"` -> `["Dean's List"]`,
/// or a JSON array `["A", "B"]` (coercing scalars and skipping null/empty elements).
pub fn deserialize_string_or_vec<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    Ok(match val {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(arr)) => arr
            .into_iter()
            .filter_map(|v| match v {
                Value::Object(mut map) => map
                    .remove("name")
                    .or_else(|| map.remove("text"))
                    .or_else(|| map.remove("skill"))
                    .or_else(|| map.remove("value"))
                    .and_then(|inner| value_to_clean_string(&inner)),
                other => value_to_clean_string(&other),
            })
            .collect(),
        Some(other) => value_to_clean_string(&other).into_iter().collect(),
    })
}

/// Accept integer `35`, float `35.4` (rounded), numeric string `"35"`, or `null` -> `0`.
pub fn deserialize_flexible_u32<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        None | Some(Value::Null) => Ok(0),
        Some(v) => value_to_u64(&v)
            .map(|n| n.min(u32::MAX as u64) as u32)
            .ok_or_else(|| de::Error::custom(format!("expected numeric u32 or null, got {v}"))),
    }
}

/// Accept integer `35`, float `35.4` (rounded), numeric string `"35"`, or `null` -> `0`.
pub fn deserialize_flexible_u8<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        None | Some(Value::Null) => Ok(0),
        Some(v) => value_to_u64(&v)
            .map(|n| n.min(u8::MAX as u64) as u8)
            .ok_or_else(|| de::Error::custom(format!("expected numeric u8 or null, got {v}"))),
    }
}

/// Accept `true`/`false`, `"true"`/`"false"`, `"yes"`/`"no"`, `1`/`0`, or `null` -> `false`.
pub fn deserialize_flexible_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(b),
        Some(Value::Number(n)) => Ok(n.as_i64().unwrap_or(0) != 0),
        Some(Value::String(s)) => match s.trim().to_lowercase().as_str() {
            "" | "false" | "no" | "0" | "null" => Ok(false),
            "true" | "yes" | "1" => Ok(true),
            other => Err(de::Error::custom(format!("invalid boolean string '{other}'"))),
        },
        Some(other) => Err(de::Error::custom(format!("expected bool, got {other}"))),
    }
}

pub(crate) fn value_to_clean_string(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub(crate) fn value_to_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n
            .as_u64()
            .or_else(|| n.as_i64().map(|i| i.max(0) as u64))
            .or_else(|| n.as_f64().map(|f| f.max(0.0).round() as u64)),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Some(0)
            } else if let Ok(u) = trimmed.parse::<u64>() {
                Some(u)
            } else if let Ok(f) = trimmed.parse::<f64>() {
                Some(f.max(0.0).round() as u64)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Object form parsed inside `FlexibleBullet`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FlexibleBulletObj {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub id: Option<String>,
    #[serde(
        default,
        alias = "bullet",
        alias = "content",
        alias = "description",
        alias = "statement",
        deserialize_with = "deserialize_lenient_string"
    )]
    pub text: String,
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_string_or_vec")]
    pub source_ids: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    pub primary_source_id: Option<String>,
}

/// Accepts EITHER a plain string `"Resolved 300+ tickets..."` OR an object
/// `{"text"|"bullet"|"content"|"description": "...", ...}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FlexibleBullet {
    Plain(String),
    Object(FlexibleBulletObj),
}

impl FlexibleBullet {
    pub fn into_text_and_meta(self) -> FlexibleBulletObj {
        match self {
            FlexibleBullet::Plain(s) => FlexibleBulletObj {
                text: s.trim().to_string(),
                ..Default::default()
            },
            FlexibleBullet::Object(mut obj) => {
                obj.text = obj.text.trim().to_string();
                obj
            }
        }
    }

    pub fn into_bullet_item(self, fallback_id: String) -> Option<BulletItem> {
        let obj = self.into_text_and_meta();
        if obj.text.is_empty() {
            return None;
        }
        let id = obj
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_id);
        Some(BulletItem {
            id,
            text: obj.text,
            tags: obj.tags,
        })
    }
}

/// Deserialize a `Vec<FlexibleBullet>` while treating `null` cleanly as `Vec::new()`
/// and coercing a single scalar string/object into a 1-element vec.
pub fn deserialize_flexible_bullets<'de, D>(
    deserializer: D,
) -> Result<Vec<FlexibleBullet>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    match val {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(arr)) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                if item.is_null() {
                    continue;
                }
                let parsed: FlexibleBullet =
                    serde_json::from_value(item).map_err(de::Error::custom)?;
                out.push(parsed);
            }
            Ok(out)
        }
        Some(single) => {
            let parsed: FlexibleBullet =
                serde_json::from_value(single).map_err(de::Error::custom)?;
            Ok(vec![parsed])
        }
    }
}

/// Tolerant representation of categorized skills emitted by LLMs.
/// Accepts:
/// 1. Categorized objects: `[{"category"|"name"|"group": "Systems", "items"|"skills"|"values": [...]}]`
/// 2. Key-value map: `{"Systems": ["Linux", "AD"], "Cloud": "Azure"}`
/// 3. Flat array of strings: `["Linux", "Active Directory", "Cisco IOS"]` -> single `"Technical Skills"`
/// 4. `null` or empty -> `[]`
#[derive(Debug, Clone, Default, Serialize)]
pub struct FlexibleSkills(pub Vec<SkillCategory>);

impl FlexibleSkills {
    pub fn into_skill_categories(self) -> Vec<SkillCategory> {
        let mut out = Vec::new();
        for (idx, mut cat) in self.0.into_iter().enumerate() {
            let items: Vec<String> = cat
                .items
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if items.is_empty() {
                continue;
            }
            let title = cat.category.trim();
            cat.category = if title.is_empty() {
                "Technical Skills".to_string()
            } else {
                title.to_string()
            };
            cat.items = items;
            if cat.id.trim().is_empty() {
                cat.id = format!("skill_{:02}", idx + 1);
            }
            out.push(cat);
        }
        out
    }
}

impl<'de> Deserialize<'de> for FlexibleSkills {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SkillsVisitor;

        impl<'de> Visitor<'de> for SkillsVisitor {
            type Value = FlexibleSkills;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("skill category list, flat skill list, category map, or null")
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(FlexibleSkills(Vec::new()))
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(FlexibleSkills(Vec::new()))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                let items: Vec<String> = v
                    .split([',', '|', ';'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect();
                if items.is_empty() {
                    return Ok(FlexibleSkills(Vec::new()));
                }
                Ok(FlexibleSkills(vec![SkillCategory {
                    id: String::new(),
                    category: "Technical Skills".into(),
                    items,
                }]))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut categories = Vec::new();
                let mut flat_items = Vec::new();

                while let Some(val) = seq.next_element::<Value>()? {
                    match val {
                        Value::Null => continue,
                        Value::String(s) => {
                            let t = s.trim();
                            if !t.is_empty() {
                                flat_items.push(t.to_string());
                            }
                        }
                        Value::Object(map) => {
                            let obj_val = Value::Object(map);
                            let raw: RawSkillCategoryDto =
                                serde_json::from_value(obj_val).map_err(de::Error::custom)?;
                            if !raw.items.is_empty() {
                                categories.push(SkillCategory {
                                    id: raw.id.unwrap_or_default(),
                                    category: raw.category,
                                    items: raw.items,
                                });
                            }
                        }
                        other => {
                            if let Some(s) = value_to_clean_string(&other) {
                                flat_items.push(s);
                            }
                        }
                    }
                }

                if !flat_items.is_empty() {
                    categories.push(SkillCategory {
                        id: String::new(),
                        category: "Technical Skills".into(),
                        items: flat_items,
                    });
                }

                Ok(FlexibleSkills(categories))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut categories = Vec::new();
                while let Some((key, val)) = map.next_entry::<String, Value>()? {
                    let items: Vec<String> = serde_json::from_value::<FlexibleStringOrVecHelper>(val)
                        .map_err(de::Error::custom)?
                        .0;
                    if !items.is_empty() {
                        categories.push(SkillCategory {
                            id: String::new(),
                            category: key,
                            items,
                        });
                    }
                }
                Ok(FlexibleSkills(categories))
            }
        }

        deserializer.deserialize_any(SkillsVisitor)
    }
}

#[derive(Deserialize)]
struct FlexibleStringOrVecHelper(#[serde(deserialize_with = "deserialize_string_or_vec")] Vec<String>);

#[derive(Deserialize)]
struct RawSkillCategoryDto {
    #[serde(default, deserialize_with = "deserialize_opt_string")]
    id: Option<String>,
    #[serde(
        default,
        alias = "name",
        alias = "group",
        alias = "title",
        deserialize_with = "deserialize_lenient_string"
    )]
    category: String,
    #[serde(
        default,
        alias = "skills",
        alias = "values",
        alias = "technologies",
        alias = "list",
        deserialize_with = "deserialize_string_or_vec"
    )]
    items: Vec<String>,
}

/// Deterministic JSON pre-cleaner executed BEFORE `serde_json` parses untrusted LLM output:
/// 1. Strips UTF-8 BOM
/// 2. Extracts content inside outermost ```json / ``` fence if present
/// 3. Isolates outermost balanced `{ ... }` or `[ ... ]` block (discarding chatter)
/// 4. Strips trailing commas before `}` or `]` outside JSON string literals
pub fn sanitize_llm_json(raw: &str) -> String {
    let no_bom = raw.trim().trim_start_matches('\u{FEFF}').trim();
    let unfenced = strip_code_fences_anywhere(no_bom);
    let sliced = extract_json_block(unfenced).unwrap_or(unfenced);
    remove_trailing_commas(sliced).trim().to_string()
}

fn strip_code_fences_anywhere(s: &str) -> &str {
    let trimmed = s.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        let inner = rest.trim();
        if let Some(end) = inner.rfind("```") {
            return inner[..end].trim();
        }
        return inner;
    }
    if let Some(rest) = trimmed.strip_prefix("```") {
        let inner = rest.trim();
        if let Some(end) = inner.rfind("```") {
            return inner[..end].trim();
        }
        return inner;
    }
    if let Some(fence_pos) = trimmed.find("```json") {
        let after = trimmed[fence_pos + "```json".len()..].trim();
        if let Some(end) = after.rfind("```") {
            return after[..end].trim();
        }
        return after;
    }
    if let Some(fence_pos) = trimmed.find("```") {
        let after = trimmed[fence_pos + "```".len()..].trim();
        if let Some(line_end) = after.find('\n') {
            let first_line = after[..line_end].trim();
            let body = if first_line.chars().all(|c| c.is_ascii_alphanumeric()) {
                &after[line_end + 1..]
            } else {
                after
            };
            if let Some(end) = body.rfind("```") {
                return body[..end].trim();
            }
            return body.trim();
        }
    }
    trimmed
}

pub fn extract_json_block(s: &str) -> Option<&str> {
    let obj_start = s.find('{');
    let arr_start = s.find('[');
    let (start, open, close) = match (obj_start, arr_start) {
        (Some(o), Some(a)) if a < o => (a, '[', ']'),
        (Some(o), _) => (o, '{', '}'),
        (None, Some(a)) => (a, '[', ']'),
        (None, None) => return None,
    };
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (rel_idx, ch) in s[start..].char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
        } else if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some(&s[start..=start + rel_idx]);
            }
        }
    }
    None
}

/// Remove invalid trailing commas preceding `}` / `]` and strip illegal non-JSON
/// backslash escapes inside string literals (e.g. `\$`, `\#`, `\%`, `\'` emitted by LLMs).
pub fn remove_trailing_commas(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut in_str = false;
    let mut escaped = false;
    let mut i = 0;

    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        if in_str {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                let next = input[i + ch_len..].chars().next();
                if matches!(next, Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u')) {
                    out.push(ch);
                    escaped = true;
                }
                // Otherwise drop stray invalid JSON backslash (e.g., `\$` -> `$`)
            } else {
                out.push(ch);
                if ch == '"' {
                    in_str = false;
                }
            }
            i += ch_len;
            continue;
        }

        if ch == '"' {
            in_str = true;
            out.push(ch);
            i += ch_len;
            continue;
        }

        if ch == ',' {
            // Look ahead past whitespace; if next non-whitespace char is `}` or `]`, skip comma.
            let mut look = i + ch_len;
            let mut is_trailing = false;
            while look < bytes.len() {
                let next_ch = input[look..].chars().next().unwrap();
                if next_ch.is_whitespace() {
                    look += next_ch.len_utf8();
                } else {
                    is_trailing = matches!(next_ch, '}' | ']');
                    break;
                }
            }
            if is_trailing {
                i += ch_len;
                continue;
            }
        }

        out.push(ch);
        i += ch_len;
    }

    out
}

/// Helper to deserialize `Option<T>` or default on `null` for generic payloads cleanly.
pub fn parse_sanitized_json<T: DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
    let cleaned = sanitize_llm_json(raw);
    serde_json::from_str::<T>(&cleaned)
}
