//! Dotted/bracketed JSON scene patching, ordered patch lists, and camera
//! overrides.

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};

use crate::error::EngineError;

/// Largest GPU image area (64 Mpx = 8192×8192), shared with `crates/cli`.
pub const MAX_GPU_COLUMN_PIXELS: u64 = 1 << 26;

/// Ordered list of `(path, value)` JSON patches.
///
/// Preserves exact application order (important when mutating or deleting array
/// elements via `--set`) while accepting either a JSON object `{ "path": val }`
/// or an array of `[path, val]` pairs during deserialization.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatchList(pub Vec<(String, Value)>);

impl PatchList {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, path: impl Into<String>, value: Value) {
        self.0.push((path.into(), value));
    }

    pub fn extend_from(&mut self, other: &Self) {
        self.0.extend(other.0.iter().cloned());
    }
}

impl FromIterator<(String, Value)> for PatchList {
    fn from_iter<T: IntoIterator<Item = (String, Value)>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl Serialize for PatchList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = Map::with_capacity(self.0.len());
        for (k, v) in &self.0 {
            map.insert(k.clone(), v.clone());
        }
        map.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PatchList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PatchListVisitor;

        impl<'de> Visitor<'de> for PatchListVisitor {
            type Value = PatchList;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(
                    "a JSON object of path->value patches or an array of [path, value] pairs",
                )
            }

            fn visit_map<M: MapAccess<'de>>(self, mut access: M) -> Result<Self::Value, M::Error> {
                let mut entries = Vec::new();
                while let Some((k, v)) = access.next_entry::<String, Value>()? {
                    entries.push((k, v));
                }
                Ok(PatchList(entries))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some((k, v)) = seq.next_element::<(String, Value)>()? {
                    entries.push((k, v));
                }
                Ok(PatchList(entries))
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(PatchList::new())
            }
        }

        deserializer.deserialize_any(PatchListVisitor)
    }
}

/// Camera overrides applied on top of a scene JSON before validation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look_at: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_fov_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

impl CameraOverride {
    pub fn is_empty(&self) -> bool {
        self.time.is_none()
            && self.position.is_none()
            && self.look_at.is_none()
            && self.up.is_none()
            && self.vertical_fov_deg.is_none()
            && self.width.is_none()
            && self.height.is_none()
    }

    /// Applies any set fields from `other` on top of `self`.
    pub fn merge(&mut self, other: &Self) {
        if other.time.is_some() {
            self.time = other.time;
        }
        if other.position.is_some() {
            self.position = other.position;
        }
        if other.look_at.is_some() {
            self.look_at = other.look_at;
        }
        if other.up.is_some() {
            self.up = other.up;
        }
        if other.vertical_fov_deg.is_some() {
            self.vertical_fov_deg = other.vertical_fov_deg;
        }
        if other.width.is_some() {
            self.width = other.width;
        }
        if other.height.is_some() {
            self.height = other.height;
        }
    }
}

/// A parsed path segment for scene JSON patching.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    Key(String),
    Index(usize),
    /// Match an array element whose object has `"id": "<name>"`.
    EntityId(String),
}

fn parse_path(path: &str) -> Result<Vec<Segment>, EngineError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(EngineError::Usage(
            "patch path must not be empty".to_owned(),
        ));
    }
    let mut segments = Vec::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '.' {
            i += 1;
            if i == chars.len() {
                return Err(EngineError::Usage(format!(
                    "trailing '.' in patch path {path:?}"
                )));
            }
            continue;
        }
        if chars[i] == '[' {
            i += 1;
            let start = i;
            while i < chars.len() && chars[i] != ']' {
                i += 1;
            }
            if i == chars.len() {
                return Err(EngineError::Usage(format!(
                    "unclosed '[' in patch path {path:?}"
                )));
            }
            let inner: String = chars[start..i].iter().collect();
            let inner = inner.trim();
            if inner.is_empty() {
                return Err(EngineError::Usage(format!(
                    "empty '[]' in patch path {path:?}"
                )));
            }
            if let Ok(idx) = inner.parse::<usize>() {
                segments.push(Segment::Index(idx));
            } else {
                let unquoted = inner
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .or_else(|| inner.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                    .unwrap_or(inner);
                segments.push(Segment::EntityId(unquoted.to_owned()));
            }
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i] != '.' && chars[i] != '[' {
            i += 1;
        }
        let token: String = chars[start..i].iter().collect();
        if let Ok(idx) = token.parse::<usize>() {
            segments.push(Segment::Index(idx));
        } else {
            segments.push(Segment::Key(token));
        }
    }
    if segments.is_empty() {
        return Err(EngineError::Usage(format!("empty patch path {path:?}")));
    }
    Ok(segments)
}

/// Applies one dotted/bracketed patch `path = value` onto a scene JSON tree.
pub fn apply_patch(root: &mut Value, path: &str, value: Value) -> Result<(), EngineError> {
    let segments = parse_path(path)?;
    let (last, parents) = segments
        .split_last()
        .ok_or_else(|| EngineError::Usage(format!("empty patch path {path:?}")))?;

    let mut cursor = root;
    for (depth, seg) in parents.iter().enumerate() {
        cursor = match seg {
            Segment::Key(key) => {
                let obj = cursor.as_object_mut().ok_or_else(|| {
                    EngineError::Usage(format!(
                        "at segment {depth} ({key:?}) of {path:?}: expected JSON object"
                    ))
                })?;
                obj.entry(key.clone())
                    .or_insert_with(|| Value::Object(Map::new()))
            }
            Segment::Index(idx) => {
                let arr = cursor.as_array_mut().ok_or_else(|| {
                    EngineError::Usage(format!(
                        "at segment {depth} ([{idx}]) of {path:?}: expected JSON array"
                    ))
                })?;
                let len = arr.len();
                arr.get_mut(*idx).ok_or_else(|| {
                    EngineError::Usage(format!(
                        "at segment {depth} ([{idx}]) of {path:?}: index {idx} out of bounds (len {len})"
                    ))
                })?
            }
            Segment::EntityId(id) => {
                let arr = cursor.as_array_mut().ok_or_else(|| {
                    EngineError::Usage(format!(
                        "at segment {depth} ([{id}]) of {path:?}: expected JSON array"
                    ))
                })?;
                arr.iter_mut()
                    .find(|item| item.get("id").and_then(Value::as_str) == Some(id.as_str()))
                    .ok_or_else(|| {
                        EngineError::Usage(format!(
                            "at segment {depth} ([{id}]) of {path:?}: no element with id {id:?}"
                        ))
                    })?
            }
        };
    }

    match last {
        Segment::Key(key) => {
            let obj = cursor.as_object_mut().ok_or_else(|| {
                EngineError::Usage(format!("target parent of {path:?} is not a JSON object"))
            })?;
            if value.is_null() {
                obj.remove(key);
            } else {
                obj.insert(key.clone(), value);
            }
        }
        Segment::Index(idx) => {
            let arr = cursor.as_array_mut().ok_or_else(|| {
                EngineError::Usage(format!("target parent of {path:?} is not a JSON array"))
            })?;
            let len = arr.len();
            if value.is_null() {
                if *idx >= len {
                    return Err(EngineError::Usage(format!(
                        "at {path:?}: index {idx} out of bounds (len {len})"
                    )));
                }
                arr.remove(*idx);
            } else if *idx == len {
                arr.push(value);
            } else if *idx < len {
                arr[*idx] = value;
            } else {
                return Err(EngineError::Usage(format!(
                    "at {path:?}: index {idx} out of bounds (len {len})"
                )));
            }
        }
        Segment::EntityId(id) => {
            let arr = cursor.as_array_mut().ok_or_else(|| {
                EngineError::Usage(format!("target parent of {path:?} is not a JSON array"))
            })?;
            let pos = arr
                .iter()
                .position(|item| item.get("id").and_then(Value::as_str) == Some(id.as_str()))
                .ok_or_else(|| {
                    EngineError::Usage(format!("at {path:?}: no element with id {id:?}"))
                })?;
            if value.is_null() {
                arr.remove(pos);
            } else {
                arr[pos] = value;
            }
        }
    }
    Ok(())
}

/// Applies an ordered [`PatchList`] in exact order.
pub fn apply_patches(root: &mut Value, patches: &PatchList) -> Result<(), EngineError> {
    for (path, value) in &patches.0 {
        apply_patch(root, path, value.clone())?;
    }
    Ok(())
}

/// Applies camera overrides to a scene JSON object.
pub fn apply_camera_override(root: &mut Value, cam: &CameraOverride) -> Result<(), EngineError> {
    if cam.is_empty() {
        return Ok(());
    }
    if let Some(t) = cam.time {
        apply_patch(root, "camera.time", json!(t))?;
    }
    if let Some(p) = cam.position {
        apply_patch(root, "camera.position", json!(p))?;
    }
    if let Some(l) = cam.look_at {
        apply_patch(root, "camera.look_at", json!(l))?;
    }
    if let Some(u) = cam.up {
        apply_patch(root, "camera.up", json!(u))?;
    }
    if let Some(fov) = cam.vertical_fov_deg {
        apply_patch(root, "camera.vertical_fov_deg", json!(fov))?;
    }
    if let Some(w) = cam.width {
        apply_patch(root, "camera.width", json!(w))?;
    }
    if let Some(h) = cam.height {
        apply_patch(root, "camera.height", json!(h))?;
    }
    Ok(())
}

/// Parses a CLI `--set key=value` assignment.
pub fn parse_set_arg(spec: &str) -> Result<(String, Value), EngineError> {
    let (key, raw) = spec
        .split_once('=')
        .ok_or_else(|| EngineError::Usage(format!("--set expects PATH=VALUE, got {spec:?}")))?;
    let key = key.trim();
    if key.is_empty() {
        return Err(EngineError::Usage(format!(
            "--set path must not be empty in {spec:?}"
        )));
    }
    let raw_trimmed = raw.trim();
    let value = serde_json::from_str::<Value>(raw_trimmed)
        .unwrap_or_else(|_| Value::String(raw_trimmed.to_owned()));
    Ok((key.to_owned(), value))
}

/// Parses a comma-separated 3D vector like `"-55,-18,1.7"`.
pub fn parse_vec3(raw: &str) -> Result<[f64; 3], String> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err(format!("expected 3 comma-separated numbers, got {raw:?}"));
    }
    let mut out = [0.0; 3];
    for (i, part) in parts.iter().enumerate() {
        let v: f64 = part
            .parse()
            .map_err(|e| format!("invalid number {part:?} in {raw:?}: {e}"))?;
        if !v.is_finite() {
            return Err(format!("non-finite number {part:?} in {raw:?}"));
        }
        out[i] = v;
    }
    Ok(out)
}

/// Removes all metric-curving entities (`warp_bubble`, `shift_lobe`,
/// `lapse_lobe`, `black_hole`, `charged_black_hole`, `wormhole`) from a scene
/// JSON value to form the flat-space baseline.
pub fn strip_warp_entities(root: &Value) -> Value {
    let mut flat = root.clone();
    if let Some(entities) = flat.get_mut("entities").and_then(Value::as_array_mut) {
        entities.retain(|e| {
            !matches!(
                e.get("kind").and_then(Value::as_str),
                Some(
                    "warp_bubble"
                        | "shift_lobe"
                        | "lapse_lobe"
                        | "black_hole"
                        | "charged_black_hole"
                        | "wormhole"
                )
            )
        });
    }
    // `captor` colours the shadows of holes that are gone now: the validator
    // refuses it without them. Its sky is `stars`.
    if let Some(pattern) = flat.pointer_mut("/sky/pattern")
        && pattern == "captor"
    {
        *pattern = "stars".into();
    }
    flat
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flat baseline of a scene with coloured shadows, or a wormhole, is a
    /// valid scene.
    #[test]
    fn the_flat_baseline_of_holes_and_wormholes_is_valid() {
        let demo = include_str!("../../../site/public/demo/two-black-holes.json");
        let flat = strip_warp_entities(&serde_json::from_str(demo).unwrap());
        assert_eq!(flat["entities"], json!([]));
        assert_eq!(flat["sky"]["pattern"], "stars");
        scene::parse(&flat.to_string()).unwrap();

        let demo = include_str!("../../../site/public/demo/wormhole.json");
        let flat = strip_warp_entities(&serde_json::from_str(demo).unwrap());
        assert_eq!(flat["entities"], json!([]));
        scene::parse(&flat.to_string()).unwrap();
    }

    #[test]
    fn patches_preserve_order_and_support_entity_ids() {
        let mut scene = json!({
            "schema_version": 1,
            "entities": [
                { "kind": "hull", "id": "craft", "tilt_deg": 0.0 },
                { "kind": "warp_bubble", "id": "bubble", "clock_rate": 0.3, "speed": 0.0 }
            ],
            "camera": { "width": 1280, "height": 720 }
        });
        let mut patches = PatchList::new();
        patches.push(
            "entities[2]",
            json!({ "kind": "lapse_lobe", "id": "lobe2", "clock_rate": 0.8 }),
        );
        patches.push("entities[lobe2].clock_rate", json!(0.5));
        patches.push("entities[bubble].clock_rate", json!(0.15));
        apply_patches(&mut scene, &patches).unwrap();

        assert_eq!(scene["entities"][2]["clock_rate"], 0.5);
        assert_eq!(scene["entities"][1]["clock_rate"], 0.15);

        apply_patch(&mut scene, "entities[lobe2]", Value::Null).unwrap();
        assert_eq!(scene["entities"].as_array().unwrap().len(), 2);
    }

    // A JSON object cannot hold one path twice, and its key order is lost by
    // some clients, so `patches` also accepts an array of `[path, value]`
    // pairs. That form must keep its order: appending an entity and then
    // patching it by id only works in that order. Anything that is not a
    // `[string, value]` pair is refused rather than half-applied.
    // Value: protects=array-form patches deserialize in order, repeat a path, and apply in sequence; malformed pairs fail to parse; fails_when=visit_seq drops, reorders or merges entries; why_new=only the object form and PatchList::push were tested; seam=none; no_claim=MCP tool schema advertising the array form
    #[test]
    fn array_form_patch_lists_keep_order_and_refuse_malformed_pairs() {
        let patches: PatchList = serde_json::from_value(json!([
            ["entities[1]", { "kind": "lapse_lobe", "id": "lobe", "clock_rate": 0.8 }],
            ["entities[lobe].clock_rate", 0.5],
            ["camera.width", 640],
            ["camera.width", 320]
        ]))
        .unwrap();
        let paths: Vec<&str> = patches.0.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            paths,
            [
                "entities[1]",
                "entities[lobe].clock_rate",
                "camera.width",
                "camera.width"
            ]
        );

        let mut scene = json!({
            "entities": [{ "kind": "warp_bubble", "id": "bubble" }],
            "camera": { "width": 1280 }
        });
        apply_patches(&mut scene, &patches).unwrap();
        assert_eq!(scene["entities"][1]["clock_rate"], 0.5);
        assert_eq!(scene["camera"]["width"], 320, "the later pair must win");

        // `null` and `[]` are both "no patches".
        assert!(
            serde_json::from_value::<PatchList>(Value::Null)
                .unwrap()
                .is_empty()
        );
        assert!(
            serde_json::from_value::<PatchList>(json!([]))
                .unwrap()
                .is_empty()
        );

        for bad in [
            json!([["camera.width"]]),
            json!([["camera.width", 1, 2]]),
            json!([[7, 1]]),
            json!(["camera.width"]),
            json!("camera.width=1"),
            json!(3),
        ] {
            assert!(
                serde_json::from_value::<PatchList>(bad.clone()).is_err(),
                "{bad} parsed as a patch list"
            );
        }
    }

    // Every malformed `--set` / MCP `patches` path must fail as a usage error
    // (CLI exit 64, MCP `isError`) and leave the scene untouched, never panic
    // or patch the wrong element. Covers the parser (unclosed or empty
    // brackets, trailing dots), the walk (index past the end, unknown entity
    // id, key into an array) and the leaf (delete past the end, append at
    // exactly `len`).
    // Value: protects=bad patch paths are EngineError::Usage and leave the scene unchanged; fails_when=parser panics, clamps a bad index, or patches another entity; why_new=existing tests only cover valid paths; seam=none; no_claim=CLI exit code mapping
    #[test]
    fn rejects_malformed_and_out_of_range_patch_paths() {
        let original = json!({
            "entities": [
                { "kind": "hull", "id": "craft", "tilt_deg": 0.0 },
                { "kind": "warp_bubble", "id": "bubble", "speed": 0.0 }
            ],
            "camera": { "width": 8 }
        });
        let bad_paths = [
            "",
            "   ",
            "entities[0",
            "entities[].speed",
            "camera.",
            "entities[5].speed",
            "entities[ghost].speed",
            "entities[ghost]",
            "entities.speed",
            "camera[0]",
            "camera.width.inner",
        ];
        for path in bad_paths {
            let mut scene = original.clone();
            let err = apply_patch(&mut scene, path, json!(1.0)).unwrap_err();
            assert!(matches!(err, EngineError::Usage(_)), "{path:?}: {err:?}");
            assert_eq!(scene, original, "{path:?} changed the scene");
        }

        // Deleting past the end and writing beyond `len` are errors; writing at
        // exactly `len` appends.
        let mut scene = original.clone();
        assert!(matches!(
            apply_patch(&mut scene, "entities[2]", Value::Null),
            Err(EngineError::Usage(_))
        ));
        assert!(matches!(
            apply_patch(&mut scene, "entities[3]", json!({ "id": "x" })),
            Err(EngineError::Usage(_))
        ));
        assert_eq!(scene, original);
        apply_patch(&mut scene, "entities[2]", json!({ "id": "x" })).unwrap();
        assert_eq!(scene["entities"][2]["id"], "x");

        // Quoted entity ids address the same element as bare ones.
        apply_patch(&mut scene, "entities[\"bubble\"].speed", json!(0.4)).unwrap();
        apply_patch(&mut scene, "entities['craft'].tilt_deg", json!(5.0)).unwrap();
        assert_eq!(scene["entities"][1]["speed"], 0.4);
        assert_eq!(scene["entities"][0]["tilt_deg"], 5.0);

        for spec in ["no-equals-sign", "=0.5", "  =x"] {
            assert!(
                matches!(parse_set_arg(spec), Err(EngineError::Usage(_))),
                "{spec:?}"
            );
        }
    }

    #[test]
    fn parse_set_arg_handles_json_and_bare_strings() {
        let (k, v) = parse_set_arg("entities[bubble].speed=0.45").unwrap();
        assert_eq!(k, "entities[bubble].speed");
        assert_eq!(v, json!(0.45));

        let (k, v) = parse_set_arg("entities[bubble].shape=heart").unwrap();
        assert_eq!(k, "entities[bubble].shape");
        assert_eq!(v, json!("heart"));

        let (k, v) = parse_set_arg("camera.position=[1, 2, 3]").unwrap();
        assert_eq!(k, "camera.position");
        assert_eq!(v, json!([1, 2, 3]));
    }
}
