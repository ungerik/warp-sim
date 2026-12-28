//! JSON text to a [`Draft`]: syntax, shape and types, every error with a path.
//!
//! Two stages. The text is first read into a `serde_json::Value` through
//! [`StrictValue`], which rejects duplicate keys and tracks the path of
//! syntax errors (`NaN`, `Infinity`, `1e999`, trailing commas). Each
//! top-level block and each entity is then deserialised on its own, so one
//! broken block does not hide the errors in the others, and an entity's
//! errors are reported under `entities[i] (id)`.

use std::fmt::Write as _;

use serde::Deserialize;
use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use serde_path_to_error::Segment;

use crate::error::{Issue, ROOT_PATH};
use crate::model::{
    BlackHole, Camera, ChargedBlackHole, Entity, Environment, Hull, LapseLobe, Lattice,
    OracleSettings, SCHEMA_VERSION, Scene, ShiftLobe, Sky, TestParticleSet, Voyage, WarpBubble,
    Wormhole,
};

/// Top-level fields of schema version 1.
const TOP_LEVEL_FIELDS: &[&str] = &[
    "schema_version",
    "name",
    "entities",
    "camera",
    "sky",
    "oracle",
];

/// A scene whose blocks were parsed independently. A block that failed to
/// parse is `None` (its error is already reported); validation rules skip
/// what they cannot see.
pub(crate) struct Draft {
    pub name: Option<String>,
    /// The entities that parsed, with their index in the file.
    pub entities: Vec<LocatedEntity>,
    /// Whether every entity parsed (rules that need the whole set, such as
    /// the horizon radius, run only then).
    pub entities_complete: bool,
    pub camera: Option<Camera>,
    pub sky: Option<Sky>,
    pub oracle: Option<OracleSettings>,
}

impl Draft {
    /// The scene, if every block parsed.
    pub(crate) fn into_scene(self) -> Option<Scene> {
        if !self.entities_complete {
            return None;
        }
        Some(Scene {
            schema_version: SCHEMA_VERSION,
            name: self.name?,
            entities: self.entities.into_iter().map(|e| e.entity).collect(),
            camera: self.camera?,
            sky: self.sky?,
            oracle: self.oracle?,
        })
    }
}

/// An entity and its index in the `entities` array.
pub(crate) struct LocatedEntity {
    pub index: usize,
    pub entity: Entity,
}

impl LocatedEntity {
    /// The entity's path, like `entities[0] (bh)`.
    pub(crate) fn path(&self) -> String {
        entity_path(self.index, self.entity.id())
    }
}

/// `entities[i]`, followed by ` (id)` when the entity has a non-empty id.
pub fn entity_path(index: usize, id: Option<&str>) -> String {
    match id {
        Some(id) if !id.is_empty() => format!("entities[{index}] ({id})"),
        _ => format!("entities[{index}]"),
    }
}

/// Parses `json` into a draft plus the issues found on the way. Returns
/// `Err` only when nothing further can be checked: invalid JSON, a root that
/// is not an object, or a missing or unsupported `schema_version` (the rest
/// of the document would be read under the wrong rules).
pub(crate) fn parse(json: &str) -> Result<(Draft, Vec<Issue>), Vec<Issue>> {
    let root = syntax(json)?;
    let Value::Object(root) = root else {
        return Err(vec![Issue::new(
            ROOT_PATH,
            format!("expected a JSON object, got {}", describe(&root)),
        )]);
    };
    schema_version(&root)?;

    let mut issues = Vec::new();
    for key in root.keys() {
        if !TOP_LEVEL_FIELDS.contains(&key.as_str()) {
            issues.push(Issue::new(
                key.as_str(),
                format!(
                    "unknown field `{key}`, expected one of {}",
                    list(TOP_LEVEL_FIELDS)
                ),
            ));
        }
    }
    let name = optional_block::<String>(&root, "name", &mut issues);
    let (entities, entities_complete) = entities(root.get("entities"), &mut issues);
    let camera = match root.get("camera") {
        None => {
            issues.push(Issue::new("camera", "missing field `camera`"));
            None
        }
        Some(value) => block::<Camera>(value, "camera", &mut issues),
    };
    let sky = optional_block::<Sky>(&root, "sky", &mut issues);
    let oracle = optional_block::<OracleSettings>(&root, "oracle", &mut issues);

    let draft = Draft {
        name,
        entities,
        entities_complete,
        camera,
        sky,
        oracle,
    };
    Ok((draft, issues))
}

/// Stage one: JSON syntax, duplicate keys and number range.
fn syntax(json: &str) -> Result<Value, Vec<Issue>> {
    let mut de = serde_json::Deserializer::from_str(json);
    let value = match serde_path_to_error::deserialize::<_, StrictValue>(&mut de) {
        Ok(StrictValue(value)) => value,
        Err(err) => {
            return Err(vec![Issue::new(
                join("", err.path()),
                err.inner().to_string(),
            )]);
        }
    };
    if let Err(err) = de.end() {
        return Err(vec![Issue::new(ROOT_PATH, err.to_string())]);
    }
    Ok(value)
}

fn schema_version(root: &Map<String, Value>) -> Result<(), Vec<Issue>> {
    match root.get("schema_version") {
        Some(value) if value.as_u64() == Some(u64::from(SCHEMA_VERSION)) => Ok(()),
        Some(value) => Err(vec![Issue::new(
            "schema_version",
            format!(
                "unsupported schema_version {value}; this build reads schema_version {SCHEMA_VERSION}"
            ),
        )]),
        None => Err(vec![Issue::new(
            "schema_version",
            format!(
                "missing field `schema_version`; this build reads schema_version {SCHEMA_VERSION}"
            ),
        )]),
    }
}

/// Most entities a scene may list. Milestone 1 accepts at most one black
/// hole; the cap keeps per-entity work bounded for any scene a file or the
/// editor hands over. It is not the GPU's capacity
/// (`metric::wgsl::MAX_ENTITIES`, 8): the validator refuses more warp
/// bubbles than that.
pub const MAX_SCENE_ENTITIES: usize = 64;

fn entities(value: Option<&Value>, issues: &mut Vec<Issue>) -> (Vec<LocatedEntity>, bool) {
    let items = match value {
        Some(Value::Array(items)) => items,
        Some(other) => {
            issues.push(Issue::new(
                "entities",
                format!("expected an array, got {}", describe(other)),
            ));
            return (Vec::new(), false);
        }
        None => {
            issues.push(Issue::new(
                "entities",
                "missing field `entities` (use [] for flat spacetime)",
            ));
            return (Vec::new(), false);
        }
    };
    if items.len() > MAX_SCENE_ENTITIES {
        issues.push(Issue::new(
            "entities",
            format!("at most {MAX_SCENE_ENTITIES} entities, got {}", items.len()),
        ));
        return (Vec::new(), false);
    }
    let mut parsed = Vec::with_capacity(items.len());
    let mut complete = true;
    for (index, item) in items.iter().enumerate() {
        match entity(index, item, issues) {
            Some(entity) => parsed.push(LocatedEntity { index, entity }),
            None => complete = false,
        }
    }
    (parsed, complete)
}

/// Dispatches on `kind` by hand rather than with serde's internally tagged
/// enums, which buffer the entity and lose the path of errors inside it.
fn entity(index: usize, item: &Value, issues: &mut Vec<Issue>) -> Option<Entity> {
    let Value::Object(fields) = item else {
        issues.push(Issue::new(
            entity_path(index, None),
            format!("expected an object, got {}", describe(item)),
        ));
        return None;
    };
    let path = entity_path(index, fields.get("id").and_then(Value::as_str));
    let kind = match fields.get("kind") {
        Some(Value::String(kind)) => kind.as_str(),
        Some(other) => {
            issues.push(Issue::new(
                format!("{path}.kind"),
                format!("expected a string, got {}", describe(other)),
            ));
            return None;
        }
        None => {
            issues.push(Issue::new(
                path,
                format!("missing field `kind`; known kinds: {}", list(Entity::KINDS)),
            ));
            return None;
        }
    };
    let mut rest = fields.clone();
    rest.remove("kind");
    let rest = Value::Object(rest);
    match kind {
        "black_hole" => block::<BlackHole>(&rest, &path, issues).map(Entity::BlackHole),
        "hull" => block::<Hull>(&rest, &path, issues).map(Entity::Hull),
        "environment" => block::<Environment>(&rest, &path, issues).map(Entity::Environment),
        "warp_bubble" => block::<WarpBubble>(&rest, &path, issues).map(Entity::WarpBubble),
        "voyage" => block::<Voyage>(&rest, &path, issues).map(Entity::Voyage),
        "shift_lobe" => block::<ShiftLobe>(&rest, &path, issues).map(Entity::ShiftLobe),
        "lapse_lobe" => block::<LapseLobe>(&rest, &path, issues).map(Entity::LapseLobe),
        "test_particle_set" => {
            block::<TestParticleSet>(&rest, &path, issues).map(Entity::TestParticleSet)
        }
        "lattice" => block::<Lattice>(&rest, &path, issues).map(Entity::Lattice),
        "charged_black_hole" => {
            block::<ChargedBlackHole>(&rest, &path, issues).map(Entity::ChargedBlackHole)
        }
        "wormhole" => block::<Wormhole>(&rest, &path, issues).map(Entity::Wormhole),
        unknown => {
            issues.push(Issue::new(
                format!("{path}.kind"),
                format!(
                    "unknown entity kind `{unknown}`; known kinds: {}",
                    list(Entity::KINDS)
                ),
            ));
            None
        }
    }
}

/// An omittable block: absent means the default; present (even `null`)
/// must parse.
fn optional_block<T: DeserializeOwned + Default>(
    root: &Map<String, Value>,
    key: &str,
    issues: &mut Vec<Issue>,
) -> Option<T> {
    match root.get(key) {
        None => Some(T::default()),
        Some(value) => block(value, key, issues),
    }
}

/// Deserialises one block, reporting a failure under `prefix`.
fn block<T: DeserializeOwned>(value: &Value, prefix: &str, issues: &mut Vec<Issue>) -> Option<T> {
    match serde_path_to_error::deserialize::<_, T>(value) {
        Ok(parsed) => Some(parsed),
        Err(err) => {
            issues.push(Issue::new(
                join(prefix, err.path()),
                err.inner().to_string(),
            ));
            None
        }
    }
}

/// `prefix` followed by the serde path, as `a.b[0].c`.
fn join(prefix: &str, path: &serde_path_to_error::Path) -> String {
    let mut out = prefix.to_owned();
    for segment in path {
        match segment {
            Segment::Seq { index } => {
                let _ = write!(out, "[{index}]");
            }
            Segment::Map { key } => push_field(&mut out, key),
            Segment::Enum { variant } => push_field(&mut out, variant),
            Segment::Unknown => push_field(&mut out, "?"),
        }
    }
    if out.is_empty() {
        ROOT_PATH.to_owned()
    } else {
        out
    }
}

fn push_field(out: &mut String, name: &str) {
    if !out.is_empty() {
        out.push('.');
    }
    out.push_str(name);
}

/// `` `a`, `b`, `c` ``.
fn list(names: &[&str]) -> String {
    names
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn describe(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// A `serde_json::Value` that rejects duplicate object keys (serde_json's
/// own `Value` keeps the last one silently, and `JSON.parse` does the same,
/// so a scene with a duplicate key would mean different things to a reader
/// that keeps the first).
struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(StrictVisitor).map(StrictValue)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("number is not finite"))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_owned()))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(StrictValue(item)) = seq.next_element()? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut fields = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if fields.contains_key(&key) {
                return Err(de::Error::custom(format!("duplicate key `{key}`")));
            }
            let StrictValue(value) = map.next_value()?;
            fields.insert(key, value);
        }
        Ok(Value::Object(fields))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_path_shows_non_empty_ids_only() {
        assert_eq!(entity_path(0, Some("bh")), "entities[0] (bh)");
        assert_eq!(entity_path(2, None), "entities[2]");
        assert_eq!(entity_path(3, Some("")), "entities[3]");
    }

    #[test]
    fn strict_value_rejects_duplicate_keys_with_path() {
        let err = syntax(r#"{"camera": {"time": 0, "time": 1}}"#).unwrap_err();
        assert_eq!(err.len(), 1);
        assert!(err[0].path.starts_with("camera"), "{:?}", err[0]);
        assert!(
            err[0].message.contains("duplicate key `time`"),
            "{:?}",
            err[0]
        );
    }

    #[test]
    fn trailing_content_is_rejected() {
        let err = syntax(r#"{"a": 1} {"#).unwrap_err();
        assert_eq!(err[0].path, ROOT_PATH);
        assert!(err[0].message.contains("trailing"), "{:?}", err[0]);
    }

    #[test]
    fn non_object_root_is_rejected() {
        let err = parse("[1, 2]").err().expect("array root must fail");
        assert_eq!(err[0].path, ROOT_PATH);
        assert!(err[0].message.contains("expected a JSON object"));
    }
}
